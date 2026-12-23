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

use crate::{
    encode_base64, format_desktop_list, DesktopAction, DesktopInfo, MouseButton, OsAdapter,
    RegionCapture, ScrollDirection, WindowInfo, MAX_REGION_CAPTURE_DIM,
};
use noname_protocol::{Rect, UiNode, UiRole, UiSnapshot};
use std::sync::Once;
use std::thread;
use std::time::Duration;
use windows::core::{BOOL, BSTR, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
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
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindow, IsWindowVisible, SetCursorPos,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA,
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
}

impl WindowsAdapter {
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
    if title.is_empty() {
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

/// Résout un nom d'application lisible en liste de binaires candidats (sans passer par `cmd /C`).
pub(crate) fn resolve_windows_app_candidates(name: &str) -> Result<Vec<String>, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Nom d'application vide dans launch_app".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    let local_app_data = std::env::var("LOCALAPPDATA").ok();
    let mut candidates: Vec<String> = match lower.as_str() {
        "notepad" | "bloc-notes" | "bloc notes" => vec!["notepad.exe".into()],
        "calc" | "calculator" | "calculatrice" => vec!["calc.exe".into()],
        "explorer" | "explorateur" | "files" => vec!["explorer.exe".into()],
        "paint" | "mspaint" => vec!["mspaint.exe".into()],
        "cmd" => vec!["cmd.exe".into()],
        "powershell" => vec!["powershell.exe".into()],
        "terminal" | "wt" => vec!["wt.exe".into(), "powershell.exe".into()],
        "chrome" | "google chrome" => {
            let mut list = vec![
                "chrome.exe".into(),
                r"C:\Program Files\Google\Chrome\Application\chrome.exe".into(),
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe".into(),
            ];
            if let Some(lad) = local_app_data {
                list.push(format!(r"{lad}\Google\Chrome\Application\chrome.exe"));
            }
            list
        }
        "edge" | "msedge" | "microsoft edge" => vec![
            "msedge.exe".into(),
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(),
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe".into(),
        ],
        "firefox" => vec![
            "firefox.exe".into(),
            r"C:\Program Files\Mozilla Firefox\firefox.exe".into(),
            r"C:\Program Files (x86)\Mozilla Firefox\firefox.exe".into(),
        ],
        "vscode" | "vs code" | "code" => {
            let mut list = vec!["code.cmd".into(), "code.exe".into()];
            if let Some(lad) = local_app_data {
                list.push(format!(r"{lad}\Programs\Microsoft VS Code\Code.exe"));
            }
            list
        }
        _ => vec![trimmed.to_string()],
    };
    candidates.dedup();
    Ok(candidates)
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
const MAX_BROWSER_TEXT_NODES: usize = 30;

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

/// Compacte les nœuds d'un navigateur : conserve tous les éléments interactifs/structurels et
/// plafonne les nœuds `Text` décoratifs pour éviter de saturer le budget tokens sur YouTube/GitHub.
pub(crate) fn compact_browser_nodes(nodes: Vec<UiNode>) -> Vec<UiNode> {
    let mut text_kept = 0usize;
    let mut out = Vec::with_capacity(nodes.len());
    for mut node in nodes {
        if node.role == UiRole::Text {
            if text_kept >= MAX_BROWSER_TEXT_NODES {
                continue;
            }
            text_kept += 1;
        }
        node.id = out.len() as u32 + 1;
        out.push(node);
    }
    out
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

impl WindowsAdapter {
    fn snapshot_hwnd(&mut self, hwnd: HWND, max_depth: usize) -> Result<UiSnapshot, String> {
        ensure_dpi_aware();
        let automation = self.automation()?;
        let cache_req = self.cache_request()?;
        unsafe {
            let root = automation
                .ElementFromHandleBuildCache(hwnd, &cache_req)
                .map_err(|e| format!("ElementFromHandleBuildCache a échoué : {e}"))?;

            let window_title = root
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

            let browser = is_browser_window(&window_title);
            let effective_depth = if browser {
                max_depth.max(16)
            } else {
                max_depth.max(1)
            };

            let mut walk = Walk {
                max_depth: effective_depth,
                nodes: Vec::new(),
            };
            walk.visit_children(&root, 1);

            let nodes = if browser {
                compact_browser_nodes(walk.nodes)
            } else {
                walk.nodes
            };

            Ok(UiSnapshot {
                window_id: format!("hwnd-{:x}", hwnd.0 as usize),
                window_title: truncate_chars(&window_title, MAX_NAME_CHARS),
                bounds,
                nodes,
            })
        }
    }
}

impl OsAdapter for WindowsAdapter {
    fn snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String> {
        ensure_dpi_aware();
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Err("Aucune fenêtre active (GetForegroundWindow a renvoyé NULL)".into());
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
        move_mouse_to(x, y)?;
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
        let candidates = resolve_windows_app_candidates(name)?;
        let mut last_err = String::new();
        for candidate in candidates {
            match std::process::Command::new(&candidate).args(args).spawn() {
                Ok(_) => return Ok(()),
                Err(e) => last_err = e.to_string(),
            }
        }
        Err(format!("Impossible de lancer '{name}' : {last_err}"))
    }

    fn manage_desktop(
        &mut self,
        action: DesktopAction,
        desktop_id: Option<&str>,
    ) -> Result<String, String> {
        let step_to = |adapter: &mut WindowsAdapter,
                       curr_idx: usize,
                       target_idx: usize|
         -> Result<(), String> {
            if target_idx == curr_idx {
                return Ok(());
            }
            let (arrow, steps) = if target_idx > curr_idx {
                ("Right", target_idx - curr_idx)
            } else {
                ("Left", curr_idx - target_idx)
            };
            for i in 0..steps {
                if i > 0 {
                    thread::sleep(Duration::from_millis(150));
                }
                adapter.press_hotkey(&["Win".into(), "Ctrl".into(), arrow.into()])?;
            }
            thread::sleep(Duration::from_millis(200));
            Ok(())
        };

        match action {
            DesktopAction::List => Ok(format_desktop_list(&list_windows_desktops())),
            DesktopAction::Create => {
                self.press_hotkey(&["Win".into(), "Ctrl".into(), "D".into()])?;
                thread::sleep(Duration::from_millis(250));
                Ok(format!(
                    "Created dedicated desktop\n{}",
                    format_desktop_list(&list_windows_desktops())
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
                step_to(self, curr_idx, target_idx)?;
                Ok(format_desktop_list(&list_windows_desktops()))
            }
            DesktopAction::Close => {
                let desktops = list_windows_desktops();
                if desktops.len() <= 1 {
                    return Err("Impossible de fermer le dernier bureau Windows".into());
                }
                if let Some(target) = desktop_id {
                    let target_idx = resolve_desktop_index(&desktops, target)
                        .ok_or_else(|| format!("Bureau Windows introuvable : '{target}'"))?;
                    let curr_idx = desktops.iter().position(|d| d.is_current).unwrap_or(0);
                    step_to(self, curr_idx, target_idx)?;
                }
                self.press_hotkey(&["Win".into(), "Ctrl".into(), "F4".into()])?;
                thread::sleep(Duration::from_millis(250));
                Ok(format_desktop_list(&list_windows_desktops()))
            }
        }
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
