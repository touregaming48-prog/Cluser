//! Implémentation Windows (prioritaire) — UI Automation (`IUIAutomation`) + `SendInput`.
//!
//! État :
//! - [x] A1 : lecture de la fenêtre active via `GetForegroundWindow` + `IUIAutomation` avec cache de sous-arbre (`TreeScope_Subtree`),
//!   parcours filtré (`ControlViewCondition`) et extraction rôle / nom / valeur / rectangle.
//! - [x] A2 : `click_point`, `type_text` (Unicode), `press_hotkey`, `scroll` via `SendInput` (DPI-aware).
//! - [x] A5 : gestion des bureaux virtuels Windows (`manage_desktop` : `create`, `list`, `switch`, `close`)
//!   + point d'extension documenté pour l'écran virtuel isolé IDD (V1.1/V2).
//! - [x] A6 : opti navigateur Web (Chrome/Edge/Firefox/Brave) + capture de zone GDI ciblée (`capture_region`).
//! - [x] A8 : multi-fenêtres (`list_windows`, `snapshot_window`) + durcissement multi-écrans DPI (`SendInput` fallback `SetCursorPos`, clamping `capture_region`).
//! - [x] A9 : pilotes adaptatifs natifs Windows (détection processus/classe/titre + profils Navigateur, Explorateur, VS Code/Electron, Terminal, Bloc-notes/Office).
//! - [x] A12 : bureau isolé & suivi des fenêtres/PIDs IA, retour automatique au bureau utilisateur sur `emergency_stop` et nettoyage propre en fin de session.
//! - [x] A17 : fallback OCR local Windows (`Windows.Media.Ocr`, 0 token image, 0 écriture disque) lorsque UIA renvoie `< 3` nœuds interactifs.
//! - [x] A18 : glissement souris fluide en arc de Bézier (désactivable via `NONAME_INSTANT_MOUSE=1`) + détection prioritaire des menus contextuels clic droit (`#32768`, `Xaml_WindowedPopupClass`, `Chrome_WidgetWin_2`).

use crate::{
    encode_base64, format_desktop_list, format_desktop_session_summary, DesktopAction, DesktopInfo,
    DesktopSessionState, MouseButton, OsAdapter, RegionCapture, ScrollDirection, TrackedApp,
    WindowInfo, MAX_REGION_CAPTURE_DIM,
};
use noname_protocol::{Rect, UiNode, UiRole, UiSnapshot};
use std::collections::HashSet;
use std::sync::Once;
use std::thread;
use std::time::Duration;
use windows::core::{BOOL, BSTR, PCWSTR, PWSTR};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, SetCursorPos, PW_RENDERFULLCONTENT, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA,
};

/// Nombre maximal de nœuds renvoyés dans un snapshot (garde-fou tokens).
const MAX_NODES: usize = 300;
/// Longueur maximale d'un nom d'élément (en caractères).
const MAX_NAME_CHARS: usize = 80;
/// Longueur maximale d'une valeur (champ texte, document…) en caractères.
const MAX_VALUE_CHARS: usize = 200;

/// Active la prise en compte DPI Per-Monitor v2 une seule fois pour que les coordonnées UIA
/// et `SendInput` correspondent exactement au pixel près (même à 125 % / 150 % de zoom).
fn ensure_dpi_aware() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    });
}

#[derive(Default)]
pub struct WindowsAdapter {
    automation: Option<IUIAutomation>,
    cache_request: Option<IUIAutomationCacheRequest>,
    ocr_engine: Option<Option<OcrEngine>>,
    last_cursor_pos: Option<(i32, i32)>,
    session: DesktopSessionState,
}

const STILL_ACTIVE: u32 = 259;
const MAX_TRACKED_APPS: usize = 64;

fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let mut exit_code: u32 = 0;
    let alive =
        unsafe { GetExitCodeProcess(handle, &mut exit_code) }.is_ok() && exit_code == STILL_ACTIVE;
    let _ = unsafe { CloseHandle(handle) };
    alive
}

pub(crate) fn record_tracked_app(
    session: &mut DesktopSessionState,
    pid: u32,
    name: &str,
    desktop_id: Option<String>,
) {
    session.tracked_apps.retain(|a| a.pid != pid);
    if session.tracked_apps.len() >= MAX_TRACKED_APPS {
        session.tracked_apps.remove(0);
    }
    session.tracked_apps.push(TrackedApp {
        pid,
        name: name.to_string(),
        desktop_id,
    });
}

pub(crate) fn plan_desktop_return(
    desktops: &[DesktopInfo],
    user_desktop_id: Option<&str>,
) -> Option<(&'static str, usize)> {
    let user_id = user_desktop_id?;
    let user_idx = resolve_desktop_index(desktops, user_id)?;
    let curr_idx = desktops.iter().position(|d| d.is_current).unwrap_or(0);
    if curr_idx == user_idx {
        None
    } else if user_idx > curr_idx {
        Some(("Right", user_idx - curr_idx))
    } else {
        Some(("Left", curr_idx - user_idx))
    }
}

pub(crate) fn should_close_ai_desktop(
    desktops: &[DesktopInfo],
    user_desktop_id: Option<&str>,
    ai_desktop_id: Option<&str>,
) -> Option<usize> {
    if desktops.len() <= 1 {
        return None;
    }
    let ai_id = ai_desktop_id?;
    let ai_idx = resolve_desktop_index(desktops, ai_id)?;
    let user_idx = user_desktop_id.and_then(|u| resolve_desktop_index(desktops, u));
    if user_idx == Some(ai_idx) {
        return None;
    }
    Some(ai_idx)
}

impl WindowsAdapter {
    fn step_desktop_by(&mut self, arrow: &str, steps: usize) -> Result<(), String> {
        for i in 0..steps {
            if i > 0 {
                thread::sleep(Duration::from_millis(150));
            }
            self.press_hotkey(&["Win".into(), "Ctrl".into(), arrow.into()])?;
        }
        if steps > 0 {
            thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    fn prune_exited_tracked_apps(&mut self) {
        self.session
            .tracked_apps
            .retain(|a| is_process_alive(a.pid));
    }
    /// Initialise COM + `IUIAutomation` une seule fois (paresseusement).
    fn automation(&mut self) -> Result<IUIAutomation, String> {
        if let Some(a) = &self.automation {
            return Ok(a.clone());
        }
        // S_FALSE (déjà initialisé) et RPC_E_CHANGED_MODE (thread déjà en STA) sont acceptables :
        // UI Automation fonctionne dans les deux modèles.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| format!("Impossible de créer IUIAutomation : {e}"))?;
        self.automation = Some(automation.clone());
        Ok(automation)
    }

    /// Construit la requête de cache UIA (1 seul appel COM pour tout le sous-arbre).
    fn cache_request(&mut self) -> Result<IUIAutomationCacheRequest, String> {
        if let Some(req) = &self.cache_request {
            return Ok(req.clone());
        }
        let automation = self.automation()?;
        let req = unsafe { build_cache_request(&automation) }
            .map_err(|e| format!("Impossible de créer IUIAutomationCacheRequest : {e}"))?;
        self.cache_request = Some(req.clone());
        Ok(req)
    }
}

unsafe fn build_cache_request(
    automation: &IUIAutomation,
) -> windows::core::Result<IUIAutomationCacheRequest> {
    let req = automation.CreateCacheRequest()?;
    for prop in [
        UIA_ControlTypePropertyId,
        UIA_NamePropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_IsEnabledPropertyId,
        UIA_HasKeyboardFocusPropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_IsPasswordPropertyId,
        UIA_ValueValuePropertyId,
    ] {
        req.AddProperty(prop)?;
    }
    req.AddPattern(UIA_ValuePatternId)?;
    let filter = automation.ControlViewCondition()?;
    req.SetTreeFilter(&filter)?;
    req.SetTreeScope(TreeScope_Subtree)?;
    req.SetAutomationElementMode(AutomationElementMode_None)?;
    Ok(req)
}

fn bstr_to_string(b: &BSTR) -> String {
    String::from_utf16_lossy(b)
}

/// Correspondance type de contrôle UIA → rôle compact du protocole.
/// `None` = conteneur / décoratif : on le parcourt mais on ne l'émet pas.
#[allow(non_upper_case_globals)]
pub(crate) fn map_control_type(control_type: i32, is_root_child_window: bool) -> Option<UiRole> {
    let role = match UIA_CONTROLTYPE_ID(control_type) {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => UiRole::Btn,
        UIA_EditControlTypeId | UIA_ComboBoxControlTypeId => UiRole::Input,
        UIA_DocumentControlTypeId => UiRole::Edit,
        UIA_HyperlinkControlTypeId => UiRole::Link,
        UIA_MenuItemControlTypeId => UiRole::Menu,
        UIA_TabItemControlTypeId => UiRole::Tab,
        UIA_CheckBoxControlTypeId => UiRole::Chk,
        UIA_RadioButtonControlTypeId => UiRole::Radio,
        UIA_ListControlTypeId | UIA_TreeControlTypeId | UIA_DataGridControlTypeId => UiRole::List,
        UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId => {
            UiRole::Item
        }
        UIA_WindowControlTypeId if is_root_child_window => UiRole::Dialog,
        UIA_TextControlTypeId => UiRole::Text,
        _ => return None,
    };
    Some(role)
}

/// Contrôles feuilles dont il est inutile de parcourir les enfants (évite les doublons `Text` dans un bouton).
#[allow(non_upper_case_globals)]
fn is_leaf_control(control_type: i32) -> bool {
    matches!(
        UIA_CONTROLTYPE_ID(control_type),
        UIA_ButtonControlTypeId
            | UIA_CheckBoxControlTypeId
            | UIA_RadioButtonControlTypeId
            | UIA_HyperlinkControlTypeId
            | UIA_TextControlTypeId
            | UIA_ImageControlTypeId
            | UIA_ScrollBarControlTypeId
            | UIA_SeparatorControlTypeId
    )
}

fn truncate_chars(s: &str, max: usize) -> String {
    let cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= max {
        cleaned
    } else {
        let mut out: String = cleaned.chars().take(max).collect();
        out.push('…');
        out
    }
}

fn rect_from_win(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        w: (r.right - r.left).max(0) as u32,
        h: (r.bottom - r.top).max(0) as u32,
    }
}

/// Lit la valeur d'un élément via le cache `ValuePattern` (jamais pour un champ mot de passe).
fn read_cached_value(el: &IUIAutomationElement) -> Option<String> {
    unsafe {
        if el.CachedIsPassword().map(|b| b.as_bool()).unwrap_or(false) {
            return None;
        }
        let pattern: IUIAutomationValuePattern = el.GetCachedPatternAs(UIA_ValuePatternId).ok()?;
        let value = bstr_to_string(&pattern.CachedValue().ok()?);
        Some(truncate_chars(&value, MAX_VALUE_CHARS))
    }
}

/// Normalise des coordonnées écran (y compris multi-écrans à origine négative) dans `[0, 65535]`.
pub(crate) fn normalize_virtual_desktop(
    x: i32,
    y: i32,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
) -> (i32, i32) {
    if vw <= 1 || vh <= 1 {
        return (0, 0);
    }
    let nx = (((x - vx) as i64 * 65535 + (vw as i64 / 2)) / (vw as i64 - 1)).clamp(0, 65535) as i32;
    let ny = (((y - vy) as i64 * 65535 + (vh as i64 / 2)) / (vh as i64 - 1)).clamp(0, 65535) as i32;
    (nx, ny)
}

fn mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn vk_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_input(code_unit: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: code_unit,
                dwFlags: if key_up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Format presse-papiers Windows pour texte UTF-16 terminé par `\0`.
const CF_UNICODETEXT_FMT: u32 = 13;
/// Taille max lue lors de la sauvegarde du presse-papiers (en unités UTF-16).
const MAX_CLIPBOARD_U16: usize = 1_000_000;

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn open_clipboard_with_retry() -> Result<ClipboardGuard, String> {
    for attempt in 0..5 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Ok(ClipboardGuard);
        }
        if attempt < 4 {
            thread::sleep(Duration::from_millis(10));
        }
    }
    Err("Impossible d'ouvrir le presse-papiers Windows".into())
}

fn read_clipboard_text_locked() -> Option<Vec<u16>> {
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT_FMT).ok()?;
        let hmem = HGLOBAL(handle.0);
        let ptr = GlobalLock(hmem) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0;
        while len < MAX_CLIPBOARD_U16 && *ptr.add(len) != 0 {
            len += 1;
        }
        let mut buf = Vec::with_capacity(len + 1);
        buf.extend_from_slice(std::slice::from_raw_parts(ptr, len));
        buf.push(0);
        let _ = GlobalUnlock(hmem);
        Some(buf)
    }
}

fn write_clipboard_utf16_locked(utf16_nul: &[u16]) -> Result<(), String> {
    unsafe {
        EmptyClipboard().map_err(|e| format!("EmptyClipboard a échoué : {e}"))?;
        let byte_len = std::mem::size_of_val(utf16_nul);
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len)
            .map_err(|e| format!("GlobalAlloc a échoué : {e}"))?;
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            return Err("GlobalLock a renvoyé NULL".into());
        }
        std::ptr::copy_nonoverlapping(utf16_nul.as_ptr(), ptr, utf16_nul.len());
        let _ = GlobalUnlock(hmem);
        // Une fois SetClipboardData réussi, Windows possède `hmem` (ne pas le libérer).
        SetClipboardData(CF_UNICODETEXT_FMT, Some(HANDLE(hmem.0)))
            .map_err(|e| format!("SetClipboardData a échoué : {e}"))?;
    }
    Ok(())
}

/// Colle du texte non-ASCII via `CF_UNICODETEXT` + `Ctrl+V` en préservant le texte précédent
/// du presse-papiers (contourne le bug WinUI 3 / Bloc-notes Win11 sur `KEYEVENTF_UNICODE > 0x7F`).
fn paste_unicode_via_clipboard(text: &str) -> Result<(), String> {
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    utf16.push(0);

    let prev = {
        let _guard = open_clipboard_with_retry()?;
        let saved = read_clipboard_text_locked();
        write_clipboard_utf16_locked(&utf16)?;
        saved
    };

    let vk_v = VIRTUAL_KEY(VK_A.0 + (b'v' - b'a') as u16);
    send_inputs(&[
        vk_input(VK_CONTROL, false),
        vk_input(vk_v, false),
        vk_input(vk_v, true),
        vk_input(VK_CONTROL, true),
    ])?;
    thread::sleep(Duration::from_millis(60));

    if let Some(prev_utf16) = prev {
        if let Ok(_guard) = open_clipboard_with_retry() {
            let _ = write_clipboard_utf16_locked(&prev_utf16);
        }
    }
    Ok(())
}

fn send_inputs(inputs: &[INPUT]) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(format!(
            "SendInput n'a envoyé que {sent}/{} événements (fenêtre élevée / UIPI ?)",
            inputs.len()
        ));
    }
    Ok(())
}

fn is_instant_mouse_enabled() -> bool {
    std::env::var("CLUSER_INSTANT_MOUSE")
        .or_else(|_| std::env::var("NONAME_INSTANT_MOUSE"))
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

fn is_cursor_restore_disabled() -> bool {
    std::env::var("CLUSER_KEEP_CURSOR")
        .or_else(|_| std::env::var("NONAME_KEEP_CURSOR"))
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

/// Indique s'il faut rendre la souris matérielle à l'utilisateur après un clic natif
/// (parité macOS B19 : évite de détourner le curseur sur un déplacement réel `> 6 px`).
pub(crate) fn should_restore_cursor(orig: (i32, i32), target: (i32, i32)) -> bool {
    ((orig.0 - target.0) as f64).hypot((orig.1 - target.1) as f64) > 6.0
}

/// Calcule une trajectoire courbe (arc de Bézier quadratique + ease-in-out cubique)
/// entre `start` et `end` (10 à 18 étapes), avec arrivée exacte sur `end`.
pub(crate) fn compute_bezier_glide_points(start: (i32, i32), end: (i32, i32)) -> Vec<(i32, i32)> {
    let sx = start.0 as f64;
    let sy = start.1 as f64;
    let ex = end.0 as f64;
    let ey = end.1 as f64;
    let dx = ex - sx;
    let dy = ey - sy;
    let dist = dx.hypot(dy);
    if dist <= 4.0 {
        return vec![end];
    }

    let steps = ((dist / 45.0).round() as usize).clamp(10, 18);
    let arc = (dist * 0.14).clamp(12.0, 60.0);
    let nx = -dy / dist;
    let ny = dx / dist;
    let cx = (sx + ex) * 0.5 + nx * arc;
    let cy = (sy + ey) * 0.5 + ny * arc;

    let mut points = Vec::with_capacity(steps);
    for i in 1..=steps {
        if i == steps {
            points.push(end);
            break;
        }
        let u = i as f64 / steps as f64;
        let t = if u < 0.5 {
            4.0 * u * u * u
        } else {
            1.0 - (-2.0 * u + 2.0).powi(3) * 0.5
        };
        let one_minus = 1.0 - t;
        let px = one_minus * one_minus * sx + 2.0 * one_minus * t * cx + t * t * ex;
        let py = one_minus * one_minus * sy + 2.0 * one_minus * t * cy + t * t * ey;
        points.push((px.round() as i32, py.round() as i32));
    }
    points
}

impl WindowsAdapter {
    fn glide_mouse_to(&mut self, x: i32, y: i32) -> Result<(), String> {
        ensure_dpi_aware();
        if is_instant_mouse_enabled() {
            move_mouse_to(x, y)?;
            self.last_cursor_pos = Some((x, y));
            return Ok(());
        }

        let mut pt = POINT::default();
        let start = if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            (pt.x, pt.y)
        } else if let Some(prev) = self.last_cursor_pos {
            prev
        } else {
            ((x - 90).max(20), (y + 60).max(20))
        };

        let points = compute_bezier_glide_points(start, (x, y));
        for (i, (px, py)) in points.iter().enumerate() {
            if i > 0 {
                thread::sleep(Duration::from_millis(8));
            }
            move_mouse_to(*px, *py)?;
        }
        self.last_cursor_pos = Some((x, y));
        Ok(())
    }
}

fn move_mouse_to(x: i32, y: i32) -> Result<(), String> {
    ensure_dpi_aware();
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let (nx, ny) = normalize_virtual_desktop(x, y, vx, vy, vw, vh);
    send_inputs(&[mouse_input(
        nx,
        ny,
        0,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    )])?;
    // Correctif DPI hétérogène multi-écrans : `SendInput` peut décaler le curseur de plusieurs
    // pixels lors d'un passage entre deux moniteurs avec des facteurs de zoom différents.
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_ok() && ((pt.x - x).abs() > 2 || (pt.y - y).abs() > 2) {
        let _ = unsafe { SetCursorPos(x, y) };
    }
    Ok(())
}

/// Restreint une zone de capture à l'intersection avec l'écran virtuel complet
/// (gère les moniteurs placés à gauche/en haut avec coordonnées négatives).
pub(crate) fn clamp_region_to_virtual_screen(
    region: Rect,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
) -> Result<Rect, String> {
    if vw <= 0 || vh <= 0 {
        return Err("Dimensions de l'écran virtuel invalides".into());
    }
    let rx1 = region.x as i64;
    let ry1 = region.y as i64;
    let rx2 = rx1 + region.w as i64;
    let ry2 = ry1 + region.h as i64;
    let vx1 = vx as i64;
    let vy1 = vy as i64;
    let vx2 = vx1 + vw as i64;
    let vy2 = vy1 + vh as i64;

    let ix1 = rx1.max(vx1);
    let iy1 = ry1.max(vy1);
    let ix2 = rx2.min(vx2);
    let iy2 = ry2.min(vy2);
    if ix2 <= ix1 || iy2 <= iy1 {
        return Err("Zone de capture hors de l'écran virtuel".into());
    }
    Ok(Rect {
        x: ix1 as i32,
        y: iy1 as i32,
        w: (ix2 - ix1) as u32,
        h: (iy2 - iy1) as u32,
    })
}

/// Parse un identifiant de fenêtre `"hwnd-<hex>"` ou `"0x<hex>"` en valeur `HWND` non nulle.
pub(crate) fn parse_hwnd_id(window_id: &str) -> Option<isize> {
    let trimmed = window_id.trim();
    let lower = trimmed.to_ascii_lowercase();
    let hex = lower
        .strip_prefix("hwnd-")
        .or_else(|| lower.strip_prefix("0x"))?;
    if hex.is_empty() {
        return None;
    }
    let val = usize::from_str_radix(hex, 16).ok()?;
    if val == 0 {
        return None;
    }
    Some(val as isize)
}

const MAX_LISTED_WINDOWS: usize = 64;

struct EnumWindowsState {
    foreground: HWND,
    windows: Vec<WindowInfo>,
}

pub(crate) fn is_internal_overlay_window_title(title: &str) -> bool {
    matches!(
        title.trim().to_ascii_lowercase().as_str(),
        "cluser overlay" | "cluser hud" | "nonameproject overlay" | "nonameproject hud"
    )
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut EnumWindowsState);
    if state.windows.len() >= MAX_LISTED_WINDOWS {
        return BOOL::from(true);
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL::from(true);
    }
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return BOOL::from(true);
    }
    let mut buf = vec![0u16; len as usize + 1];
    let written = GetWindowTextW(hwnd, &mut buf);
    if written <= 0 {
        return BOOL::from(true);
    }
    let raw_title = String::from_utf16_lossy(&buf[..written as usize]);
    let title = truncate_chars(&raw_title, MAX_NAME_CHARS);
    if title.is_empty() || is_internal_overlay_window_title(&title) {
        return BOOL::from(true);
    }
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return BOOL::from(true);
    }
    let bounds = rect_from_win(rect);
    if bounds.w == 0 || bounds.h == 0 {
        return BOOL::from(true);
    }
    state.windows.push(WindowInfo {
        id: format!("hwnd-{:x}", hwnd.0 as usize),
        title,
        bounds,
        is_foreground: hwnd == state.foreground,
    });
    BOOL::from(true)
}

/// Construit la séquence `SendInput` pour saisir du texte Unicode (indépendant AZERTY/QWERTY).
pub(crate) fn build_type_text_inputs(text: &str, submit: bool) -> Vec<INPUT> {
    let mut inputs = Vec::with_capacity(text.len() * 2 + if submit { 2 } else { 0 });
    for ch in text.chars() {
        match ch {
            '\r' => continue,
            '\n' => {
                inputs.push(vk_input(VK_RETURN, false));
                inputs.push(vk_input(VK_RETURN, true));
            }
            '\t' => {
                inputs.push(vk_input(VK_TAB, false));
                inputs.push(vk_input(VK_TAB, true));
            }
            other => {
                let mut buf = [0u16; 2];
                for unit in other.encode_utf16(&mut buf) {
                    inputs.push(unicode_input(*unit, false));
                    inputs.push(unicode_input(*unit, true));
                }
            }
        }
    }
    if submit {
        inputs.push(vk_input(VK_RETURN, false));
        inputs.push(vk_input(VK_RETURN, true));
    }
    inputs
}

/// Convertit un nom de touche lisible (ex. `"Ctrl"`, `"Esc"`, `"F5"`, `"a"`) en `VIRTUAL_KEY`.
pub(crate) fn parse_virtual_key(key: &str) -> Result<VIRTUAL_KEY, String> {
    if key == " " {
        return Ok(VK_SPACE);
    }
    let lower = key.trim().to_ascii_lowercase();
    match lower.as_str() {
        "ctrl" | "control" => Ok(VK_CONTROL),
        "alt" | "option" => Ok(VK_MENU),
        "shift" => Ok(VK_SHIFT),
        "win" | "windows" | "meta" | "super" | "cmd" | "command" => Ok(VK_LWIN),
        "enter" | "return" => Ok(VK_RETURN),
        "esc" | "escape" => Ok(VK_ESCAPE),
        "tab" => Ok(VK_TAB),
        "space" => Ok(VK_SPACE),
        "backspace" | "back" => Ok(VK_BACK),
        "delete" | "del" => Ok(VK_DELETE),
        "home" => Ok(VK_HOME),
        "end" => Ok(VK_END),
        "pageup" | "pgup" => Ok(VK_PRIOR),
        "pagedown" | "pgdn" => Ok(VK_NEXT),
        "up" => Ok(VK_UP),
        "down" => Ok(VK_DOWN),
        "left" => Ok(VK_LEFT),
        "right" => Ok(VK_RIGHT),
        s if s.starts_with('f') => {
            if let Ok(n) = s[1..].parse::<u16>() {
                if (1..=12).contains(&n) {
                    return Ok(VIRTUAL_KEY(VK_F1.0 + (n - 1)));
                }
            }
            Err(format!("Touche inconnue dans press_hotkey : '{key}'"))
        }
        s if s.len() == 1 => {
            let b = s.as_bytes()[0];
            if b.is_ascii_lowercase() {
                Ok(VIRTUAL_KEY(VK_A.0 + (b - b'a') as u16))
            } else if b.is_ascii_digit() {
                Ok(VIRTUAL_KEY(VK_0.0 + (b - b'0') as u16))
            } else {
                Err(format!("Touche inconnue dans press_hotkey : '{key}'"))
            }
        }
        _ => Err(format!("Touche inconnue dans press_hotkey : '{key}'")),
    }
}

pub(crate) fn scroll_input(direction: ScrollDirection, amount: u32) -> INPUT {
    let clicks = amount.clamp(1, 50) as i32;
    let delta = clicks * WHEEL_DELTA as i32;
    match direction {
        ScrollDirection::Up => mouse_input(0, 0, delta as u32, MOUSEEVENTF_WHEEL),
        ScrollDirection::Down => mouse_input(0, 0, (-delta) as u32, MOUSEEVENTF_WHEEL),
        ScrollDirection::Right => mouse_input(0, 0, delta as u32, MOUSEEVENTF_HWHEEL),
        ScrollDirection::Left => mouse_input(0, 0, (-delta) as u32, MOUSEEVENTF_HWHEEL),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WindowsLaunchSpec {
    pub program: String,
    pub args: Vec<String>,
}

fn spec(program: impl Into<String>, args: &[&str]) -> WindowsLaunchSpec {
    WindowsLaunchSpec {
        program: program.into(),
        args: args.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn find_latest_discord_exe(local_app_data: &str) -> Option<String> {
    let dir = std::path::Path::new(local_app_data).join("Discord");
    let entries = std::fs::read_dir(dir).ok()?;
    let mut versions: Vec<(String, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("app-") {
                return None;
            }
            let exe = e.path().join("Discord.exe");
            exe.is_file().then_some((name, exe))
        })
        .collect();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions
        .into_iter()
        .next()
        .map(|(_, p)| p.to_string_lossy().to_string())
}

fn push_office_candidates(list: &mut Vec<WindowsLaunchSpec>, exe_name: &str) {
    for base in [
        std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string()),
        std::env::var("ProgramFiles(x86)")
            .unwrap_or_else(|_| r"C:\Program Files (x86)".to_string()),
    ] {
        for sub in [
            r"Microsoft Office\root\Office16",
            r"Microsoft Office\Office16",
            r"Microsoft Office\Office15",
        ] {
            list.push(spec(format!(r"{base}\{sub}\{exe_name}"), &[]));
        }
    }
    list.push(spec(exe_name.to_ascii_lowercase(), &[]));
}

/// Résout un nom d'application lisible en liste de commandes candidates (sans passer par `cmd /C`).
pub(crate) fn resolve_windows_launch_specs(name: &str) -> Result<Vec<WindowsLaunchSpec>, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Nom d'application vide dans launch_app".into());
    }
    let lower = normalize_shortcut_key(trimmed);
    let local_app_data = std::env::var("LOCALAPPDATA").ok();
    let app_data = std::env::var("APPDATA").ok();
    let program_files =
        std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let program_files_x86 = std::env::var("ProgramFiles(x86)")
        .unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());

    let mut list: Vec<WindowsLaunchSpec> = Vec::new();
    match lower.as_str() {
        "notepad" | "bloc-notes" | "bloc notes" => list.push(spec("notepad.exe", &[])),
        "calc" | "calculator" | "calculatrice" => list.push(spec("calc.exe", &[])),
        "explorer" | "explorateur" | "files" => list.push(spec("explorer.exe", &[])),
        "paint" | "mspaint" => list.push(spec("mspaint.exe", &[])),
        "cmd" => list.push(spec("cmd.exe", &[])),
        "powershell" => list.push(spec("powershell.exe", &[])),
        "terminal" | "wt" => {
            list.push(spec("wt.exe", &[]));
            list.push(spec("powershell.exe", &[]));
        }
        "discord" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(
                    format!(r"{lad}\Discord\Update.exe"),
                    &["--processStart", "Discord.exe"],
                ));
                if let Some(exe) = find_latest_discord_exe(lad) {
                    list.push(spec(exe, &[]));
                }
            }
            list.push(spec("Discord.exe", &[]));
        }
        "spotify" => {
            if let Some(ad) = &app_data {
                list.push(spec(format!(r"{ad}\Spotify\Spotify.exe"), &[]));
            }
            list.push(spec("Spotify.exe", &[]));
            list.push(spec("explorer.exe", &["spotify:"]));
        }
        "word" | "microsoft word" => push_office_candidates(&mut list, "WINWORD.EXE"),
        "excel" | "microsoft excel" => push_office_candidates(&mut list, "EXCEL.EXE"),
        "powerpoint" | "microsoft powerpoint" => push_office_candidates(&mut list, "POWERPNT.EXE"),
        "outlook" | "microsoft outlook" => push_office_candidates(&mut list, "OUTLOOK.EXE"),
        "chrome" | "google chrome" => {
            list.push(spec("chrome.exe", &[]));
            list.push(spec(
                format!(r"{program_files}\Google\Chrome\Application\chrome.exe"),
                &[],
            ));
            list.push(spec(
                format!(r"{program_files_x86}\Google\Chrome\Application\chrome.exe"),
                &[],
            ));
            if let Some(lad) = &local_app_data {
                list.push(spec(
                    format!(r"{lad}\Google\Chrome\Application\chrome.exe"),
                    &[],
                ));
            }
        }
        "edge" | "msedge" | "microsoft edge" => {
            list.push(spec("msedge.exe", &[]));
            list.push(spec(
                format!(r"{program_files_x86}\Microsoft\Edge\Application\msedge.exe"),
                &[],
            ));
            list.push(spec(
                format!(r"{program_files}\Microsoft\Edge\Application\msedge.exe"),
                &[],
            ));
        }
        "firefox" => {
            list.push(spec("firefox.exe", &[]));
            list.push(spec(
                format!(r"{program_files}\Mozilla Firefox\firefox.exe"),
                &[],
            ));
            list.push(spec(
                format!(r"{program_files_x86}\Mozilla Firefox\firefox.exe"),
                &[],
            ));
        }
        "brave" | "brave browser" => {
            list.push(spec(
                format!(r"{program_files}\BraveSoftware\Brave-Browser\Application\brave.exe"),
                &[],
            ));
            if let Some(lad) = &local_app_data {
                list.push(spec(
                    format!(r"{lad}\BraveSoftware\Brave-Browser\Application\brave.exe"),
                    &[],
                ));
            }
            list.push(spec("brave.exe", &[]));
        }
        "opera" | "opera gx" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(format!(r"{lad}\Programs\Opera GX\opera.exe"), &[]));
                list.push(spec(format!(r"{lad}\Programs\Opera\opera.exe"), &[]));
            }
            list.push(spec("opera.exe", &[]));
        }
        "vscode" | "vs code" | "visual studio code" | "code" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(
                    format!(r"{lad}\Programs\Microsoft VS Code\Code.exe"),
                    &[],
                ));
            }
            list.push(spec(
                format!(r"{program_files}\Microsoft VS Code\Code.exe"),
                &[],
            ));
            list.push(spec("code.exe", &[]));
            list.push(spec("code.cmd", &[]));
        }
        "cursor" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(format!(r"{lad}\Programs\cursor\Cursor.exe"), &[]));
            }
            list.push(spec("cursor.exe", &[]));
        }
        "notion" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(format!(r"{lad}\Programs\Notion\Notion.exe"), &[]));
            }
            list.push(spec("Notion.exe", &[]));
        }
        "figma" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(format!(r"{lad}\Figma\Figma.exe"), &[]));
            }
            list.push(spec("Figma.exe", &[]));
        }
        "obsidian" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(format!(r"{lad}\Programs\Obsidian\Obsidian.exe"), &[]));
                list.push(spec(format!(r"{lad}\Obsidian\Obsidian.exe"), &[]));
            }
            list.push(spec("Obsidian.exe", &[]));
        }
        "slack" => {
            if let Some(lad) = &local_app_data {
                list.push(spec(format!(r"{lad}\slack\slack.exe"), &[]));
            }
            list.push(spec("slack.exe", &[]));
        }
        "whatsapp" => list.push(spec("explorer.exe", &["whatsapp:"])),
        "settings" | "parametres" | "windows settings" => {
            list.push(spec("explorer.exe", &["ms-settings:"]));
        }
        _ => list.push(spec(trimmed, &[])),
    }

    list.dedup();
    Ok(list)
}

/// Résout un nom d'application lisible en liste de binaires candidats (sans passer par `cmd /C`).
#[cfg(test)]
pub(crate) fn resolve_windows_app_candidates(name: &str) -> Result<Vec<String>, String> {
    let mut programs: Vec<String> = resolve_windows_launch_specs(name)?
        .into_iter()
        .map(|s| s.program)
        .collect();
    programs.dedup();
    Ok(programs)
}

fn normalize_shortcut_key(raw: &str) -> String {
    raw.trim()
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'a',
            'î' | 'ï' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            other => other,
        })
        .collect::<String>()
        .to_lowercase()
}

/// Classe et sélectionne le meilleur raccourci `.lnk` du Menu Démarrer Windows pour une requête donnée.
pub(crate) fn match_start_menu_shortcut_in_list(
    shortcuts: &[std::path::PathBuf],
    query: &str,
) -> Option<std::path::PathBuf> {
    let q = normalize_shortcut_key(query);
    if q.is_empty() {
        return None;
    }
    let ignored_words = [
        "uninstall",
        "desinstaller",
        "readme",
        "manual",
        "help",
        "documentation",
        "module docs",
    ];

    let mut ranked: Vec<(u8, usize, std::path::PathBuf)> = Vec::new();
    for path in shortcuts {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let norm_stem = normalize_shortcut_key(stem);
        if ignored_words.iter().any(|w| norm_stem.contains(w)) {
            continue;
        }
        let rank = if norm_stem == q {
            0
        } else if norm_stem.starts_with(&q) {
            1
        } else if norm_stem.contains(&q) {
            2
        } else {
            continue;
        };
        ranked.push((rank, norm_stem.len(), path.clone()));
    }
    ranked.sort_by_key(|(rank, len, _)| (*rank, *len));
    ranked.into_iter().next().map(|(_, _, p)| p)
}

fn collect_lnk_recursive(dir: &std::path::Path, depth: usize, out: &mut Vec<std::path::PathBuf>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lnk_recursive(&path, depth + 1, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
}

fn app_alias_targets(app_name: &str) -> Vec<String> {
    let q = normalize_shortcut_key(app_name);
    if q.is_empty() {
        return Vec::new();
    }
    let mut targets: Vec<String> = match q.as_str() {
        "chrome" | "google chrome" => vec!["google chrome".into(), "chrome".into()],
        "edge" | "msedge" | "microsoft edge" => vec!["microsoft edge".into(), "edge".into()],
        "explorer" | "explorateur" | "files" => vec![
            "explorateur de fichiers".into(),
            "file explorer".into(),
            "explorateur".into(),
            "explorer".into(),
        ],
        "vscode" | "vs code" | "visual studio code" | "code" => {
            vec![
                "visual studio code".into(),
                "vs code".into(),
                "vscode".into(),
            ]
        }
        "word" | "microsoft word" => vec!["microsoft word".into(), "word".into()],
        "excel" | "microsoft excel" => vec!["microsoft excel".into(), "excel".into()],
        "powerpoint" | "microsoft powerpoint" => {
            vec!["microsoft powerpoint".into(), "powerpoint".into()]
        }
        "calc" | "calculator" | "calculatrice" => vec!["calculatrice".into(), "calculator".into()],
        "notepad" | "bloc-notes" | "bloc notes" => vec!["bloc-notes".into(), "notepad".into()],
        "terminal" | "wt" => vec!["terminal".into(), "windows terminal".into()],
        "settings" | "parametres" => vec!["parametres".into(), "settings".into()],
        _ => vec![q],
    };
    targets.dedup();
    targets
}

fn taskbar_base_label(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some((head, _)) = trimmed.split_once(" - ") {
        return head.trim();
    }
    if let Some((head, _)) = trimmed.split_once(" — ") {
        return head.trim();
    }
    trimmed
}

/// Retourne `true` si le titre de fenêtre Windows correspond déjà à l'application demandée.
pub fn window_title_matches_app(window_title: &str, app_name: &str) -> bool {
    let norm_title = normalize_shortcut_key(window_title);
    if norm_title.is_empty() {
        return false;
    }
    let targets = app_alias_targets(app_name);
    if targets.is_empty() {
        return false;
    }
    targets.iter().any(|t| norm_title.contains(t))
}

/// Trouve la meilleure icône d'application dans les nœuds UIA de la barre des tâches Windows.
pub(crate) fn match_taskbar_icon_in_nodes(
    nodes: &[UiNode],
    app_name: &str,
) -> Option<(String, Rect)> {
    let targets = app_alias_targets(app_name);
    if targets.is_empty() {
        return None;
    }
    let ignored_shell = [
        "demarrer",
        "start",
        "rechercher",
        "search",
        "affichage des taches",
        "task view",
        "widgets",
        "copilot",
        "afficher le bureau",
        "show desktop",
        "centre de notifications",
        "notification center",
    ];

    let mut ranked: Vec<(u8, usize, String, Rect)> = Vec::new();
    for node in nodes {
        if node.bounds.w < 16 || node.bounds.h < 16 || node.name.trim().is_empty() {
            continue;
        }
        if !matches!(
            node.role,
            UiRole::Btn | UiRole::Menu | UiRole::Tab | UiRole::Item | UiRole::Other
        ) {
            continue;
        }
        let base = taskbar_base_label(&node.name);
        let norm_base = normalize_shortcut_key(base);
        if norm_base.is_empty() || ignored_shell.iter().any(|s| norm_base == *s) {
            continue;
        }
        for target in &targets {
            let rank = if norm_base == *target {
                0
            } else if norm_base.starts_with(target) {
                1
            } else if norm_base.contains(target) {
                2
            } else {
                continue;
            };
            ranked.push((rank, norm_base.len(), base.to_string(), node.bounds));
            break;
        }
    }
    ranked.sort_by_key(|(rank, len, _, _)| (*rank, *len));
    ranked
        .into_iter()
        .next()
        .map(|(_, _, label, rect)| (label, rect))
}

fn find_start_menu_shortcut(name: &str) -> Option<std::path::PathBuf> {
    let mut shortcuts = Vec::new();
    if let Ok(app_data) = std::env::var("APPDATA") {
        let user_menu = std::path::Path::new(&app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        collect_lnk_recursive(&user_menu, 0, &mut shortcuts);
    }
    if let Ok(program_data) = std::env::var("ProgramData") {
        let sys_menu = std::path::Path::new(&program_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        collect_lnk_recursive(&sys_menu, 0, &mut shortcuts);
    }
    match_start_menu_shortcut_in_list(&shortcuts, name)
}

/// Formate un GUID Windows de 16 octets (little-endian sur les 3 premiers champs) en `{xxxxxxxx-...}`.
pub(crate) fn format_win_guid(bytes: &[u8; 16]) -> String {
    let d1 = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let d2 = u16::from_le_bytes([bytes[4], bytes[5]]);
    let d3 = u16::from_le_bytes([bytes[6], bytes[7]]);
    format!(
        "{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
        d1,
        d2,
        d3,
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

pub(crate) fn parse_virtual_desktop_ids(raw: &[u8]) -> Vec<String> {
    raw.as_chunks::<16>()
        .0
        .iter()
        .map(format_win_guid)
        .collect()
}

/// Résout un identifiant de bureau (GUID avec/sans `{}`, `desktop-N`, index `1..=N`, ou nom).
pub(crate) fn resolve_desktop_index(desktops: &[DesktopInfo], target: &str) -> Option<usize> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower.trim_matches(|c| c == '{' || c == '}');

    if let Some(idx) = desktops.iter().position(|d| {
        let d_id = d.id.to_ascii_lowercase();
        d_id == lower || d_id.trim_matches(|c| c == '{' || c == '}') == stripped
    }) {
        return Some(idx);
    }

    if let Some(num_str) = lower.strip_prefix("desktop-") {
        if let Ok(num) = num_str.parse::<usize>() {
            if num >= 1 && num <= desktops.len() {
                return Some(num - 1);
            }
        }
    }

    if let Ok(num) = trimmed.parse::<usize>() {
        if num >= 1 && num <= desktops.len() {
            return Some(num - 1);
        }
    }

    desktops
        .iter()
        .position(|d| d.name.eq_ignore_ascii_case(trimmed))
}

fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_hkcu_binary(subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    let subkey_w = to_wide_nul(subkey);
    let value_w = to_wide_nul(value_name);
    let mut size: u32 = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

fn read_hkcu_string(subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = to_wide_nul(subkey);
    let value_w = to_wide_nul(value_name);
    let mut size: u32 = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS || size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Lit la liste des bureaux virtuels Windows depuis le registre Explorer (sans API non documentée).
/// Point d'extension V1.1/V2 : remplacer/compléter par un écran virtuel isolé via
/// Virtual Display Driver (IDD) streamé dans `app/` pour un vrai bureau parallèle sans vol de focus.
fn list_windows_desktops() -> Vec<DesktopInfo> {
    const ROOT_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
    let ids = read_hkcu_binary(ROOT_KEY, "VirtualDesktopIDs")
        .map(|raw| parse_virtual_desktop_ids(&raw))
        .unwrap_or_default();

    if ids.is_empty() {
        return vec![DesktopInfo {
            id: "desktop-1".into(),
            index: 0,
            name: "Bureau 1".into(),
            is_current: true,
        }];
    }

    let current = read_hkcu_binary(ROOT_KEY, "CurrentVirtualDesktop")
        .and_then(|raw| parse_virtual_desktop_ids(&raw).into_iter().next());

    let mut desktops: Vec<DesktopInfo> = ids
        .into_iter()
        .enumerate()
        .map(|(index, id)| {
            let name_key = format!(r"{ROOT_KEY}\Desktops\{id}");
            let name = read_hkcu_string(&name_key, "Name")
                .unwrap_or_else(|| format!("Bureau {}", index + 1));
            let is_current = current.as_deref() == Some(id.as_str());
            DesktopInfo {
                id,
                index,
                name,
                is_current,
            }
        })
        .collect();

    if !desktops.iter().any(|d| d.is_current) {
        if let Some(first) = desktops.first_mut() {
            first.is_current = true;
        }
    }
    desktops
}

/// Nombre maximal de nœuds texte décoratifs conservés sur les pages web (priorité aux contrôles interactifs).
const MAX_BROWSER_TEXT_NODES: usize = 20;

/// Profil adaptatif par famille d'application Windows (optimise profondeur UIA et budget tokens).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppProfile {
    Browser,
    Explorer,
    ElectronIde,
    Terminal,
    EditorOffice,
    Generic,
}

#[derive(Debug, Clone, Copy)]
struct ProfileBudget {
    max_total: usize,
    max_text: usize,
    max_items: usize,
    max_secondary_btn: usize,
    drop_numeric_text: bool,
}

fn budget_for_profile(profile: AppProfile) -> Option<ProfileBudget> {
    match profile {
        AppProfile::Browser => Some(ProfileBudget {
            max_total: 120,
            max_text: MAX_BROWSER_TEXT_NODES,
            max_items: 40,
            max_secondary_btn: 80,
            drop_numeric_text: false,
        }),
        AppProfile::Explorer => Some(ProfileBudget {
            max_total: 100,
            max_text: 10,
            max_items: 55,
            max_secondary_btn: 30,
            drop_numeric_text: false,
        }),
        AppProfile::ElectronIde => Some(ProfileBudget {
            max_total: 110,
            max_text: 12,
            max_items: 40,
            max_secondary_btn: 45,
            drop_numeric_text: true,
        }),
        AppProfile::Terminal => Some(ProfileBudget {
            max_total: 50,
            max_text: 15,
            max_items: 15,
            max_secondary_btn: 15,
            drop_numeric_text: false,
        }),
        AppProfile::EditorOffice => Some(ProfileBudget {
            max_total: 95,
            max_text: 15,
            max_items: 25,
            max_secondary_btn: 45,
            drop_numeric_text: false,
        }),
        AppProfile::Generic => None,
    }
}

/// Détecte si la fenêtre active est un navigateur Web majeur.
pub(crate) fn is_browser_window(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    [
        "google chrome",
        "microsoft edge",
        "brave",
        "mozilla firefox",
        "opera",
        "vivaldi",
        "arc",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

/// Détecte la famille d'application Windows à partir du nom de processus, de la classe Win32 et du titre.
pub(crate) fn detect_app_profile(
    process_name: &str,
    class_name: &str,
    window_title: &str,
) -> AppProfile {
    let proc_lower = process_name.trim().to_ascii_lowercase();
    let cls_lower = class_name.trim().to_ascii_lowercase();
    let title_lower = window_title.trim().to_ascii_lowercase();

    // 1. Explorateur Windows (prioritaire sur le bureau / shell `explorer.exe`)
    if matches!(cls_lower.as_str(), "cabinetwclass" | "explorewclass")
        || (proc_lower == "explorer.exe"
            && (title_lower.contains("explorateur") || title_lower.contains("file explorer")))
    {
        return AppProfile::Explorer;
    }

    // 2. Navigateurs Web majeurs (avant Electron `chrome_widgetwin_1`)
    if matches!(
        proc_lower.as_str(),
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "arc.exe"
            | "comet.exe"
    ) || is_browser_window(window_title)
    {
        return AppProfile::Browser;
    }

    // 3. VS Code / IDEs / Apps Electron
    if matches!(
        proc_lower.as_str(),
        "code.exe"
            | "code - insiders.exe"
            | "cursor.exe"
            | "windsurf.exe"
            | "discord.exe"
            | "slack.exe"
            | "notion.exe"
            | "spotify.exe"
            | "obsidian.exe"
    ) || title_lower.contains("visual studio code")
        || title_lower.contains(" - cursor")
        || title_lower.contains(" - discord")
        || cls_lower == "chrome_widgetwin_1"
    {
        return AppProfile::ElectronIde;
    }

    // 4. Terminaux Windows
    if matches!(
        proc_lower.as_str(),
        "windowsterminal.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "cmd.exe"
            | "conhost.exe"
            | "alacritty.exe"
            | "wezterm-gui.exe"
            | "mintty.exe"
    ) || matches!(
        cls_lower.as_str(),
        "cascadia_hosting_window_class" | "consolewindowclass"
    ) || title_lower.contains("powershell")
        || title_lower.contains("invite de commandes")
        || title_lower.contains("command prompt")
        || title_lower.contains("windows terminal")
    {
        return AppProfile::Terminal;
    }

    // 5. Bloc-notes & suite Office
    if matches!(
        proc_lower.as_str(),
        "notepad.exe"
            | "winword.exe"
            | "excel.exe"
            | "powerpnt.exe"
            | "onenote.exe"
            | "soffice.bin"
            | "wordpad.exe"
    ) || matches!(
        cls_lower.as_str(),
        "notepad" | "opusapp" | "xlmain" | "pptframeclass"
    ) || title_lower.contains("bloc-notes")
        || title_lower.contains("notepad")
        || title_lower.contains(" - word")
        || title_lower.contains(" - excel")
        || title_lower.contains(" - powerpoint")
    {
        return AppProfile::EditorOffice;
    }

    AppProfile::Generic
}

pub(crate) fn effective_depth_for_profile(profile: AppProfile, max_depth: usize) -> usize {
    match profile {
        AppProfile::Browser => max_depth.max(16),
        AppProfile::ElectronIde => max_depth.max(14),
        AppProfile::Explorer | AppProfile::EditorOffice => max_depth.max(10),
        AppProfile::Terminal => max_depth.max(8),
        AppProfile::Generic => max_depth.max(1),
    }
}

fn query_window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn query_window_process_name(hwnd: HWND) -> String {
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return String::new();
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return String::new();
    };
    let mut buf = vec![0u16; 512];
    let mut size = buf.len() as u32;
    let res = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
    };
    let _ = unsafe { CloseHandle(handle) };
    if res.is_err() || size == 0 {
        return String::new();
    }
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    full.rsplit(['\\', '/'])
        .next()
        .unwrap_or(&full)
        .to_ascii_lowercase()
}

fn is_punctuation_only(s: &str) -> bool {
    let trimmed = s.trim();
    trimmed.is_empty() || !trimmed.chars().any(|c| c.is_alphanumeric())
}

fn is_numeric_only(s: &str) -> bool {
    let trimmed = s.trim();
    !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit())
}

/// Applique un filtrage adaptatif par priorité (préserve l'ordre initial et garantit que
/// les contrôles clés — `focused`, `Input`, `Edit`, `Tab`, `Dialog` — ne sont jamais évincés).
pub(crate) fn apply_app_profile(profile: AppProfile, nodes: Vec<UiNode>) -> Vec<UiNode> {
    let Some(budget) = budget_for_profile(profile) else {
        return nodes;
    };

    let interactive_names: HashSet<String> = nodes
        .iter()
        .filter(|n| n.role != UiRole::Text && !n.name.trim().is_empty())
        .map(|n| n.name.trim().to_ascii_lowercase())
        .collect();

    // Passe 1 : élimine les textes bruités (ponctuation, doublons d'un contrôle interactif, numéros de ligne IDE).
    let candidates: Vec<UiNode> = nodes
        .into_iter()
        .filter(|n| {
            if n.role != UiRole::Text {
                return true;
            }
            if is_punctuation_only(&n.name) {
                return false;
            }
            if budget.drop_numeric_text && is_numeric_only(&n.name) {
                return false;
            }
            let lower = n.name.trim().to_ascii_lowercase();
            !interactive_names.contains(&lower)
        })
        .collect();

    // Passe 2 : sélection par paliers de priorité sans casser l'ordre visuel.
    let mut keep = vec![false; candidates.len()];
    let mut kept_total = 0usize;
    let mut kept_items = 0usize;
    let mut kept_secondary = 0usize;
    let mut kept_text = 0usize;

    // Tier 0 : contrôles critiques (focus, saisie, éditeur, onglets, dialogues).
    for (i, n) in candidates.iter().enumerate() {
        if kept_total >= budget.max_total {
            break;
        }
        let is_tier0 = n.focused
            || matches!(
                n.role,
                UiRole::Input | UiRole::Edit | UiRole::Tab | UiRole::Dialog
            );
        if is_tier0 {
            keep[i] = true;
            kept_total += 1;
        }
    }

    // Tier 1 : éléments interactifs secondaires et listes/fichiers selon le budget du profil.
    for (i, n) in candidates.iter().enumerate() {
        if kept_total >= budget.max_total {
            break;
        }
        if keep[i] || n.role == UiRole::Text {
            continue;
        }
        match n.role {
            UiRole::Item if kept_items < budget.max_items => {
                keep[i] = true;
                kept_items += 1;
                kept_total += 1;
            }
            UiRole::List => {
                keep[i] = true;
                kept_total += 1;
            }
            UiRole::Btn | UiRole::Menu | UiRole::Link | UiRole::Chk | UiRole::Radio
                if kept_secondary < budget.max_secondary_btn =>
            {
                keep[i] = true;
                kept_secondary += 1;
                kept_total += 1;
            }
            _ => {}
        }
    }

    // Tier 2 : textes informatifs restants dans la limite `max_text`.
    for (i, n) in candidates.iter().enumerate() {
        if kept_total >= budget.max_total || kept_text >= budget.max_text {
            break;
        }
        if keep[i] || n.role != UiRole::Text {
            continue;
        }
        keep[i] = true;
        kept_text += 1;
        kept_total += 1;
    }

    let mut out = Vec::with_capacity(kept_total);
    for (i, mut node) in candidates.into_iter().enumerate() {
        if keep[i] {
            node.id = out.len() as u32 + 1;
            out.push(node);
        }
    }
    out
}

/// Compacte les nœuds d'un navigateur : conserve tous les éléments interactifs/structurels et
/// plafonne les nœuds `Text` décoratifs pour éviter de saturer le budget tokens sur YouTube/GitHub.
#[cfg(test)]
pub(crate) fn compact_browser_nodes(nodes: Vec<UiNode>) -> Vec<UiNode> {
    apply_app_profile(AppProfile::Browser, nodes)
}

/// Emballe des pixels BGR 24-bit top-down (lignes alignées sur 4 octets) dans un fichier BMP standard.
pub(crate) fn build_bmp_24(width: u32, height: u32, top_down_bgr_padded: &[u8]) -> Vec<u8> {
    let file_header_size = 14u32;
    let info_header_size = 40u32;
    let pixel_offset = file_header_size + info_header_size;
    let file_size = pixel_offset + top_down_bgr_padded.len() as u32;

    let mut bmp = Vec::with_capacity(file_size as usize);
    // En-tête BITMAPFILEHEADER (14 octets)
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&pixel_offset.to_le_bytes());
    // En-tête BITMAPINFOHEADER (40 octets, height négatif = top-down)
    bmp.extend_from_slice(&info_header_size.to_le_bytes());
    bmp.extend_from_slice(&(width as i32).to_le_bytes());
    bmp.extend_from_slice(&(-(height as i32)).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes()); // planes
    bmp.extend_from_slice(&24u16.to_le_bytes()); // bpp
    bmp.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    bmp.extend_from_slice(&(top_down_bgr_padded.len() as u32).to_le_bytes());
    bmp.extend_from_slice(&0i32.to_le_bytes());
    bmp.extend_from_slice(&0i32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(top_down_bgr_padded);
    bmp
}

struct Walk {
    max_depth: usize,
    nodes: Vec<UiNode>,
}

impl Walk {
    fn visit_children(&mut self, parent: &IUIAutomationElement, depth: usize) {
        if depth > self.max_depth || self.nodes.len() >= MAX_NODES {
            return;
        }
        let Ok(children) = (unsafe { parent.GetCachedChildren() }) else {
            return;
        };
        let count = unsafe { children.Length() }.unwrap_or(0);
        for i in 0..count {
            if self.nodes.len() >= MAX_NODES {
                return;
            }
            if let Ok(el) = unsafe { children.GetElement(i) } {
                self.visit(&el, depth);
            }
        }
    }

    fn visit(&mut self, el: &IUIAutomationElement, depth: usize) {
        let control_type = unsafe {
            // Élément hors écran : on ignore tout son sous-arbre.
            if el.CachedIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
                return;
            }
            let bounds = match el.CachedBoundingRectangle() {
                Ok(r) => rect_from_win(r),
                Err(_) => return,
            };
            let control_type = el.CachedControlType().map(|c| c.0).unwrap_or(0);
            let name = el
                .CachedName()
                .map(|b| bstr_to_string(&b))
                .unwrap_or_default();
            let name = truncate_chars(&name, MAX_NAME_CHARS);

            if let Some(role) = map_control_type(control_type, depth == 1) {
                let visible = bounds.w > 0 && bounds.h > 0;
                // Un texte sans contenu ou une liste conteneur sans nom n'apporte rien à l'IA.
                let useful = !(role == UiRole::Text && name.is_empty())
                    && !(role == UiRole::List && name.is_empty());
                let duplicate = self
                    .nodes
                    .iter()
                    .any(|n| n.role == role && n.name == name && n.bounds == bounds);
                if visible && useful && !duplicate {
                    let value = match role {
                        UiRole::Input | UiRole::Edit => read_cached_value(el),
                        _ => None,
                    };
                    self.nodes.push(UiNode {
                        id: self.nodes.len() as u32 + 1,
                        role,
                        name,
                        value,
                        enabled: el.CachedIsEnabled().map(|b| b.as_bool()).unwrap_or(true),
                        focused: el
                            .CachedHasKeyboardFocus()
                            .map(|b| b.as_bool())
                            .unwrap_or(false),
                        bounds,
                    });
                }
            }
            control_type
        };
        if !is_leaf_control(control_type) {
            self.visit_children(el, depth + 1);
        }
    }
}

/// Seuil de nœuds interactifs UIA en dessous duquel l'OCR local (`Windows.Media.Ocr`) s'active.
const MIN_INTERACTIVE_FOR_SKIP_OCR: usize = 3;
/// Nombre maximal de nœuds texte renvoyés par l'OCR local (garde-fou tokens ~70-180 tok).
const MAX_OCR_NODES: usize = 55;

type OcrWordBox = (String, f32, f32, f32, f32);

/// Compte uniquement les contrôles véritablement interactifs (ignore textes décoratifs et listes).
pub(crate) fn count_interactive_nodes(nodes: &[UiNode]) -> usize {
    nodes
        .iter()
        .filter(|n| {
            matches!(
                n.role,
                UiRole::Btn
                    | UiRole::Input
                    | UiRole::Edit
                    | UiRole::Link
                    | UiRole::Menu
                    | UiRole::Tab
                    | UiRole::Chk
                    | UiRole::Radio
                    | UiRole::Item
                    | UiRole::Dialog
            )
        })
        .count()
}

/// Regroupe les mots OCR d'une même ligne en segments cliquables distincts (sépare les colonnes)
/// et décale leurs coordonnées par `(origin_x, origin_y)` en pixels écran physiques.
pub(crate) fn build_ocr_nodes_from_word_boxes(
    origin_x: i32,
    origin_y: i32,
    lines: &[Vec<OcrWordBox>],
    max_nodes: usize,
) -> Vec<UiNode> {
    let mut out = Vec::new();
    let mut seen: HashSet<(String, i32, i32, u32, u32)> = HashSet::new();

    for words in lines {
        if out.len() >= max_nodes || words.is_empty() {
            continue;
        }
        let mut segments: Vec<Vec<&OcrWordBox>> = Vec::new();
        for w in words {
            if w.0.trim().is_empty() {
                continue;
            }
            if let Some(seg) = segments.last_mut() {
                let prev = *seg.last().unwrap();
                let prev_right = prev.1 + prev.3;
                let gap = w.1 - prev_right;
                let split_threshold = (prev.4.max(w.4) * 2.5).max(40.0);
                if gap > split_threshold {
                    segments.push(vec![w]);
                } else {
                    seg.push(w);
                }
            } else {
                segments.push(vec![w]);
            }
        }

        for seg in segments {
            if out.len() >= max_nodes {
                break;
            }
            let joined = seg.iter().map(|w| w.0.trim()).collect::<Vec<_>>().join(" ");
            let name = truncate_chars(&joined, MAX_NAME_CHARS);
            if name.is_empty() || is_punctuation_only(&name) {
                continue;
            }

            let mut min_x = f32::MAX;
            let mut min_y = f32::MAX;
            let mut max_x = f32::MIN;
            let mut max_y = f32::MIN;
            for w in seg {
                min_x = min_x.min(w.1);
                min_y = min_y.min(w.2);
                max_x = max_x.max(w.1 + w.3.max(0.0));
                max_y = max_y.max(w.2 + w.4.max(0.0));
            }
            if max_x <= min_x || max_y <= min_y {
                continue;
            }

            let bounds = Rect {
                x: origin_x + min_x.round() as i32,
                y: origin_y + min_y.round() as i32,
                w: (max_x - min_x).round().max(1.0) as u32,
                h: (max_y - min_y).round().max(1.0) as u32,
            };
            let key = (
                name.to_ascii_lowercase(),
                bounds.x,
                bounds.y,
                bounds.w,
                bounds.h,
            );
            if !seen.insert(key) {
                continue;
            }
            out.push(UiNode {
                id: out.len() as u32 + 1,
                role: UiRole::Text,
                name,
                value: None,
                enabled: true,
                focused: false,
                bounds,
            });
        }
    }
    out
}

/// Fusionne les nœuds UIA existants avec les nœuds OCR en éliminant les doublons exacts.
pub(crate) fn merge_uia_and_ocr_nodes(
    uia_nodes: Vec<UiNode>,
    ocr_nodes: Vec<UiNode>,
) -> Vec<UiNode> {
    let mut seen: HashSet<(String, i32, i32, u32, u32)> = uia_nodes
        .iter()
        .map(|n| {
            (
                n.name.trim().to_ascii_lowercase(),
                n.bounds.x,
                n.bounds.y,
                n.bounds.w,
                n.bounds.h,
            )
        })
        .collect();
    let mut merged = uia_nodes;
    for node in ocr_nodes {
        let key = (
            node.name.trim().to_ascii_lowercase(),
            node.bounds.x,
            node.bounds.y,
            node.bounds.w,
            node.bounds.h,
        );
        if seen.insert(key) {
            merged.push(node);
        }
    }
    for (idx, node) in merged.iter_mut().enumerate() {
        node.id = idx as u32 + 1;
    }
    merged
}

/// Vérifie rapidement qu'un tampon BGRA8 contient du contenu réel (pas tout noir ni aplat uniforme).
pub(crate) fn is_bgra_buffer_non_blank(bgra: &[u8]) -> bool {
    let pixels = bgra.as_chunks::<4>().0;
    if pixels.is_empty() {
        return false;
    }
    let stride = (pixels.len() / 4096).max(1);
    let first = pixels[0];
    let mut diff_count = 0usize;
    for px in pixels.iter().step_by(stride) {
        let db = (px[0] as i16 - first[0] as i16).abs();
        let dg = (px[1] as i16 - first[1] as i16).abs();
        let dr = (px[2] as i16 - first[2] as i16).abs();
        if db > 8 || dg > 8 || dr > 8 {
            diff_count += 1;
            if diff_count >= 2 {
                return true;
            }
        }
    }
    false
}

/// Capture le rendu direct d'une fenêtre via `PrintWindow(PW_RENDERFULLCONTENT)` en mémoire.
/// Fonctionne même lorsque la fenêtre est recouverte par une autre app ou par l'overlay HUD.
fn try_print_window_bgra(hwnd: HWND, window_bounds: Rect, max_dim: u32) -> Option<(Rect, Vec<u8>)> {
    if hwnd.0.is_null() {
        return None;
    }
    let region = Rect {
        x: window_bounds.x,
        y: window_bounds.y,
        w: window_bounds.w.min(max_dim),
        h: window_bounds.h.min(max_dim),
    };
    if region.w < 16 || region.h < 16 {
        return None;
    }

    let w = region.w as i32;
    let h = region.h as i32;
    let mut pixels = vec![0u8; (region.w * region.h * 4) as usize];

    let lines = unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return None;
        }
        let hbm = CreateCompatibleBitmap(screen_dc, w, h);
        if hbm.is_invalid() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return None;
        }
        let old = SelectObject(mem_dc, hbm.into());
        let ok = PrintWindow(hwnd, mem_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let copied = if ok {
            GetDIBits(
                mem_dc,
                hbm,
                0,
                region.h,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        SelectObject(mem_dc, old);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        copied
    };

    if lines == 0 || !is_bgra_buffer_non_blank(&pixels) {
        return None;
    }
    for px in pixels.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    Some((region, pixels))
}

/// Capture uniquement la fenêtre cible en mémoire (BGRA8 top-down, zéro écriture disque).
/// Tente d'abord `PrintWindow(PW_RENDERFULLCONTENT)` (y compris fenêtre recouverte),
/// puis retombe sur `BitBlt` écran si nécessaire.
fn capture_window_bgra(hwnd: HWND, window_bounds: Rect) -> Result<(Rect, Vec<u8>), String> {
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600).max(64);
    if let Some(direct) = try_print_window_bgra(hwnd, window_bounds, max_dim) {
        return Ok(direct);
    }

    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let mut region = clamp_region_to_virtual_screen(window_bounds, vx, vy, vw, vh)?;
    region.w = region.w.min(max_dim);
    region.h = region.h.min(max_dim);
    if region.w < 16 || region.h < 16 {
        return Err("Fenêtre trop petite pour OCR local".into());
    }

    let w = region.w as i32;
    let h = region.h as i32;
    let mut pixels = vec![0u8; (region.w * region.h * 4) as usize];

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("GetDC a échoué pour OCR local".into());
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return Err("CreateCompatibleDC a échoué pour OCR local".into());
        }
        let hbm = CreateCompatibleBitmap(screen_dc, w, h);
        if hbm.is_invalid() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err("CreateCompatibleBitmap a échoué pour OCR local".into());
        }
        let old = SelectObject(mem_dc, hbm.into());
        let blt_res = BitBlt(
            mem_dc,
            0,
            0,
            w,
            h,
            Some(screen_dc),
            region.x,
            region.y,
            SRCCOPY,
        );
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = if blt_res.is_ok() {
            GetDIBits(
                mem_dc,
                hbm,
                0,
                region.h,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        SelectObject(mem_dc, old);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);

        if let Err(e) = blt_res {
            return Err(format!("BitBlt OCR a échoué : {e}"));
        }
        if lines == 0 {
            return Err("GetDIBits OCR n'a retourné aucune ligne".into());
        }
    }

    for px in pixels.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    Ok((region, pixels))
}

impl WindowsAdapter {
    fn ocr_engine(&mut self) -> Option<OcrEngine> {
        if let Some(cached) = &self.ocr_engine {
            return cached.clone();
        }
        let created = OcrEngine::TryCreateFromUserProfileLanguages().ok();
        self.ocr_engine = Some(created.clone());
        created
    }

    /// Exécute l'OCR local `Windows.Media.Ocr` en mémoire sur la fenêtre cible (0 token image).
    /// Dégradation silencieuse si aucun pack de langue OCR Windows n'est disponible.
    fn recognize_window_ocr(&mut self, hwnd: HWND, window_bounds: Rect) -> Vec<UiNode> {
        if window_bounds.w < 16 || window_bounds.h < 16 {
            return Vec::new();
        }
        let Some(engine) = self.ocr_engine() else {
            return Vec::new();
        };
        let Ok((capture_rect, bgra)) = capture_window_bgra(hwnd, window_bounds) else {
            return Vec::new();
        };
        let Ok(ibuf) = CryptographicBuffer::CreateFromByteArray(&bgra) else {
            return Vec::new();
        };
        let Ok(bitmap) = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            capture_rect.w as i32,
            capture_rect.h as i32,
        ) else {
            return Vec::new();
        };
        let Ok(op) = engine.RecognizeAsync(&bitmap) else {
            return Vec::new();
        };
        let Ok(result) = op.join() else {
            return Vec::new();
        };
        let Ok(ocr_lines) = result.Lines() else {
            return Vec::new();
        };

        let mut raw_lines: Vec<Vec<OcrWordBox>> = Vec::new();
        for line in ocr_lines {
            let Ok(words) = line.Words() else { continue };
            let mut row = Vec::new();
            for word in words {
                let (Ok(text), Ok(rect)) = (word.Text(), word.BoundingRect()) else {
                    continue;
                };
                row.push((
                    String::from_utf16_lossy(&text),
                    rect.X,
                    rect.Y,
                    rect.Width,
                    rect.Height,
                ));
            }
            if !row.is_empty() {
                raw_lines.push(row);
            }
        }
        build_ocr_nodes_from_word_boxes(capture_rect.x, capture_rect.y, &raw_lines, MAX_OCR_NODES)
    }

    /// Cherche une icône d'application dans la barre des tâches Windows (`Shell_TrayWnd`) via UIA.
    pub fn find_taskbar_icon(&mut self, app_name: &str) -> Option<(String, Rect)> {
        ensure_dpi_aware();
        let class_utf16: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let hwnd = unsafe { FindWindowW(PCWSTR(class_utf16.as_ptr()), PCWSTR::null()) }.ok()?;
        if hwnd.0.is_null() {
            return None;
        }
        let automation = self.automation().ok()?;
        let cache_req = self.cache_request().ok()?;
        unsafe {
            let root = automation
                .ElementFromHandleBuildCache(hwnd, &cache_req)
                .ok()?;
            let mut walk = Walk {
                max_depth: 6,
                nodes: Vec::new(),
            };
            walk.visit_children(&root, 1);
            walk.nodes.truncate(120);
            match_taskbar_icon_in_nodes(&walk.nodes, app_name)
        }
    }

    fn snapshot_hwnd(&mut self, hwnd: HWND, max_depth: usize) -> Result<UiSnapshot, String> {
        ensure_dpi_aware();
        let automation = self.automation()?;
        let cache_req = self.cache_request()?;
        unsafe {
            let root = automation
                .ElementFromHandleBuildCache(hwnd, &cache_req)
                .map_err(|e| format!("ElementFromHandleBuildCache a échoué : {e}"))?;

            let raw_title = root
                .CachedName()
                .map(|b| bstr_to_string(&b))
                .unwrap_or_default();
            let bounds = root
                .CachedBoundingRectangle()
                .map(rect_from_win)
                .unwrap_or(Rect {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0,
                });

            let proc_name = query_window_process_name(hwnd);
            let class_name = query_window_class_name(hwnd);
            let is_popup_menu = is_context_menu_window_class(&class_name);
            let profile = detect_app_profile(&proc_name, &class_name, &raw_title);
            let effective_depth = if is_popup_menu {
                max_depth.max(12)
            } else {
                effective_depth_for_profile(profile, max_depth)
            };

            let mut walk = Walk {
                max_depth: effective_depth,
                nodes: Vec::new(),
            };
            walk.visit_children(&root, 1);

            let mut nodes = if is_popup_menu {
                clean_context_menu_nodes(walk.nodes)
            } else {
                apply_app_profile(profile, walk.nodes)
            };
            if count_interactive_nodes(&nodes) < MIN_INTERACTIVE_FOR_SKIP_OCR {
                let ocr_nodes = self.recognize_window_ocr(hwnd, bounds);
                if !ocr_nodes.is_empty() {
                    nodes = merge_uia_and_ocr_nodes(nodes, ocr_nodes);
                }
            }

            let window_title = if is_popup_menu && raw_title.trim().is_empty() {
                "Menu contextuel".to_string()
            } else {
                truncate_chars(&raw_title, MAX_NAME_CHARS)
            };

            Ok(UiSnapshot {
                window_id: format!("hwnd-{:x}", hwnd.0 as usize),
                window_title,
                bounds,
                nodes,
            })
        }
    }
}

/// Détecte les classes Win32 / XAML / navigateurs / Electron correspondant à un menu contextuel popup.
pub(crate) fn is_context_menu_window_class(class_name: &str) -> bool {
    matches!(
        class_name.trim().to_ascii_lowercase().as_str(),
        "#32768"
            | "xaml_windowedpopupclass"
            | "popuphost"
            | "chrome_widgetwin_2"
            | "mozilladropshadowwindowclass"
            | "menusite"
    )
}

struct ContextMenuSearch {
    found: Option<HWND>,
}

unsafe extern "system" fn find_context_menu_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut ContextMenuSearch);
    if state.found.is_some() {
        return BOOL::from(true);
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL::from(true);
    }
    let mut rect = RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return BOOL::from(true);
    }
    let bounds = rect_from_win(rect);
    if bounds.w < 30 || bounds.h < 20 {
        return BOOL::from(true);
    }
    let class_name = query_window_class_name(hwnd);
    if is_context_menu_window_class(&class_name) {
        state.found = Some(hwnd);
    }
    BOOL::from(true)
}

fn find_visible_context_menu_hwnd() -> Option<HWND> {
    let mut state = ContextMenuSearch { found: None };
    let lparam = LPARAM(&mut state as *mut ContextMenuSearch as isize);
    let _ = unsafe { EnumWindows(Some(find_context_menu_proc), lparam) };
    state.found
}

/// Nettoie les nœuds d'un menu contextuel : conserve tous les éléments interactifs/items de menu,
/// retire la ponctuation seule et les `Text` qui dupliquent un nom interactif, puis renumérote `1..=N`.
pub(crate) fn clean_context_menu_nodes(nodes: Vec<UiNode>) -> Vec<UiNode> {
    let interactive_names: HashSet<String> = nodes
        .iter()
        .filter(|n| n.role != UiRole::Text && !n.name.trim().is_empty())
        .map(|n| n.name.trim().to_ascii_lowercase())
        .collect();

    let mut out = Vec::new();
    for mut node in nodes {
        if node.role == UiRole::Text {
            if is_punctuation_only(&node.name) {
                continue;
            }
            let lower = node.name.trim().to_ascii_lowercase();
            if interactive_names.contains(&lower) {
                continue;
            }
        }
        node.id = out.len() as u32 + 1;
        out.push(node);
    }
    out
}

impl OsAdapter for WindowsAdapter {
    fn snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String> {
        ensure_dpi_aware();
        if let Some(menu_hwnd) = find_visible_context_menu_hwnd() {
            if let Ok(menu_snap) = self.snapshot_hwnd(menu_hwnd, max_depth) {
                if !menu_snap.nodes.is_empty() {
                    return Ok(menu_snap);
                }
            }
        }
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err("Aucune fenêtre active (GetForegroundWindow a renvoyé NULL)".into());
        }
        let fg_len = unsafe { GetWindowTextLengthW(hwnd) };
        let fg_title = if fg_len > 0 {
            let mut buf = vec![0u16; fg_len as usize + 1];
            let written = unsafe { GetWindowTextW(hwnd, &mut buf) };
            if written > 0 {
                String::from_utf16_lossy(&buf[..written as usize])
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        if is_internal_overlay_window_title(&fg_title) {
            if let Ok(windows) = self.list_windows() {
                if let Some(first) = windows.first() {
                    if let Some(raw) = parse_hwnd_id(&first.id) {
                        let fallback = HWND(raw as *mut std::ffi::c_void);
                        return self.snapshot_hwnd(fallback, max_depth);
                    }
                }
            }
        }
        self.snapshot_hwnd(hwnd, max_depth)
    }

    fn list_windows(&mut self) -> Result<Vec<WindowInfo>, String> {
        ensure_dpi_aware();
        let mut state = EnumWindowsState {
            foreground: unsafe { GetForegroundWindow() },
            windows: Vec::new(),
        };
        let lparam = LPARAM(&mut state as *mut EnumWindowsState as isize);
        unsafe {
            EnumWindows(Some(enum_windows_proc), lparam)
                .map_err(|e| format!("EnumWindows a échoué : {e}"))?;
        }
        Ok(state.windows)
    }

    fn snapshot_window(&mut self, window_id: &str, max_depth: usize) -> Result<UiSnapshot, String> {
        let trimmed = window_id.trim();
        if trimmed.is_empty() {
            return self.snapshot_active_window(max_depth);
        }
        if let Some(raw) = parse_hwnd_id(trimmed) {
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
                return Err(format!("Fenêtre Windows invalide ou fermée : '{trimmed}'"));
            }
            return self.snapshot_hwnd(hwnd, max_depth);
        }
        let lower = trimmed.to_ascii_lowercase();
        let windows = self.list_windows()?;
        let found = windows
            .iter()
            .find(|w| w.id.eq_ignore_ascii_case(&lower))
            .or_else(|| {
                windows
                    .iter()
                    .find(|w| w.title.to_ascii_lowercase().contains(&lower))
            })
            .ok_or_else(|| format!("Fenêtre introuvable : '{trimmed}'"))?;
        let raw = parse_hwnd_id(&found.id)
            .ok_or_else(|| format!("Identifiant HWND invalide : '{}'", found.id))?;
        let hwnd = HWND(raw as *mut std::ffi::c_void);
        if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return Err(format!("Fenêtre Windows invalide ou fermée : '{trimmed}'"));
        }
        self.snapshot_hwnd(hwnd, max_depth)
    }

    fn click_point(
        &mut self,
        x: i32,
        y: i32,
        button: MouseButton,
        double_click: bool,
    ) -> Result<(), String> {
        ensure_dpi_aware();
        let orig_cursor = if !is_cursor_restore_disabled() {
            let mut pt = POINT::default();
            unsafe { GetCursorPos(&mut pt) }.ok().map(|()| (pt.x, pt.y))
        } else {
            None
        };

        self.glide_mouse_to(x, y)?;
        thread::sleep(Duration::from_millis(10));

        let (down, up) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        };
        send_inputs(&[mouse_input(0, 0, 0, down), mouse_input(0, 0, 0, up)])?;
        if double_click {
            thread::sleep(Duration::from_millis(40));
            send_inputs(&[mouse_input(0, 0, 0, down), mouse_input(0, 0, 0, up)])?;
        }
        if matches!(button, MouseButton::Right) && !is_instant_mouse_enabled() {
            // Laisse le temps au popup menu Win32/XAML/navigateur de s'ouvrir avant le snapshot suivant.
            thread::sleep(Duration::from_millis(60));
        } else if !is_instant_mouse_enabled() {
            thread::sleep(Duration::from_millis(45));
        }
        if let Some(orig) = orig_cursor {
            if should_restore_cursor(orig, (x, y)) {
                let _ = unsafe { SetCursorPos(orig.0, orig.1) };
                self.last_cursor_pos = Some(orig);
            }
        }
        Ok(())
    }

    fn type_text(&mut self, text: &str, submit: bool) -> Result<(), String> {
        if !text.is_empty() && !text.is_ascii() {
            paste_unicode_via_clipboard(text)?;
            if submit {
                send_inputs(&[vk_input(VK_RETURN, false), vk_input(VK_RETURN, true)])?;
            }
            return Ok(());
        }
        let inputs = build_type_text_inputs(text, submit);
        // Envoi caractère par caractère ([down, up]) avec une courte pause :
        // évite la coalescence `VK_PACKET` / `wScan` dans les contrôles WinUI 3 (Bloc-notes Win11).
        for (i, pair) in inputs.chunks(2).enumerate() {
            if i > 0 {
                thread::sleep(Duration::from_millis(5));
            }
            send_inputs(pair)?;
        }
        Ok(())
    }

    fn press_hotkey(&mut self, keys: &[String]) -> Result<(), String> {
        if keys.is_empty() {
            return Err("Liste de touches vide dans press_hotkey".into());
        }
        let vks: Vec<VIRTUAL_KEY> = keys
            .iter()
            .map(|k| parse_virtual_key(k))
            .collect::<Result<_, _>>()?;

        let mut inputs = Vec::with_capacity(vks.len() * 2);
        for &vk in &vks {
            inputs.push(vk_input(vk, false));
        }
        for &vk in vks.iter().rev() {
            inputs.push(vk_input(vk, true));
        }
        send_inputs(&inputs)
    }

    fn scroll(
        &mut self,
        target: Option<Rect>,
        direction: ScrollDirection,
        amount: u32,
    ) -> Result<(), String> {
        ensure_dpi_aware();
        if let Some(rect) = target {
            let (cx, cy) = rect.center();
            move_mouse_to(cx, cy)?;
        }
        send_inputs(&[scroll_input(direction, amount)])
    }

    fn launch_app(&mut self, name: &str, args: &[String]) -> Result<(), String> {
        let specs = resolve_windows_launch_specs(name)?;
        let mut last_err = String::new();
        for launch in specs {
            let is_abs_path = launch.program.contains('\\') || launch.program.contains('/');
            if is_abs_path && !std::path::Path::new(&launch.program).is_file() {
                continue;
            }
            let mut cmd = std::process::Command::new(&launch.program);
            cmd.args(&launch.args);
            if !launch.program.eq_ignore_ascii_case("explorer.exe") || launch.args.is_empty() {
                cmd.args(args);
            }
            match cmd.spawn() {
                Ok(child) => {
                    let current_desktop = list_windows_desktops()
                        .into_iter()
                        .find(|d| d.is_current)
                        .map(|d| d.id);
                    record_tracked_app(&mut self.session, child.id(), name.trim(), current_desktop);
                    return Ok(());
                }
                Err(e) => last_err = e.to_string(),
            }
        }

        if let Some(shortcut) = find_start_menu_shortcut(name) {
            match std::process::Command::new("explorer.exe")
                .arg(&shortcut)
                .spawn()
            {
                Ok(child) => {
                    let current_desktop = list_windows_desktops()
                        .into_iter()
                        .find(|d| d.is_current)
                        .map(|d| d.id);
                    record_tracked_app(&mut self.session, child.id(), name.trim(), current_desktop);
                    return Ok(());
                }
                Err(e) => last_err = e.to_string(),
            }
        }

        if last_err.is_empty() {
            Err(format!(
                "Application '{name}' introuvable sur Windows (ni chemin connu, ni raccourci Menu Démarrer)."
            ))
        } else {
            Err(format!("Impossible de lancer '{name}' : {last_err}"))
        }
    }

    fn manage_desktop(
        &mut self,
        action: DesktopAction,
        desktop_id: Option<&str>,
    ) -> Result<String, String> {
        match action {
            DesktopAction::List => {
                self.prune_exited_tracked_apps();
                Ok(format!(
                    "{}{}",
                    format_desktop_list(&list_windows_desktops()),
                    format_desktop_session_summary(&self.session)
                ))
            }
            DesktopAction::Create => {
                let before = list_windows_desktops();
                if self.session.user_desktop_id.is_none() {
                    self.session.user_desktop_id =
                        before.iter().find(|d| d.is_current).map(|d| d.id.clone());
                }
                self.press_hotkey(&["Win".into(), "Ctrl".into(), "D".into()])?;
                thread::sleep(Duration::from_millis(250));
                let after = list_windows_desktops();
                let created_id = after
                    .iter()
                    .find(|d| !before.iter().any(|b| b.id == d.id))
                    .or_else(|| after.iter().find(|d| d.is_current))
                    .map(|d| d.id.clone());
                self.session.ai_desktop_id = created_id;
                Ok(format!(
                    "Created dedicated desktop\n{}{}",
                    format_desktop_list(&after),
                    format_desktop_session_summary(&self.session)
                ))
            }
            DesktopAction::Switch => {
                let target = desktop_id.ok_or_else(|| {
                    "Paramètre requis : desktop_id pour action='switch'".to_string()
                })?;
                let desktops = list_windows_desktops();
                let target_idx = resolve_desktop_index(&desktops, target)
                    .ok_or_else(|| format!("Bureau Windows introuvable : '{target}'"))?;
                let curr_idx = desktops.iter().position(|d| d.is_current).unwrap_or(0);
                if self.session.user_desktop_id.is_none() {
                    self.session.user_desktop_id = desktops.get(curr_idx).map(|d| d.id.clone());
                }
                if target_idx > curr_idx {
                    self.step_desktop_by("Right", target_idx - curr_idx)?;
                } else if curr_idx > target_idx {
                    self.step_desktop_by("Left", curr_idx - target_idx)?;
                }
                Ok(format!(
                    "{}{}",
                    format_desktop_list(&list_windows_desktops()),
                    format_desktop_session_summary(&self.session)
                ))
            }
            DesktopAction::Close => {
                let desktops = list_windows_desktops();
                if desktops.len() <= 1 {
                    return Err("Impossible de fermer le dernier bureau Windows".into());
                }
                let curr_idx = desktops.iter().position(|d| d.is_current).unwrap_or(0);
                let target_idx = if let Some(target) = desktop_id {
                    let idx = resolve_desktop_index(&desktops, target)
                        .ok_or_else(|| format!("Bureau Windows introuvable : '{target}'"))?;
                    if idx > curr_idx {
                        self.step_desktop_by("Right", idx - curr_idx)?;
                    } else if curr_idx > idx {
                        self.step_desktop_by("Left", curr_idx - idx)?;
                    }
                    idx
                } else {
                    curr_idx
                };
                let closed_id = desktops.get(target_idx).map(|d| d.id.clone());
                self.press_hotkey(&["Win".into(), "Ctrl".into(), "F4".into()])?;
                thread::sleep(Duration::from_millis(250));
                if closed_id.is_some() && self.session.ai_desktop_id == closed_id {
                    self.session.ai_desktop_id = None;
                }
                let _ = self.return_to_user_desktop();
                Ok(format!(
                    "{}{}",
                    format_desktop_list(&list_windows_desktops()),
                    format_desktop_session_summary(&self.session)
                ))
            }
        }
    }

    fn desktop_session_state(&self) -> DesktopSessionState {
        self.session.clone()
    }

    fn return_to_user_desktop(&mut self) -> Result<Option<String>, String> {
        let user_id = match self.session.user_desktop_id.clone() {
            Some(id) => id,
            None => return Ok(None),
        };
        let desktops = list_windows_desktops();
        if let Some((arrow, steps)) = plan_desktop_return(&desktops, Some(&user_id)) {
            self.step_desktop_by(arrow, steps)?;
            return Ok(Some(format!(
                "Retour automatique sur le bureau utilisateur ({user_id})"
            )));
        }
        Ok(None)
    }

    fn cleanup_desktop_session(&mut self, close_ai_desktop: bool) -> Result<String, String> {
        self.prune_exited_tracked_apps();
        let active_apps = self.session.tracked_apps.len();
        let mut closed_ai = false;

        if close_ai_desktop && active_apps == 0 {
            let desktops = list_windows_desktops();
            if let Some(ai_idx) = should_close_ai_desktop(
                &desktops,
                self.session.user_desktop_id.as_deref(),
                self.session.ai_desktop_id.as_deref(),
            ) {
                let curr_idx = desktops.iter().position(|d| d.is_current).unwrap_or(0);
                if ai_idx > curr_idx {
                    self.step_desktop_by("Right", ai_idx - curr_idx)?;
                } else if curr_idx > ai_idx {
                    self.step_desktop_by("Left", curr_idx - ai_idx)?;
                }
                self.press_hotkey(&["Win".into(), "Ctrl".into(), "F4".into()])?;
                thread::sleep(Duration::from_millis(250));
                closed_ai = true;
            }
        }

        self.session.ai_desktop_id = None;
        self.session.tracked_apps.clear();
        let returned = self.return_to_user_desktop()?;
        self.session.user_desktop_id = None;

        Ok(format!(
            "Session bureau Windows nettoyée (apps_actives={active_apps}, ai_desktop_closed={closed_ai}, returned={})",
            returned.is_some()
        ))
    }

    fn capture_region(&mut self, region: Rect) -> Result<RegionCapture, String> {
        if region.w == 0 || region.h == 0 {
            return Err("Zone de capture invalide (largeur/hauteur nulle)".into());
        }
        if region.w > MAX_REGION_CAPTURE_DIM || region.h > MAX_REGION_CAPTURE_DIM {
            return Err(format!(
                "Zone trop grande ({}x{}) : max {}x{} px (pas de screenshot plein écran)",
                region.w, region.h, MAX_REGION_CAPTURE_DIM, MAX_REGION_CAPTURE_DIM
            ));
        }
        ensure_dpi_aware();

        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let region = clamp_region_to_virtual_screen(region, vx, vy, vw, vh)?;

        let w = region.w as i32;
        let h = region.h as i32;
        let row_stride = (region.w * 3).div_ceil(4) * 4;
        let mut pixels = vec![0u8; (row_stride * region.h) as usize];

        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return Err("Impossible d'obtenir le DC écran (GetDC)".into());
            }
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.is_invalid() {
                ReleaseDC(None, screen_dc);
                return Err("Impossible de créer le DC mémoire (CreateCompatibleDC)".into());
            }
            let hbm = CreateCompatibleBitmap(screen_dc, w, h);
            if hbm.is_invalid() {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return Err("Impossible de créer le bitmap (CreateCompatibleBitmap)".into());
            }
            let old = SelectObject(mem_dc, hbm.into());
            let blt_res = BitBlt(
                mem_dc,
                0,
                0,
                w,
                h,
                Some(screen_dc),
                region.x,
                region.y,
                SRCCOPY,
            );

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 24,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let lines = if blt_res.is_ok() {
                GetDIBits(
                    mem_dc,
                    hbm,
                    0,
                    region.h,
                    Some(pixels.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };

            SelectObject(mem_dc, old);
            let _ = DeleteObject(hbm.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);

            if let Err(e) = blt_res {
                return Err(format!("BitBlt a échoué : {e}"));
            }
            if lines == 0 {
                return Err("GetDIBits n'a retourné aucune ligne".into());
            }
        }

        let bmp = build_bmp_24(region.w, region.h, &pixels);
        Ok(RegionCapture {
            mime_type: "image/bmp".into(),
            width: region.w,
            height: region.h,
            base64_data: encode_base64(&bmp),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_interactive_control_types() {
        assert_eq!(
            map_control_type(UIA_ButtonControlTypeId.0, false),
            Some(UiRole::Btn)
        );
        assert_eq!(
            map_control_type(UIA_EditControlTypeId.0, false),
            Some(UiRole::Input)
        );
        assert_eq!(
            map_control_type(UIA_DocumentControlTypeId.0, false),
            Some(UiRole::Edit)
        );
        assert_eq!(
            map_control_type(UIA_CheckBoxControlTypeId.0, false),
            Some(UiRole::Chk)
        );
        assert_eq!(
            map_control_type(UIA_ListItemControlTypeId.0, false),
            Some(UiRole::Item)
        );
    }

    #[test]
    fn skips_containers_and_only_flags_top_level_windows_as_dialogs() {
        assert_eq!(map_control_type(UIA_PaneControlTypeId.0, false), None);
        assert_eq!(map_control_type(UIA_GroupControlTypeId.0, false), None);
        assert_eq!(
            map_control_type(UIA_WindowControlTypeId.0, true),
            Some(UiRole::Dialog)
        );
        assert_eq!(map_control_type(UIA_WindowControlTypeId.0, false), None);
    }

    #[test]
    fn truncates_long_text() {
        assert_eq!(truncate_chars("  Enregistrer  ", 80), "Enregistrer");
        assert_eq!(
            truncate_chars("Ligne 1,\ncolonne\t1", 80),
            "Ligne 1, colonne 1"
        );
        assert_eq!(truncate_chars("abcdef", 3), "abc…");
    }

    #[test]
    fn rect_from_win_clamps_negative_dimensions() {
        assert_eq!(
            rect_from_win(RECT {
                left: 100,
                top: 200,
                right: 250,
                bottom: 240,
            }),
            Rect {
                x: 100,
                y: 200,
                w: 150,
                h: 40,
            }
        );
        assert_eq!(
            rect_from_win(RECT {
                left: 300,
                top: 400,
                right: 100,
                bottom: 200,
            }),
            Rect {
                x: 300,
                y: 400,
                w: 0,
                h: 0,
            }
        );
    }

    #[test]
    fn normalize_virtual_desktop_handles_primary_and_negative_monitors() {
        assert_eq!(normalize_virtual_desktop(0, 0, 0, 0, 1920, 1080), (0, 0));
        assert_eq!(
            normalize_virtual_desktop(1919, 1079, 0, 0, 1920, 1080),
            (65535, 65535)
        );
        assert_eq!(
            normalize_virtual_desktop(-1920, 0, -1920, 0, 3840, 1080),
            (0, 0)
        );
        assert_eq!(
            normalize_virtual_desktop(1919, 1079, -1920, 0, 3840, 1080),
            (65535, 65535)
        );
        assert_eq!(normalize_virtual_desktop(100, 100, 0, 0, 0, 0), (0, 0));
    }

    #[test]
    fn normalize_virtual_desktop_handles_heterogeneous_negative_top_and_left_monitors() {
        // Écran gauche 2560x1440 en (-2560, -360) + principal 1920x1080 en (0, 0)
        let (vx, vy, vw, vh) = (-2560, -360, 4480, 1440);
        assert_eq!(
            normalize_virtual_desktop(-2560, -360, vx, vy, vw, vh),
            (0, 0)
        );
        assert_eq!(
            normalize_virtual_desktop(1919, 1079, vx, vy, vw, vh),
            (65535, 65535)
        );
        let (ox, oy) = normalize_virtual_desktop(0, 0, vx, vy, vw, vh);
        assert!((ox - 37457).abs() <= 1, "ox={ox}");
        assert!((oy - 16395).abs() <= 1, "oy={oy}");
    }

    #[test]
    fn clamp_region_to_virtual_screen_supports_negative_left_monitor_and_clips_edges() {
        let (vx, vy, vw, vh) = (-1920, 0, 3840, 1080);
        // Entièrement dans l'écran secondaire de gauche
        let left = Rect {
            x: -1000,
            y: 100,
            w: 300,
            h: 200,
        };
        assert_eq!(
            clamp_region_to_virtual_screen(left, vx, vy, vw, vh),
            Ok(left)
        );
        // Déborde à gauche de l'écran secondaire : rognée proprement
        let clipped = Rect {
            x: -2020,
            y: 50,
            w: 300,
            h: 100,
        };
        assert_eq!(
            clamp_region_to_virtual_screen(clipped, vx, vy, vw, vh),
            Ok(Rect {
                x: -1920,
                y: 50,
                w: 200,
                h: 100,
            })
        );
        // Totalement hors des écrans : refusée
        let outside = Rect {
            x: -3000,
            y: 0,
            w: 200,
            h: 200,
        };
        assert!(clamp_region_to_virtual_screen(outside, vx, vy, vw, vh).is_err());
    }

    #[test]
    fn parse_hwnd_id_handles_hex_and_rejects_invalid() {
        assert_eq!(parse_hwnd_id("hwnd-1a2b"), Some(0x1a2b));
        assert_eq!(parse_hwnd_id("HWND-FF"), Some(0xff));
        assert_eq!(parse_hwnd_id("0x1234"), Some(0x1234));
        assert_eq!(parse_hwnd_id("hwnd-0"), None);
        assert_eq!(parse_hwnd_id("hwnd-xyz"), None);
        assert_eq!(parse_hwnd_id(""), None);
        assert_eq!(parse_hwnd_id("notepad"), None);
    }

    #[test]
    fn parse_virtual_key_handles_modifiers_letters_digits_and_specials() {
        assert_eq!(parse_virtual_key("Ctrl"), Ok(VK_CONTROL));
        assert_eq!(parse_virtual_key("alt"), Ok(VK_MENU));
        assert_eq!(parse_virtual_key("Shift"), Ok(VK_SHIFT));
        assert_eq!(parse_virtual_key("Win"), Ok(VK_LWIN));
        assert_eq!(parse_virtual_key("Cmd"), Ok(VK_LWIN));
        assert_eq!(parse_virtual_key("Esc"), Ok(VK_ESCAPE));
        assert_eq!(parse_virtual_key("Enter"), Ok(VK_RETURN));
        assert_eq!(parse_virtual_key("Backspace"), Ok(VK_BACK));
        assert_eq!(parse_virtual_key(" "), Ok(VK_SPACE));
        assert_eq!(parse_virtual_key("a"), Ok(VK_A));
        assert_eq!(parse_virtual_key("S"), Ok(VIRTUAL_KEY(VK_A.0 + 18)));
        assert_eq!(parse_virtual_key("0"), Ok(VK_0));
        assert_eq!(parse_virtual_key("9"), Ok(VIRTUAL_KEY(VK_0.0 + 9)));
        assert_eq!(parse_virtual_key("F1"), Ok(VK_F1));
        assert_eq!(parse_virtual_key("f12"), Ok(VIRTUAL_KEY(VK_F1.0 + 11)));
    }

    #[test]
    fn parse_virtual_key_rejects_unknown_keys() {
        assert!(parse_virtual_key("F13").is_err());
        assert!(parse_virtual_key("F0").is_err());
        assert!(parse_virtual_key("hyper").is_err());
        assert!(parse_virtual_key("").is_err());
    }

    #[test]
    fn build_type_text_inputs_encodes_unicode_newlines_and_submit() {
        let inputs = build_type_text_inputs("é\r\n\t", true);
        // é (2) + \r ignoré (0) + \n -> VK_RETURN (2) + \t -> VK_TAB (2) + submit -> VK_RETURN (2)
        assert_eq!(inputs.len(), 8);
        unsafe {
            assert_eq!(inputs[0].Anonymous.ki.wScan, 'é' as u16);
            assert_eq!(inputs[0].Anonymous.ki.dwFlags, KEYEVENTF_UNICODE);
            assert_eq!(
                inputs[1].Anonymous.ki.dwFlags,
                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
            );
            assert_eq!(inputs[2].Anonymous.ki.wVk, VK_RETURN);
            assert_eq!(inputs[4].Anonymous.ki.wVk, VK_TAB);
            assert_eq!(inputs[6].Anonymous.ki.wVk, VK_RETURN);
            assert_eq!(inputs[7].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        }
    }

    #[test]
    fn scroll_input_encodes_signed_wheel_delta() {
        let up = scroll_input(ScrollDirection::Up, 3);
        let down = scroll_input(ScrollDirection::Down, 2);
        let right = scroll_input(ScrollDirection::Right, 1);
        let left = scroll_input(ScrollDirection::Left, 4);
        unsafe {
            assert_eq!(up.Anonymous.mi.dwFlags, MOUSEEVENTF_WHEEL);
            assert_eq!(up.Anonymous.mi.mouseData as i32, 360);
            assert_eq!(down.Anonymous.mi.dwFlags, MOUSEEVENTF_WHEEL);
            assert_eq!(down.Anonymous.mi.mouseData as i32, -240);
            assert_eq!(right.Anonymous.mi.dwFlags, MOUSEEVENTF_HWHEEL);
            assert_eq!(right.Anonymous.mi.mouseData as i32, 120);
            assert_eq!(left.Anonymous.mi.dwFlags, MOUSEEVENTF_HWHEEL);
            assert_eq!(left.Anonymous.mi.mouseData as i32, -480);
        }
    }

    #[test]
    fn resolve_windows_app_candidates_maps_aliases_and_rejects_empty() {
        assert!(resolve_windows_app_candidates("   ").is_err());
        assert_eq!(
            resolve_windows_app_candidates("Bloc-notes").unwrap(),
            vec!["notepad.exe"]
        );
        assert_eq!(
            resolve_windows_app_candidates("Calculator").unwrap(),
            vec!["calc.exe"]
        );
        let chrome = resolve_windows_app_candidates("chrome").unwrap();
        assert!(chrome.contains(&"chrome.exe".to_string()));
        assert_eq!(
            resolve_windows_app_candidates("mytool.exe").unwrap(),
            vec!["mytool.exe"]
        );
    }

    #[test]
    fn resolve_windows_launch_specs_handles_discord_spotify_office_and_settings() {
        let discord = resolve_windows_launch_specs("Discord").unwrap();
        assert!(discord.iter().any(|s| {
            s.program.ends_with(r"Discord\Update.exe")
                && s.args == vec!["--processStart", "Discord.exe"]
        }));

        let spotify = resolve_windows_launch_specs("spotify").unwrap();
        assert!(spotify
            .iter()
            .any(|s| s.program == "explorer.exe" && s.args == vec!["spotify:"]));

        let word = resolve_windows_launch_specs("Microsoft Word").unwrap();
        assert!(word.iter().any(|s| s.program.ends_with("WINWORD.EXE")));

        let settings = resolve_windows_launch_specs("Paramètres").unwrap();
        assert_eq!(
            settings,
            vec![WindowsLaunchSpec {
                program: "explorer.exe".into(),
                args: vec!["ms-settings:".into()],
            }]
        );
    }

    #[test]
    fn match_start_menu_shortcut_ranks_exact_over_prefix_and_skips_uninstall() {
        let list = vec![
            std::path::PathBuf::from(r"C:\Menu\Uninstall Discord.lnk"),
            std::path::PathBuf::from(r"C:\Menu\Discord PTB.lnk"),
            std::path::PathBuf::from(r"C:\Menu\Discord.lnk"),
            std::path::PathBuf::from(r"C:\Menu\Blender 4.2.lnk"),
            std::path::PathBuf::from(r"C:\Menu\Blender Manual.lnk"),
        ];
        assert_eq!(
            match_start_menu_shortcut_in_list(&list, "discord"),
            Some(std::path::PathBuf::from(r"C:\Menu\Discord.lnk"))
        );
        assert_eq!(
            match_start_menu_shortcut_in_list(&list, "blender"),
            Some(std::path::PathBuf::from(r"C:\Menu\Blender 4.2.lnk"))
        );
        assert_eq!(
            match_start_menu_shortcut_in_list(&list, "nonexistentapp"),
            None
        );
    }

    #[test]
    fn match_taskbar_icon_finds_fr_and_en_apps_and_skips_shell_chrome() {
        let mk = |id: u32, role: UiRole, name: &str, x: i32| UiNode {
            id,
            role,
            name: name.into(),
            value: None,
            bounds: Rect {
                x,
                y: 1032,
                w: 44,
                h: 48,
            },
            enabled: true,
            focused: false,
        };
        let nodes = vec![
            mk(1, UiRole::Btn, "Démarrer", 500),
            mk(2, UiRole::Btn, "Rechercher", 550),
            mk(3, UiRole::Btn, "Widgets", 40),
            mk(
                4,
                UiRole::Btn,
                "Discord - 1 fenêtre en cours d'exécution",
                650,
            ),
            mk(5, UiRole::Btn, "Google Chrome - 2 running windows", 700),
            mk(6, UiRole::Btn, "Explorateur de fichiers", 750),
        ];

        assert_eq!(
            match_taskbar_icon_in_nodes(&nodes, "discord"),
            Some((
                "Discord".into(),
                Rect {
                    x: 650,
                    y: 1032,
                    w: 44,
                    h: 48,
                }
            ))
        );
        assert_eq!(
            match_taskbar_icon_in_nodes(&nodes, "chrome").map(|(l, _)| l),
            Some("Google Chrome".into())
        );
        assert_eq!(
            match_taskbar_icon_in_nodes(&nodes, "explorer").map(|(l, _)| l),
            Some("Explorateur de fichiers".into())
        );
        assert_eq!(match_taskbar_icon_in_nodes(&nodes, "widgets"), None);
        assert_eq!(match_taskbar_icon_in_nodes(&nodes, "démarrer"), None);
    }

    #[test]
    fn window_title_matches_app_detects_active_foreground_app() {
        assert!(window_title_matches_app("@MEE6 - Discord", "discord"));
        assert!(window_title_matches_app(
            "Alan Turing — Wikipédia - Google Chrome",
            "chrome"
        ));
        assert!(window_title_matches_app(
            "main.rs - Cluser - Visual Studio Code",
            "vscode"
        ));
        assert!(!window_title_matches_app("Calculatrice", "discord"));
    }

    #[test]
    fn format_win_guid_matches_windows_layout() {
        let bytes: [u8; 16] = [
            0x33, 0x22, 0x11, 0x00, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ];
        assert_eq!(
            format_win_guid(&bytes),
            "{00112233-4455-6677-8899-aabbccddeeff}"
        );
    }

    #[test]
    fn parse_virtual_desktop_ids_splits_16_byte_chunks() {
        let mut raw = vec![0u8; 32];
        raw[0] = 1;
        raw[16] = 2;
        raw.extend_from_slice(&[0xaa, 0xbb]); // reliquat ignoré
        let ids = parse_virtual_desktop_ids(&raw);
        assert_eq!(ids.len(), 2);
        assert_eq!(ids[0], "{00000001-0000-0000-0000-000000000000}");
        assert_eq!(ids[1], "{00000002-0000-0000-0000-000000000000}");
    }

    #[test]
    fn resolve_desktop_index_matches_guid_index_and_name() {
        let desktops = vec![
            DesktopInfo {
                id: "{00000001-0000-0000-0000-000000000000}".into(),
                index: 0,
                name: "Bureau 1".into(),
                is_current: true,
            },
            DesktopInfo {
                id: "{00000002-0000-0000-0000-000000000000}".into(),
                index: 1,
                name: "Bureau IA".into(),
                is_current: false,
            },
        ];
        assert_eq!(
            resolve_desktop_index(&desktops, "00000002-0000-0000-0000-000000000000"),
            Some(1)
        );
        assert_eq!(resolve_desktop_index(&desktops, "desktop-2"), Some(1));
        assert_eq!(resolve_desktop_index(&desktops, "1"), Some(0));
        assert_eq!(resolve_desktop_index(&desktops, "bureau ia"), Some(1));
        assert_eq!(resolve_desktop_index(&desktops, "inconnu"), None);
    }

    #[test]
    fn is_browser_window_detects_major_browsers() {
        assert!(is_browser_window("YouTube - Google Chrome"));
        assert!(is_browser_window("GitHub - Microsoft Edge"));
        assert!(is_browser_window("Docs — Mozilla Firefox"));
        assert!(is_browser_window("Dashboard - Brave"));
        assert!(!is_browser_window("Sans titre – Bloc-notes"));
    }

    #[test]
    fn compact_browser_nodes_caps_text_and_keeps_interactive() {
        let mut nodes = Vec::new();
        for i in 1..=50 {
            nodes.push(UiNode {
                id: i,
                role: UiRole::Text,
                name: format!("Texte {i}"),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: 0,
                    y: i as i32 * 10,
                    w: 100,
                    h: 16,
                },
            });
        }
        nodes.push(UiNode {
            id: 51,
            role: UiRole::Btn,
            name: "Rechercher".into(),
            value: None,
            enabled: true,
            focused: false,
            bounds: Rect {
                x: 200,
                y: 10,
                w: 80,
                h: 30,
            },
        });
        let compacted = compact_browser_nodes(nodes);
        assert_eq!(compacted.len(), MAX_BROWSER_TEXT_NODES + 1);
        assert_eq!(compacted.last().unwrap().name, "Rechercher");
        assert_eq!(
            compacted.last().unwrap().id,
            (MAX_BROWSER_TEXT_NODES + 1) as u32
        );
    }

    #[test]
    fn build_bmp_24_produces_valid_header() {
        let raw = vec![0x11, 0x22, 0x33, 0x00]; // 1x1 BGR + 1 octet padding
        let bmp = build_bmp_24(1, 1, &raw);
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 58);
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 54);
        assert_eq!(i32::from_le_bytes(bmp[18..22].try_into().unwrap()), 1);
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), -1);
    }

    #[test]
    fn capture_region_rejects_empty_or_oversized_regions() {
        let mut adapter = WindowsAdapter::default();
        assert!(adapter
            .capture_region(Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 10
            })
            .is_err());
        assert!(adapter
            .capture_region(Rect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080
            })
            .is_err());
    }

    #[test]
    fn detect_app_profile_identifies_all_major_windows_apps() {
        assert_eq!(
            detect_app_profile("chrome.exe", "Chrome_WidgetWin_1", "GitHub - Google Chrome"),
            AppProfile::Browser
        );
        assert_eq!(
            detect_app_profile("msedge.exe", "Chrome_WidgetWin_1", "Nouvel onglet"),
            AppProfile::Browser
        );
        assert_eq!(
            detect_app_profile("custom.exe", "CustomClass", "Docs — Mozilla Firefox"),
            AppProfile::Browser
        );
        assert_eq!(
            detect_app_profile("explorer.exe", "CabinetWClass", "Téléchargements"),
            AppProfile::Explorer
        );
        assert_eq!(
            detect_app_profile("explorer.exe", "OtherClass", "Explorateur de fichiers"),
            AppProfile::Explorer
        );
        assert_eq!(
            detect_app_profile("code.exe", "Chrome_WidgetWin_1", "main.rs - NoNameProject"),
            AppProfile::ElectronIde
        );
        assert_eq!(
            detect_app_profile("discord.exe", "Chrome_WidgetWin_1", "@MEE6 - Discord"),
            AppProfile::ElectronIde
        );
        assert_eq!(
            detect_app_profile("app.exe", "Chrome_WidgetWin_1", "Mon App Electron"),
            AppProfile::ElectronIde
        );
        assert_eq!(
            detect_app_profile(
                "WindowsTerminal.exe",
                "CASCADIA_HOSTING_WINDOW_CLASS",
                "PowerShell"
            ),
            AppProfile::Terminal
        );
        assert_eq!(
            detect_app_profile("cmd.exe", "ConsoleWindowClass", "C:\\Windows\\cmd.exe"),
            AppProfile::Terminal
        );
        assert_eq!(
            detect_app_profile("notepad.exe", "Notepad", "Sans titre – Bloc-notes"),
            AppProfile::EditorOffice
        );
        assert_eq!(
            detect_app_profile("WINWORD.EXE", "OpusApp", "Rapport - Word"),
            AppProfile::EditorOffice
        );
        assert_eq!(
            detect_app_profile("custom.exe", "MyCustomWnd", "Outil inconnu"),
            AppProfile::Generic
        );
    }

    #[test]
    fn apply_app_profile_strips_duplicate_text_punctuation_and_ide_line_numbers() {
        let mut nodes = vec![
            UiNode {
                id: 1,
                role: UiRole::Tab,
                name: "main.rs".into(),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 100,
                    h: 28,
                },
            },
            UiNode {
                id: 2,
                role: UiRole::Text,
                name: "main.rs".into(), // doublon d'un contrôle interactif
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 80,
                    h: 20,
                },
            },
            UiNode {
                id: 3,
                role: UiRole::Text,
                name: "|".into(), // ponctuation décorative
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: 100,
                    y: 0,
                    w: 8,
                    h: 20,
                },
            },
        ];
        for line in 1..=50 {
            nodes.push(UiNode {
                id: nodes.len() as u32 + 1,
                role: UiRole::Text,
                name: line.to_string(),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: 0,
                    y: line * 16,
                    w: 24,
                    h: 16,
                },
            });
        }
        // Plus de 120 boutons secondaires avant l'éditeur principal (ne doit PAS l'évincer)
        for i in 0..120 {
            nodes.push(UiNode {
                id: nodes.len() as u32 + 1,
                role: UiRole::Btn,
                name: format!("Action {i}"),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: i * 10,
                    y: 40,
                    w: 24,
                    h: 24,
                },
            });
        }
        nodes.push(UiNode {
            id: nodes.len() as u32 + 1,
            role: UiRole::Edit,
            name: "Éditeur principal".into(),
            value: Some("fn main() {}".into()),
            enabled: true,
            focused: true,
            bounds: Rect {
                x: 200,
                y: 60,
                w: 900,
                h: 600,
            },
        });

        let filtered = apply_app_profile(AppProfile::ElectronIde, nodes);
        assert!(filtered
            .iter()
            .any(|n| n.role == UiRole::Tab && n.name == "main.rs"));
        assert!(!filtered
            .iter()
            .any(|n| n.role == UiRole::Text && n.name == "main.rs"));
        assert!(!filtered
            .iter()
            .any(|n| n.role == UiRole::Text && n.name == "|"));
        assert!(!filtered
            .iter()
            .any(|n| n.role == UiRole::Text && n.name == "42"));
        assert!(filtered
            .iter()
            .any(|n| n.role == UiRole::Edit && n.name == "Éditeur principal"));
        // L'ordre visuel initial est préservé et les IDs sont renumérotés 1..=N
        assert_eq!(filtered.first().unwrap().name, "main.rs");
        assert_eq!(filtered.last().unwrap().name, "Éditeur principal");
        assert_eq!(filtered.last().unwrap().id, filtered.len() as u32);
    }

    #[test]
    fn adaptive_profiles_reduce_tokens_across_explorer_browser_and_vscode() {
        let make_node = |id: u32, role: UiRole, name: String, focused: bool| UiNode {
            id,
            role,
            name,
            value: None,
            enabled: true,
            focused,
            bounds: Rect {
                x: (id as i32 % 10) * 80,
                y: (id as i32 / 10) * 24,
                w: 80,
                h: 22,
            },
        };

        let measure = |label: &str,
                       profile: AppProfile,
                       nodes: Vec<UiNode>,
                       required: &[&str]|
         -> (usize, usize, f64) {
            let raw_snap = UiSnapshot {
                window_id: "bench".into(),
                window_title: label.into(),
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                nodes: nodes.clone(),
            };
            let raw_tokens =
                noname_protocol::estimate_tokens(&noname_protocol::format_compact(&raw_snap));
            let adapted = apply_app_profile(profile, nodes);
            for req in required {
                assert!(
                    adapted.iter().any(|n| n.name == *req),
                    "{label} missing required control '{req}'"
                );
            }
            let adapted_snap = UiSnapshot {
                window_id: "bench".into(),
                window_title: label.into(),
                bounds: raw_snap.bounds,
                nodes: adapted,
            };
            let adapted_tokens =
                noname_protocol::estimate_tokens(&noname_protocol::format_compact(&adapted_snap));
            let pct = (1.0 - adapted_tokens as f64 / raw_tokens as f64) * 100.0;
            println!("[A9] {label}: {raw_tokens} tok -> {adapted_tokens} tok (-{pct:.1}%)");
            assert!(
                pct >= 35.0,
                "{label} reduction too low: {pct:.1}% ({raw_tokens} -> {adapted_tokens})"
            );
            (raw_tokens, adapted_tokens, pct)
        };

        // 1. Explorateur Windows : ruban + doublons + textes colonnes/statut + 90 fichiers + barre d'adresse & recherche
        let mut explorer = vec![
            make_node(1, UiRole::Tab, "Téléchargements".into(), false),
            make_node(2, UiRole::Input, "Barre d'adresse".into(), false),
            make_node(3, UiRole::Input, "Rechercher".into(), false),
        ];
        for i in 0..40 {
            let name = format!("Bouton ruban {i}");
            explorer.push(make_node(
                explorer.len() as u32 + 1,
                UiRole::Btn,
                name.clone(),
                false,
            ));
            explorer.push(make_node(
                explorer.len() as u32 + 1,
                UiRole::Text,
                name,
                false,
            ));
        }
        for i in 0..30 {
            explorer.push(make_node(
                explorer.len() as u32 + 1,
                UiRole::Text,
                format!("Modifié le 23/12/2026 {i}"),
                false,
            ));
        }
        for i in 0..90 {
            explorer.push(make_node(
                explorer.len() as u32 + 1,
                UiRole::Item,
                format!("fichier_{i}.pdf"),
                false,
            ));
        }
        measure(
            "Explorateur Windows",
            AppProfile::Explorer,
            explorer,
            &["Téléchargements", "Barre d'adresse", "Rechercher"],
        );

        // 2. Google Chrome : onglets + barre d'adresse + 45 liens/boutons + 70 textes/séparateurs/doublons
        let mut chrome = vec![
            make_node(1, UiRole::Tab, "GitHub".into(), false),
            make_node(
                2,
                UiRole::Input,
                "Barre d'adresse et de recherche".into(),
                true,
            ),
        ];
        for i in 0..45 {
            let name = format!("Lien {i}");
            chrome.push(make_node(
                chrome.len() as u32 + 1,
                UiRole::Link,
                name.clone(),
                false,
            ));
            if i < 30 {
                chrome.push(make_node(
                    chrome.len() as u32 + 1,
                    UiRole::Text,
                    name,
                    false,
                ));
            }
        }
        for i in 0..60 {
            let txt = if i % 3 == 0 {
                "•".into()
            } else {
                format!("Paragraphe décoratif {i}")
            };
            chrome.push(make_node(chrome.len() as u32 + 1, UiRole::Text, txt, false));
        }
        measure(
            "Google Chrome",
            AppProfile::Browser,
            chrome,
            &["GitHub", "Barre d'adresse et de recherche"],
        );

        // 3. VS Code : barre d'activité + 80 numéros de ligne + 70 fichiers arbre + onglets + éditeur actif
        let mut vscode = vec![
            make_node(1, UiRole::Tab, "windows.rs".into(), false),
            make_node(2, UiRole::Text, "windows.rs".into(), false),
        ];
        for i in 1..=80 {
            vscode.push(make_node(
                vscode.len() as u32 + 1,
                UiRole::Text,
                i.to_string(),
                false,
            ));
        }
        for i in 0..50 {
            vscode.push(make_node(
                vscode.len() as u32 + 1,
                UiRole::Btn,
                format!("Icône barre {i}"),
                false,
            ));
        }
        for i in 0..70 {
            vscode.push(make_node(
                vscode.len() as u32 + 1,
                UiRole::Item,
                format!("module_{i}.rs"),
                false,
            ));
        }
        vscode.push(make_node(
            vscode.len() as u32 + 1,
            UiRole::Edit,
            "Éditeur".into(),
            true,
        ));
        measure(
            "VS Code",
            AppProfile::ElectronIde,
            vscode,
            &["windows.rs", "Éditeur"],
        );
    }

    #[test]
    #[ignore = "nécessite un bureau Windows interactif"]
    fn live_adaptive_profile_detection_and_measurement() {
        let mut adapter = WindowsAdapter::default();
        let windows = adapter.list_windows().expect("list_windows");
        println!("Detected {} visible windows:", windows.len());
        for w in &windows {
            if let Some(raw) = parse_hwnd_id(&w.id) {
                let hwnd = HWND(raw as *mut std::ffi::c_void);
                let proc_name = query_window_process_name(hwnd);
                let class_name = query_window_class_name(hwnd);
                let profile = detect_app_profile(&proc_name, &class_name, &w.title);
                println!(
                    "  [{}] proc='{proc_name}' cls='{class_name}' profile={profile:?} title='{}'",
                    w.id, w.title
                );
            }
        }
        for w in windows.iter().take(3) {
            if let Ok(snap) = adapter.snapshot_window(&w.id, 8) {
                let compact = noname_protocol::format_compact(&snap);
                let tok = noname_protocol::estimate_tokens(&compact);
                println!(
                    "  -> snapshot [{}] '{}' : {} nœuds (≈{tok} tok)",
                    snap.window_id,
                    snap.window_title,
                    snap.nodes.len()
                );
            }
        }
    }

    #[test]
    fn plan_desktop_return_computes_shortest_direction_and_skips_when_already_home() {
        let desktops = vec![
            DesktopInfo {
                id: "desktop-1".into(),
                index: 0,
                name: "Bureau 1".into(),
                is_current: false,
            },
            DesktopInfo {
                id: "desktop-2".into(),
                index: 1,
                name: "Bureau IA".into(),
                is_current: true,
            },
            DesktopInfo {
                id: "desktop-3".into(),
                index: 2,
                name: "Bureau 3".into(),
                is_current: false,
            },
        ];
        assert_eq!(
            plan_desktop_return(&desktops, Some("desktop-1")),
            Some(("Left", 1))
        );
        assert_eq!(
            plan_desktop_return(&desktops, Some("desktop-3")),
            Some(("Right", 1))
        );
        assert_eq!(plan_desktop_return(&desktops, Some("desktop-2")), None);
        assert_eq!(plan_desktop_return(&desktops, None), None);
    }

    #[test]
    fn should_close_ai_desktop_protects_last_and_user_desktops() {
        let single = vec![DesktopInfo {
            id: "desktop-1".into(),
            index: 0,
            name: "Bureau 1".into(),
            is_current: true,
        }];
        assert_eq!(
            should_close_ai_desktop(&single, Some("desktop-1"), Some("desktop-1")),
            None
        );

        let two = vec![
            DesktopInfo {
                id: "desktop-1".into(),
                index: 0,
                name: "Bureau 1".into(),
                is_current: false,
            },
            DesktopInfo {
                id: "desktop-2".into(),
                index: 1,
                name: "Bureau IA".into(),
                is_current: true,
            },
        ];
        assert_eq!(
            should_close_ai_desktop(&two, Some("desktop-1"), Some("desktop-1")),
            None
        );
        assert_eq!(
            should_close_ai_desktop(&two, Some("desktop-1"), Some("desktop-2")),
            Some(1)
        );
    }

    #[test]
    fn record_tracked_app_deduplicates_by_pid() {
        let mut session = DesktopSessionState::default();
        record_tracked_app(&mut session, 1234, "notepad", Some("desktop-2".into()));
        record_tracked_app(&mut session, 1234, "notepad.exe", Some("desktop-2".into()));
        assert_eq!(session.tracked_apps.len(), 1);
        assert_eq!(session.tracked_apps[0].name, "notepad.exe");
    }

    #[test]
    #[ignore = "modifie les bureaux virtuels Windows en direct"]
    fn live_windows_virtual_desktop_cycle() {
        let mut adapter = WindowsAdapter::default();
        let initial = adapter.manage_desktop(DesktopAction::List, None).unwrap();
        println!("Initial:\n{initial}");
        let created = adapter.manage_desktop(DesktopAction::Create, None).unwrap();
        println!("Created:\n{created}");
        let closed = adapter.manage_desktop(DesktopAction::Close, None).unwrap();
        println!("Closed:\n{closed}");
    }

    /// Test manuel (fenêtre réelle) : `cargo test -p noname-os-adapter -- --ignored --nocapture`
    /// Critère A1 : arbre compact de la fenêtre active en < 50 ms.
    #[test]
    fn count_interactive_nodes_ignores_decorative_text_and_lists() {
        let mk = |id, role| UiNode {
            id,
            role,
            name: format!("n{id}"),
            value: None,
            enabled: true,
            focused: false,
            bounds: Rect {
                x: 0,
                y: 0,
                w: 40,
                h: 20,
            },
        };
        let nodes = vec![
            mk(1, UiRole::Text),
            mk(2, UiRole::List),
            mk(3, UiRole::Other),
            mk(4, UiRole::Btn),
            mk(5, UiRole::Input),
        ];
        assert_eq!(count_interactive_nodes(&nodes), 2);
    }

    #[test]
    fn build_ocr_nodes_splits_columns_offsets_by_window_origin_and_caps_nodes() {
        let mut lines = vec![vec![
            ("LA".to_string(), 10.0, 20.0, 18.0, 14.0),
            ("Kunz".to_string(), 32.0, 20.0, 34.0, 14.0),
            // Grand écart horizontal (> 40 px) -> colonne distincte cliquable séparément
            ("Salut".to_string(), 240.0, 20.0, 36.0, 14.0),
            ("!".to_string(), 280.0, 20.0, 6.0, 14.0),
        ]];
        // Ligne ponctuation seule -> ignorée
        lines.push(vec![("•".to_string(), 10.0, 50.0, 8.0, 8.0)]);
        for i in 0..80 {
            lines.push(vec![(
                format!("Item {i}"),
                10.0,
                100.0 + i as f32 * 20.0,
                60.0,
                14.0,
            )]);
        }

        let nodes = build_ocr_nodes_from_word_boxes(-100, 50, &lines, MAX_OCR_NODES);
        assert_eq!(nodes.len(), MAX_OCR_NODES);
        assert_eq!(nodes[0].name, "LA Kunz");
        assert_eq!(
            nodes[0].bounds,
            Rect {
                x: -90,
                y: 70,
                w: 56,
                h: 14,
            }
        );
        assert_eq!(nodes[1].name, "Salut !");
        assert_eq!(
            nodes[1].bounds,
            Rect {
                x: 140,
                y: 70,
                w: 46,
                h: 14,
            }
        );
        assert!(!nodes.iter().any(|n| n.name == "•"));
    }

    #[test]
    fn merge_uia_and_ocr_nodes_deduplicates_and_renumbers_ids() {
        let mk = |id, role, name: &str, x| UiNode {
            id,
            role,
            name: name.into(),
            value: None,
            enabled: true,
            focused: false,
            bounds: Rect {
                x,
                y: 10,
                w: 80,
                h: 20,
            },
        };
        let uia = vec![mk(1, UiRole::Btn, "Envoyer", 100)];
        let ocr = vec![
            mk(1, UiRole::Text, "envoyer", 100), // doublon exact
            mk(2, UiRole::Text, "LA Kunz", 200),
        ];
        let merged = merge_uia_and_ocr_nodes(uia, ocr);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].id, 1);
        assert_eq!(merged[0].name, "Envoyer");
        assert_eq!(merged[1].id, 2);
        assert_eq!(merged[1].name, "LA Kunz");
    }

    #[test]
    fn is_bgra_buffer_non_blank_rejects_uniform_and_accepts_ui_content() {
        assert!(!is_bgra_buffer_non_blank(&[]));
        // Tout noir (RGBA/BGRA avec alpha=255)
        let black = vec![0u8; 64 * 4];
        assert!(!is_bgra_buffer_non_blank(&black));
        // Aplat blanc uniforme
        let white = vec![255u8; 64 * 4];
        assert!(!is_bgra_buffer_non_blank(&white));
        // Contenu UI réel (quelques pixels contrastés)
        let mut ui = vec![30u8; 64 * 4];
        ui[8] = 220;
        ui[9] = 220;
        ui[10] = 220;
        ui[20] = 220;
        ui[21] = 220;
        ui[22] = 220;
        assert!(is_bgra_buffer_non_blank(&ui));
    }

    #[test]
    #[ignore = "nécessite un bureau Windows interactif"]
    fn live_windows_local_ocr_fallback() {
        let mut adapter = WindowsAdapter::default();
        let engine_ok = adapter.ocr_engine().is_some();
        println!("Windows.Media.Ocr engine available: {engine_ok}");
        let windows = adapter.list_windows().unwrap_or_default();
        let target = windows
            .iter()
            .find(|w| w.title.to_ascii_lowercase().contains("discord"))
            .or_else(|| windows.iter().find(|w| w.is_foreground));
        if let Some(w) = target {
            let hwnd = parse_hwnd_id(&w.id)
                .map(|raw| HWND(raw as *mut std::ffi::c_void))
                .unwrap_or(HWND(std::ptr::null_mut()));
            let start = std::time::Instant::now();
            let nodes = adapter.recognize_window_ocr(hwnd, w.bounds);
            let elapsed = start.elapsed();
            println!(
                "OCR on '{}' ({:?}): {} nodes in {elapsed:?}",
                w.title,
                w.bounds,
                nodes.len()
            );
            for n in nodes.iter().take(10) {
                println!(
                    "  [{}] \"{}\" ({},{},{}x{})",
                    n.id, n.name, n.bounds.x, n.bounds.y, n.bounds.w, n.bounds.h
                );
            }
        } else {
            println!("No visible target window found.");
        }
    }

    #[test]
    fn compute_bezier_glide_points_generates_smooth_curved_path_ending_at_target() {
        assert_eq!(
            compute_bezier_glide_points((100, 100), (102, 101)),
            vec![(102, 101)]
        );

        let pts = compute_bezier_glide_points((100, 200), (500, 200));
        assert!(
            (10..=18).contains(&pts.len()),
            "expected 10..=18 steps, got {}",
            pts.len()
        );
        assert_eq!(*pts.last().unwrap(), (500, 200));
        // L'arc doit dévier de la ligne droite horizontale y = 200
        let max_dev = pts.iter().map(|p| (p.1 - 200).abs()).max().unwrap_or(0);
        assert!(max_dev >= 8, "expected curved arc deviation, got {max_dev}");
    }

    #[test]
    fn should_restore_cursor_skips_tiny_deltas_and_triggers_on_real_moves() {
        assert!(!should_restore_cursor((100, 100), (103, 104))); // distance = 5.0 px
        assert!(!should_restore_cursor((100, 100), (100, 100)));
        assert!(should_restore_cursor((100, 100), (200, 100)));
        assert!(should_restore_cursor((500, 300), (505, 305))); // distance ~= 7.07 px
    }

    #[test]
    fn is_internal_overlay_window_title_skips_overlay_and_hud_only() {
        assert!(is_internal_overlay_window_title("Cluser Overlay"));
        assert!(is_internal_overlay_window_title("Cluser HUD"));
        assert!(is_internal_overlay_window_title("NoNameProject Overlay"));
        assert!(is_internal_overlay_window_title("NoNameProject HUD"));
        assert!(!is_internal_overlay_window_title("Cluser — Bureau IA"));
        assert!(!is_internal_overlay_window_title("Google Chrome"));
    }

    #[test]
    fn is_context_menu_window_class_detects_win32_xaml_and_browser_menus() {
        assert!(is_context_menu_window_class("#32768"));
        assert!(is_context_menu_window_class("Xaml_WindowedPopupClass"));
        assert!(is_context_menu_window_class("popuphost"));
        assert!(is_context_menu_window_class("Chrome_WidgetWin_2"));
        assert!(is_context_menu_window_class("MozillaDropShadowWindowClass"));
        assert!(is_context_menu_window_class("MenuSite"));
        assert!(!is_context_menu_window_class("Chrome_WidgetWin_1"));
        assert!(!is_context_menu_window_class("CabinetWClass"));
        assert!(!is_context_menu_window_class("Notepad"));
    }

    #[test]
    fn clean_context_menu_nodes_keeps_menu_items_and_drops_duplicate_text() {
        let mk = |id, role, name: &str, y| UiNode {
            id,
            role,
            name: name.into(),
            value: None,
            enabled: true,
            focused: false,
            bounds: Rect {
                x: 100,
                y,
                w: 160,
                h: 24,
            },
        };
        let raw = vec![
            mk(1, UiRole::Menu, "Actualiser", 10),
            mk(2, UiRole::Text, "actualiser", 10), // doublon texte
            mk(3, UiRole::Text, "---", 34),        // séparateur ponctuation
            mk(4, UiRole::Menu, "Nouveau dossier", 40),
            mk(5, UiRole::Text, "Raccourci Ctrl+Shift+N", 64),
        ];
        let cleaned = clean_context_menu_nodes(raw);
        assert_eq!(cleaned.len(), 3);
        assert_eq!(cleaned[0].id, 1);
        assert_eq!(cleaned[0].name, "Actualiser");
        assert_eq!(cleaned[1].id, 2);
        assert_eq!(cleaned[1].name, "Nouveau dossier");
        assert_eq!(cleaned[2].id, 3);
        assert_eq!(cleaned[2].name, "Raccourci Ctrl+Shift+N");
    }

    #[test]
    #[ignore = "déplace le curseur et ouvre un menu contextuel Windows en direct"]
    fn live_windows_glide_and_context_menu() {
        let mut adapter = WindowsAdapter::default();
        ensure_dpi_aware();
        let mut original = POINT::default();
        let has_original = unsafe { GetCursorPos(&mut original) }.is_ok();
        let start = if has_original {
            (original.x, original.y)
        } else {
            (400, 400)
        };
        let target_x = (start.0 + 150).clamp(150, 900);
        let target_y = start.1.clamp(150, 600);

        let glide_start = std::time::Instant::now();
        adapter
            .click_point(target_x, target_y, MouseButton::Right, false)
            .expect("right click with glide");
        let click_elapsed = glide_start.elapsed();

        let menu_hwnd = find_visible_context_menu_hwnd();
        let menu_class = menu_hwnd.map(query_window_class_name);
        println!(
            "Right click glide completed in {click_elapsed:?} at ({target_x}, {target_y}) | detected popup={menu_hwnd:?} class={menu_class:?}"
        );

        let snap = adapter
            .snapshot_active_window(8)
            .expect("snapshot after right click");
        println!(
            "Snapshot [{}] '{}': {} nodes",
            snap.window_id,
            snap.window_title,
            snap.nodes.len()
        );
        for n in snap.nodes.iter().take(15) {
            println!("  [{}] {:?} \"{}\"", n.id, n.role, n.name);
        }

        let _ = adapter.press_hotkey(&["Escape".into()]);
        if has_original {
            let _ = unsafe { SetCursorPos(original.x, original.y) };
        }
    }

    #[test]
    #[ignore = "validation E2E Windows 11 Run 3 (Calculatrice + Discord OCR + Clic droit)"]
    fn live_windows_e2e_run3_scenarios() {
        let mut adapter = WindowsAdapter::default();
        ensure_dpi_aware();
        let mut original = POINT::default();
        let has_original = unsafe { GetCursorPos(&mut original) }.is_ok();
        let start = if has_original {
            (original.x, original.y)
        } else {
            (400, 400)
        };

        // --- Scénario 1 : Calculatrice Windows (100 + 100 = 200) ---
        println!("=== [Scénario 1] Calculatrice Windows (100 + 100 = 200) ===");
        let calc_start = std::time::Instant::now();
        adapter.launch_app("calc", &[]).expect("launch calc");

        let mut calc_win: Option<WindowInfo> = None;
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(200));
            let wins = adapter.list_windows().unwrap_or_default();
            if let Some(w) = wins.into_iter().find(|w| {
                let t = w.title.to_lowercase();
                t.contains("calculatrice") || t.contains("calculator")
            }) {
                calc_win = Some(w);
                break;
            }
        }
        let calc_win = calc_win.expect("Calculatrice introuvable après 4s");
        println!(
            "Fenêtre Calculatrice détectée : [{}] '{}'",
            calc_win.id, calc_win.title
        );

        let mut snap = adapter
            .snapshot_window(&calc_win.id, 12)
            .expect("snapshot calculator");
        for _ in 0..16 {
            if count_interactive_nodes(&snap.nodes) >= 10 {
                break;
            }
            thread::sleep(Duration::from_millis(250));
            if let Ok(next) = adapter.snapshot_window(&calc_win.id, 12) {
                snap = next;
            }
        }

        let find_btn = |s: &UiSnapshot, aliases: &[&str]| -> Option<UiNode> {
            let is_interactive = |n: &&UiNode| {
                matches!(
                    n.role,
                    UiRole::Btn | UiRole::Menu | UiRole::Link | UiRole::Tab | UiRole::Item
                )
            };
            for alias in aliases {
                let target = alias.to_lowercase();
                if let Some(n) = s
                    .nodes
                    .iter()
                    .filter(is_interactive)
                    .find(|n| n.name.trim().to_lowercase() == target)
                {
                    return Some(n.clone());
                }
            }
            for alias in aliases {
                let target = alias.to_lowercase();
                if let Some(n) = s.nodes.iter().filter(is_interactive).find(|n| {
                    let name = n.name.trim().to_lowercase();
                    name.starts_with(&target) || name.contains(&target)
                }) {
                    return Some(n.clone());
                }
            }
            None
        };

        let clear_btn = find_btn(
            &snap,
            &["effacer", "clear", "effacer l'entrée", "clear entry"],
        );
        let b1 = find_btn(&snap, &["un", "one", "1"]);
        let b0 = find_btn(&snap, &["zéro", "zero", "0"]);
        let bplus = find_btn(&snap, &["plus", "+"]);
        let beq = find_btn(&snap, &["égal à", "egal a", "equals", "="]);

        if b1.is_none() || b0.is_none() || bplus.is_none() || beq.is_none() {
            println!(
                "Boutons disponibles dans Calculatrice ({} nœuds) :",
                snap.nodes.len()
            );
            for n in &snap.nodes {
                println!("  [{}] {:?} '{}' {:?}", n.id, n.role, n.name, n.bounds);
            }
            panic!("Bouton(s) manquant(s) sur la Calculatrice Windows");
        }

        let b1 = b1.unwrap();
        let b0 = b0.unwrap();
        let bplus = bplus.unwrap();
        let beq = beq.unwrap();
        println!(
            "Boutons localisés : clear={:?}, 1='{}' {:?}, 0='{}' {:?}, +='{}' {:?}, =='{}' {:?}",
            clear_btn.as_ref().map(|n| (&n.name, &n.bounds)),
            b1.name,
            b1.bounds,
            b0.name,
            b0.bounds,
            bplus.name,
            bplus.bounds,
            beq.name,
            beq.bounds
        );

        let click_node = |a: &mut WindowsAdapter, node: &UiNode| {
            let (cx, cy) = node.bounds.center();
            a.click_point(cx, cy, MouseButton::Left, false)
                .unwrap_or_else(|e| panic!("click '{}' failed: {e}", node.name));
            thread::sleep(Duration::from_millis(80));
        };

        if let Some(c) = &clear_btn {
            click_node(&mut adapter, c);
        }
        for node in [&b1, &b0, &b0, &bplus, &b1, &b0, &b0, &beq] {
            click_node(&mut adapter, node);
        }
        thread::sleep(Duration::from_millis(150));

        let after_snap = adapter
            .snapshot_window(&calc_win.id, 12)
            .expect("snapshot calculator after clicks");
        let calc_elapsed = calc_start.elapsed();
        let display_node = after_snap.nodes.iter().find(|n| {
            n.name.contains("200") || n.value.as_deref().is_some_and(|v| v.contains("200"))
        });
        let display_text = display_node
            .map(|n| format!("name='{}' value={:?}", n.name, n.value))
            .unwrap_or_else(|| {
                let sample: Vec<String> = after_snap
                    .nodes
                    .iter()
                    .take(10)
                    .map(|n| format!("{:?}:'{}'", n.role, n.name))
                    .collect();
                format!("NOT FOUND (sample={sample:?})")
            });
        println!("Calculatrice résultat en {calc_elapsed:?} : {display_text}");
        assert!(
            display_node.is_some(),
            "Le résultat '200' n'a pas été trouvé dans la Calculatrice : {display_text}"
        );

        let fg = unsafe { GetForegroundWindow() };
        let fg_id = format!("hwnd-{:x}", fg.0 as usize);
        if fg_id.eq_ignore_ascii_case(&calc_win.id) {
            let _ = adapter.press_hotkey(&["Alt".into(), "F4".into()]);
            thread::sleep(Duration::from_millis(150));
        }

        // --- Scénario 2 : Discord / app Electron via OCR local (A17) ---
        println!("=== [Scénario 2] Discord / Electron OCR local (A17) ===");
        let windows = adapter.list_windows().unwrap_or_default();
        let ocr_target = windows
            .iter()
            .find(|w| w.title.to_lowercase().contains("discord"))
            .or_else(|| windows.iter().find(|w| w.is_foreground))
            .cloned()
            .expect("Aucune fenêtre visible pour le test OCR");
        let snap_start = std::time::Instant::now();
        let ocr_win_snap = adapter
            .snapshot_window(&ocr_target.id, 8)
            .expect("snapshot ocr target window");
        let snap_elapsed = snap_start.elapsed();
        let ocr_hwnd = parse_hwnd_id(&ocr_target.id)
            .map(|raw| HWND(raw as *mut std::ffi::c_void))
            .unwrap_or(HWND(std::ptr::null_mut()));
        let ocr_start = std::time::Instant::now();
        let ocr_nodes = adapter.recognize_window_ocr(ocr_hwnd, ocr_target.bounds);
        let ocr_elapsed = ocr_start.elapsed();
        println!(
            "Fenêtre OCR '{}' ({:?}) : snapshot={} nœuds ({snap_elapsed:?}), OCR direct={} nœuds ({ocr_elapsed:?})",
            ocr_target.title,
            ocr_target.bounds,
            ocr_win_snap.nodes.len(),
            ocr_nodes.len()
        );
        for n in ocr_nodes.iter().take(8) {
            println!(
                "  [{}] \"{}\" ({},{},{}x{})",
                n.id, n.name, n.bounds.x, n.bounds.y, n.bounds.w, n.bounds.h
            );
        }
        assert!(
            ocr_nodes.len() >= 3,
            "OCR local a renvoyé moins de 3 nœuds ({})",
            ocr_nodes.len()
        );
        let wb = ocr_target.bounds;
        for n in &ocr_nodes {
            let (cx, cy) = n.bounds.center();
            assert!(
                cx >= wb.x && cx <= wb.x + wb.w as i32 && cy >= wb.y && cy <= wb.y + wb.h as i32,
                "Centre OCR ({cx},{cy}) hors fenêtre {wb:?} pour '{}'",
                n.name
            );
        }

        // --- Scénario 3 : Clic droit + menu contextuel (A18) ---
        println!("=== [Scénario 3] Clic droit + menu contextuel (A18) ===");
        let target_x = (start.0 + 150).clamp(150, 900);
        let target_y = start.1.clamp(150, 600);
        let ctx_start = std::time::Instant::now();
        adapter
            .click_point(target_x, target_y, MouseButton::Right, false)
            .expect("right click with Bezier glide");
        let click_elapsed = ctx_start.elapsed();
        let menu_snap = adapter
            .snapshot_active_window(8)
            .expect("snapshot context menu");
        println!(
            "Clic droit Bézier en {click_elapsed:?} à ({target_x}, {target_y}) -> [{}] '{}' ({} nœuds)",
            menu_snap.window_id,
            menu_snap.window_title,
            menu_snap.nodes.len()
        );
        for n in menu_snap.nodes.iter().take(12) {
            println!("  [{}] {:?} \"{}\"", n.id, n.role, n.name);
        }
        let _ = adapter.press_hotkey(&["Escape".into()]);
        if has_original {
            let _ = unsafe { SetCursorPos(original.x, original.y) };
        }
        assert!(
            !menu_snap.nodes.is_empty(),
            "Aucun nœud détecté après clic droit"
        );
    }

    #[test]
    #[ignore = "nécessite un bureau Windows interactif"]
    fn snapshot_foreground_window() {
        let mut adapter = WindowsAdapter::default();
        let _ = adapter.automation().expect("COM / UIA init");
        let _ = adapter.cache_request().expect("UIA cache init");
        let cold_start = std::time::Instant::now();
        let snap = adapter.snapshot_active_window(8).expect("snapshot");
        let cold = cold_start.elapsed();
        let warm_start = std::time::Instant::now();
        let _ = adapter.snapshot_active_window(8).expect("warm snapshot");
        let warm = warm_start.elapsed();
        let text = noname_protocol::format_compact(&snap);
        println!("{text}");
        println!(
            "{} nœuds — cold={cold:?}, warm={warm:?} (≈{} tokens)",
            snap.nodes.len(),
            noname_protocol::estimate_tokens(&text)
        );
        assert!(!snap.window_title.is_empty() || !snap.nodes.is_empty());
    }
}
