use crate::browser_bridge::BrowserBridge;
use crate::permissions::{PermissionGate, PermissionPolicies};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

fn looks_like_windows_path(s: &str) -> bool {
    let trimmed = s.trim_start();
    let bytes = trimmed.as_bytes();
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let is_unc = trimmed.starts_with("\\\\");
    has_drive || is_unc
}

fn extract_app_name_arg(args: &Value) -> Result<&str, String> {
    args.get("name")
        .or_else(|| args.get("app_name"))
        .or_else(|| args.get("app"))
        .or_else(|| args.get("application"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Paramètre manquant: name".to_string())
}

fn normalize_typed_text(raw: &str) -> String {
    let base = raw.replace("\r\n", "\n");
    if looks_like_windows_path(&base) {
        return base;
    }
    base.replace("\\r\\n", "\n")
        .replace("\\n", "\n")
        .replace("\\t", "    ")
}

/// Garde-fou sécurité natif (défense en profondeur) : bloque les clics irréversibles
/// (paiement, achat 1-clic, suppression de compte) même en mode Autonome.
fn is_dangerous_click_label(label: &str) -> bool {
    let lower = label.to_lowercase();
    const PATTERNS: &[&str] = &[
        "passer la commande",
        "acheter maintenant",
        "acheter cet article",
        "acheter en 1-clic",
        "acheter en 1 clic",
        "buy now",
        "place your order",
        "place order",
        "proceed to checkout",
        "complete purchase",
        "pay now",
        "valider le paiement",
        "confirmer l'achat",
        "valider la commande",
        "supprimer le compte",
        "supprimer mon compte",
        "delete account",
        "delete my account",
        "permanently delete",
    ];
    PATTERNS.iter().any(|p| lower.contains(p))
}

/// Garde-fou sécurité natif : bloque la saisie automatique dans un champ mot de passe / CB / OTP.
fn is_sensitive_field_label(label: &str) -> bool {
    let lower = label.to_lowercase();
    const PATTERNS: &[&str] = &[
        "mot de passe",
        "password",
        "passwd",
        "carte bancaire",
        "credit card",
        "card number",
        "numéro de carte",
        "cvv",
        "cvc",
        "iban",
        "code de sécurité",
        "one-time code",
        "code 2fa",
        "otp",
    ];
    PATTERNS.iter().any(|p| lower.contains(p))
}

fn looks_like_clipboard_secret(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    let prefixes = [
        "sk-",
        "sk_live_",
        "sk_test_",
        "AIza",
        "ghp_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "AKIA",
        "-----BEGIN ",
    ];
    if prefixes.iter().any(|p| t.contains(p)) {
        return true;
    }
    let digits_only: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
    let non_card_chars = t
        .chars()
        .filter(|c| !c.is_ascii_digit() && *c != ' ' && *c != '-')
        .count();
    (15..=16).contains(&digits_only.len()) && non_card_chars == 0
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            byte => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedNode {
    pub id: u32,
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    pub bounds: UiRect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowPlacementPolicy {
    /// Standard resizable productivity, browser, chat, or editor window — safe to tile/split.
    Tileable,
    /// Heavy creative/IDE/3D/DAW window that degrades when squeezed into small tiles;
    /// prefer maximizing, centering, a second monitor, or its own Space.
    PreferLarge,
    /// Compact / fixed-size utility or popup window — keep its natural size without forcing resize.
    FixedUtility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowBoundsOutcome {
    Resized,
    PositionOnly,
    Clamped { actual_w: i32, actual_h: i32 },
}

fn classify_app_window_placement(app_name: &str) -> WindowPlacementPolicy {
    let n = app_name.trim().to_lowercase();
    if [
        "calculator",
        "calculatrice",
        "calc",
        "spotlight",
        "raycast",
        "alfred",
        "keychain access",
        "trousseau",
        "clock",
        "horloge",
        "voice memos",
        "dictaphone",
        "stickies",
        "aide-mémoire",
        "photo booth",
        "font book",
        "livre des polices",
        "activity monitor",
        "moniteur d'activité",
        "system information",
        "informations système",
        "digital color meter",
        "colorimètre",
        "archive utility",
        "utilitaire d'archive",
        "snipping tool",
        "outil capture",
        "character map",
        "table des caractères",
        "sound recorder",
        "enregistreur",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return WindowPlacementPolicy::FixedUtility;
    }

    if [
        "fl studio",
        "ableton",
        "logic pro",
        "garageband",
        "pro tools",
        "cubase",
        "reaper",
        "blender",
        "photoshop",
        "illustrator",
        "after effects",
        "premiere",
        "davinci",
        "final cut",
        "figma",
        "sketch",
        "unreal",
        "unity",
        "godot",
        "xcode",
        "android studio",
        "autocad",
        "maya",
        "cinema 4d",
        "zbrush",
        "steam",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return WindowPlacementPolicy::PreferLarge;
    }

    WindowPlacementPolicy::Tileable
}

fn is_quarter_window_layout(action: &str) -> bool {
    matches!(
        action.trim().to_lowercase().as_str(),
        "top_left"
            | "tl"
            | "haut_gauche"
            | "top_right"
            | "tr"
            | "haut_droite"
            | "bottom_left"
            | "bl"
            | "bas_gauche"
            | "bottom_right"
            | "br"
            | "bas_droite"
    )
}

fn is_resize_window_layout(action: &str) -> bool {
    matches!(
        action.trim().to_lowercase().as_str(),
        "left"
            | "left_half"
            | "gauche"
            | "right"
            | "right_half"
            | "droite"
            | "top"
            | "top_half"
            | "haut"
            | "bottom"
            | "bottom_half"
            | "bas"
            | "top_left"
            | "tl"
            | "haut_gauche"
            | "top_right"
            | "tr"
            | "haut_droite"
            | "bottom_left"
            | "bl"
            | "bas_gauche"
            | "bottom_right"
            | "br"
            | "bas_droite"
            | "maximize"
            | "full"
            | "max"
            | "maximiser"
            | "center"
            | "centre"
            | "move_to_screen"
    )
}

fn compute_natural_anchor_position(
    screen: &UiRect,
    win_size: (f64, f64),
    layout: &str,
    top_inset: f64,
    bottom_inset: f64,
) -> (f64, f64) {
    let margin = 20.0;
    let ax = screen.x;
    let ay = screen.y + top_inset;
    let aw = screen.w.max(320.0);
    let ah = (screen.h - top_inset - bottom_inset).max(240.0);
    let (win_w, win_h) = win_size;
    let right_x = (ax + aw - win_w - margin).max(ax);
    let bottom_y = (ay + ah - win_h - margin).max(ay);
    let center_x = (ax + (aw - win_w) / 2.0).max(ax);
    let center_y = (ay + (ah - win_h) / 2.0).max(ay);

    match layout.trim().to_lowercase().as_str() {
        "left" | "left_half" | "gauche" => (ax + margin, center_y),
        "right" | "right_half" | "droite" => (right_x, center_y),
        "top" | "top_half" | "haut" => (center_x, ay + margin),
        "bottom" | "bottom_half" | "bas" => (center_x, bottom_y),
        "top_left" | "tl" | "haut_gauche" => (ax + margin, ay + margin),
        "top_right" | "tr" | "haut_droite" => (right_x, ay + margin),
        "bottom_left" | "bl" | "bas_gauche" => (ax + margin, bottom_y),
        "bottom_right" | "br" | "bas_droite" => (right_x, bottom_y),
        _ => (center_x, center_y),
    }
}

fn format_bounds_outcome_note(outcome: WindowBoundsOutcome, requested_w: f64, requested_h: f64) -> String {
    match outcome {
        WindowBoundsOutcome::Resized => String::new(),
        WindowBoundsOutcome::PositionOnly => {
            " (taille naturelle conservée : fenêtre non redimensionnable)".to_string()
        }
        WindowBoundsOutcome::Clamped { actual_w, actual_h } => {
            format!(
                " (taille minimale imposée par l'app : {actual_w}×{actual_h} au lieu de {:.0}×{:.0})",
                requested_w, requested_h
            )
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SearchTarget {
    Spotify { uri: String, web_fallback: String },
    AppleMusic,
    Web { url: String, fallback_from: Option<String> },
}

fn resolve_open_search_target(site: &str, query: &str) -> SearchTarget {
    let raw_site = site.trim().to_lowercase();
    let q = percent_encode(query.trim());
    match raw_site.as_str() {
        "spotify" => {
            let q_uri = q.replace('+', "%20");
            SearchTarget::Spotify {
                uri: format!("spotify:search:{q_uri}"),
                web_fallback: format!("https://open.spotify.com/search/{q_uri}"),
            }
        }
        "apple_music" | "apple music" | "music" | "itunes" => SearchTarget::AppleMusic,
        "wikipedia" | "wiki" => SearchTarget::Web {
            url: format!("https://fr.wikipedia.org/w/index.php?search={q}"),
            fallback_from: None,
        },
        "amazon" | "amazon.fr" => SearchTarget::Web {
            url: format!("https://www.amazon.fr/s?k={q}"),
            fallback_from: None,
        },
        "youtube" | "yt" => SearchTarget::Web {
            url: format!("https://www.youtube.com/results?search_query={q}"),
            fallback_from: None,
        },
        "github" => SearchTarget::Web {
            url: format!("https://github.com/search?q={q}"),
            fallback_from: None,
        },
        "reddit" => SearchTarget::Web {
            url: format!("https://www.reddit.com/search/?q={q}"),
            fallback_from: None,
        },
        "duckduckgo" | "ddg" => SearchTarget::Web {
            url: format!("https://duckduckgo.com/?q={q}"),
            fallback_from: None,
        },
        "google_images" | "images" | "google images" | "image" => SearchTarget::Web {
            url: format!("https://www.google.com/search?tbm=isch&udm=2&q={q}"),
            fallback_from: None,
        },
        "" | "google" | "web" => SearchTarget::Web {
            url: format!("https://www.google.com/search?q={q}"),
            fallback_from: None,
        },
        _ => SearchTarget::Web {
            url: format!("https://www.google.com/search?q={q}"),
            fallback_from: Some(site.trim().to_string()),
        },
    }
}

fn compute_window_layout_rect(
    screen_x: f64,
    screen_y: f64,
    screen_w: f64,
    screen_h: f64,
    layout: &str,
    top_inset: f64,
    bottom_inset: f64,
) -> Option<UiRect> {
    let ax = screen_x;
    let ay = screen_y + top_inset;
    let aw = (screen_w).max(320.0);
    let ah = (screen_h - top_inset - bottom_inset).max(240.0);
    let hw = (aw / 2.0).floor();
    let hh = (ah / 2.0).floor();

    let (x, y, w, h) = match layout.trim().to_lowercase().as_str() {
        "left" | "left_half" | "gauche" => (ax, ay, hw, ah),
        "right" | "right_half" | "droite" => (ax + hw, ay, aw - hw, ah),
        "top" | "top_half" | "haut" => (ax, ay, aw, hh),
        "bottom" | "bottom_half" | "bas" => (ax, ay + hh, aw, ah - hh),
        "top_left" | "tl" | "haut_gauche" => (ax, ay, hw, hh),
        "top_right" | "tr" | "haut_droite" => (ax + hw, ay, aw - hw, hh),
        "bottom_left" | "bl" | "bas_gauche" => (ax, ay + hh, hw, ah - hh),
        "bottom_right" | "br" | "bas_droite" => (ax + hw, ay + hh, aw - hw, ah - hh),
        "center" | "centre" => {
            let cw = (aw * 0.72).round().max(480.0);
            let ch = (ah * 0.78).round().max(360.0);
            (ax + ((aw - cw) / 2.0).round(), ay + ((ah - ch) / 2.0).round(), cw, ch)
        }
        "maximize" | "full" | "max" | "maximiser" => (ax, ay, aw, ah),
        _ => return None,
    };
    Some(UiRect { x, y, w, h })
}

#[cfg(any(target_os = "windows", test))]
fn parse_win_hwnd_id(id: &str) -> Option<isize> {
    let trimmed = id.trim().to_ascii_lowercase();
    let hex = trimmed
        .strip_prefix("hwnd-")
        .or_else(|| trimmed.strip_prefix("0x"))?;
    if hex.is_empty() {
        return None;
    }
    let val = usize::from_str_radix(hex, 16).ok()?;
    if val == 0 {
        None
    } else {
        Some(val as isize)
    }
}

fn detect_focus_interference(front: &str, target: &str) -> bool {
    let f = front.trim();
    let t = target.trim();
    if f.is_empty() || t.is_empty() {
        return false;
    }
    let f_low = f.to_lowercase();
    if f_low == "cluser" || f_low.contains("cluser") {
        return false;
    }
    !target_matches_frontmost(f, t)
}

fn target_matches_frontmost(front: &str, target: &str) -> bool {
    let f = front.trim().to_lowercase();
    let t = target.trim().to_lowercase();
    if f.is_empty() || t.is_empty() {
        return false;
    }
    if f == t || f.contains(&t) || t.contains(&f) {
        return true;
    }
    let aliases: &[(&str, &str)] = &[
        ("microsoft word", "word"),
        ("apple music", "music"),
        ("google chrome", "chrome"),
        ("visual studio code", "code"),
        ("bloc-notes", "notepad"),
        ("calculatrice", "calc"),
        ("explorateur", "explorer"),
        ("microsoft edge", "edge"),
        ("msedge", "edge"),
    ];
    aliases.iter().any(|(a, b)| {
        (f.contains(a) && t.contains(b)) || (f.contains(b) && t.contains(a))
    })
}

#[derive(Debug, Clone)]
pub struct CapturedImage {
    pub mime_type: String,
    pub base64: String,
    pub width: u32,
    pub height: u32,
}

pub struct DesktopExecutor {
    app: AppHandle,
    stop_flag: Arc<AtomicBool>,
    browser: BrowserBridge,
    perm_gate: PermissionGate,
    control_mode: String,
    policies: PermissionPolicies,
    last_nodes: Vec<CachedNode>,
    last_tree_from_browser: bool,
    prefer_browser_dom: bool,
    ui_epoch: u64,
    nodes_invalidated: bool,
    pending_image: Option<CapturedImage>,
    last_viewport_bounds: Option<UiRect>,
    allowed_monitors: Vec<usize>,
    show_active_border: bool,
    cursor_speed: f64,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    target_app_name: Option<String>,
    #[cfg(target_os = "macos")]
    target_app_pid: Option<i32>,
    #[cfg(target_os = "windows")]
    win_adapter: noname_os_adapter::windows::WindowsAdapter,
    #[cfg(target_os = "windows")]
    last_win_snapshot: Option<noname_protocol::UiSnapshot>,
}

impl DesktopExecutor {
    pub fn new(
        app: AppHandle,
        stop_flag: Arc<AtomicBool>,
        browser: BrowserBridge,
        perm_gate: PermissionGate,
        control_mode: String,
        policies: PermissionPolicies,
    ) -> Self {
        Self {
            app,
            stop_flag,
            browser,
            perm_gate,
            control_mode,
            policies,
            last_nodes: Vec::new(),
            last_tree_from_browser: false,
            prefer_browser_dom: true,
            ui_epoch: 0,
            nodes_invalidated: false,
            pending_image: None,
            last_viewport_bounds: None,
            allowed_monitors: Vec::new(),
            show_active_border: true,
            cursor_speed: 1.0,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            target_app_name: None,
            #[cfg(target_os = "macos")]
            target_app_pid: None,
            #[cfg(target_os = "windows")]
            win_adapter: noname_os_adapter::windows::WindowsAdapter::default(),
            #[cfg(target_os = "windows")]
            last_win_snapshot: None,
        }
    }

    pub fn with_display_prefs(
        mut self,
        allowed_monitors: Vec<usize>,
        show_active_border: bool,
        cursor_speed: f64,
    ) -> Self {
        self.allowed_monitors = allowed_monitors;
        self.show_active_border = show_active_border;
        self.cursor_speed = cursor_speed.clamp(0.22, 2.5);
        self
    }

    fn glide_wait_ms(&self, base_ms: u64) -> u64 {
        ((base_ms as f64) / self.cursor_speed).round().clamp(140.0, 1550.0) as u64
    }

    fn set_target_app(&mut self, name: Option<String>) {
        #[cfg(target_os = "macos")]
        {
            self.target_app_pid = name.as_deref().and_then(Self::resolve_macos_app_pid);
            self.target_app_name = name;
        }
        #[cfg(target_os = "windows")]
        {
            self.target_app_name = name;
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = name;
        }
    }

    #[cfg(target_os = "windows")]
    fn acquire_target_focus_guard(&mut self) {
        use noname_os_adapter::OsAdapter;
        let Some(target) = self.target_app_name.clone() else {
            return;
        };
        let Ok(wins) = self.win_adapter.list_windows() else {
            return;
        };
        let Some(fg) = wins.into_iter().find(|w| w.is_foreground) else {
            return;
        };
        let front = fg.title.trim().to_string();
        if detect_focus_interference(&front, &target) && !self.is_stopped() {
            let reason = format!("En pause — tu as repris la main ({front})");
            let instructions = format!(
                "Cluser a suspendu son action sur « {target} » pour ne pas interrompre ton travail dans « {front} ». Clique sur Continuer quand tu veux qu'il reprenne."
            );
            let _ = self.perm_gate.request_user_takeover(
                &self.app,
                &self.stop_flag,
                &reason,
                &instructions,
            );
        }
    }

    #[cfg(target_os = "macos")]
    fn frontmost_app_name() -> Option<String> {
        use std::process::Command;
        let out = Command::new("osascript")
            .args([
                "-e",
                "try\ntell application \"System Events\" to get name of first application process whose frontmost is true\non error\nreturn \"\"\nend try",
            ])
            .output()
            .ok()?;
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if name.is_empty() { None } else { Some(name) }
    }

    #[cfg(target_os = "macos")]
    fn resolve_macos_app_pid(app_name: &str) -> Option<i32> {
        use std::process::Command;
        let safe = app_name.replace('"', "\\\"");
        let script = format!(
            "try\ntell application \"System Events\" to get unix id of first application process whose name is \"{safe}\"\non error\nreturn \"\"\nend try"
        );
        let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
        let pid = String::from_utf8_lossy(&out.stdout).trim().parse::<i32>().ok()?;
        if pid > 0 { Some(pid) } else { None }
    }

    #[cfg(target_os = "macos")]
    fn activate_macos_app(app_name: &str) {
        use std::process::Command;
        let safe = app_name.replace('"', "\\\"");
        let _ = Command::new("osascript")
            .args(["-e", &format!("tell application \"{safe}\" to activate")])
            .output();
    }

    #[cfg(target_os = "macos")]
    fn detect_running_browser_app(&self) -> Option<String> {
        use std::process::Command;
        let script = r#"
try
    tell application "System Events"
        set runningNames to name of every application process whose visible is true
    end tell
    set prefs to {"Comet", "Google Chrome", "Arc", "Brave Browser", "Microsoft Edge", "Firefox", "Safari"}
    repeat with b in prefs
        if runningNames contains (b as text) then
            return b as text
        end if
    end repeat
    return ""
on error
    return ""
end try
"#;
        let out = Command::new("osascript").args(["-e", script]).output().ok()?;
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if name.is_empty() { None } else { Some(name) }
    }

    /// Always brings the active browser visibly to the foreground before DOM / image / media
    /// actions so the user sees the real webpage underneath the AI cursor instead of a hidden tab.
    fn bring_browser_to_front(&mut self) {
        #[cfg(target_os = "macos")]
        {
            if let Some(browser) = self.detect_running_browser_app() {
                let already_front = Self::frontmost_app_name()
                    .is_some_and(|f| target_matches_frontmost(&f, &browser));
                if !already_front {
                    Self::activate_macos_app(&browser);
                    thread::sleep(Duration::from_millis(180));
                }
                self.set_target_app(Some(browser));
            }
        }
        #[cfg(target_os = "windows")]
        {
            use noname_os_adapter::OsAdapter;
            if let Ok(wins) = self.win_adapter.list_windows() {
                let browser_hit = wins.into_iter().find(|w| {
                    let t = w.title.to_lowercase();
                    t.contains("chrome")
                        || t.contains("edge")
                        || t.contains("comet")
                        || t.contains("brave")
                        || t.contains("firefox")
                });
                if let Some(win) = browser_hit {
                    if !win.is_foreground {
                        let ps = r#"
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class CF { [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c); }'
$p = Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle -eq $env:CLUSER_WIN_TITLE } | Select-Object -First 1
if ($p) { [CF]::ShowWindow($p.MainWindowHandle, 9) | Out-Null; [CF]::SetForegroundWindow($p.MainWindowHandle) | Out-Null }
"#;
                        let _ = silent_windows_command("powershell")
                            .args(["-NoProfile", "-NonInteractive", "-Command", ps])
                            .env("CLUSER_WIN_TITLE", &win.title)
                            .output();
                        thread::sleep(Duration::from_millis(160));
                    }
                }
            }
        }
    }

    /// Ensures the app Cluser is currently operating on is visibly on top (never hidden behind
    /// Cluser itself or another window) so the user can watch every action transparently.
    fn ensure_target_visible_frontmost(&mut self) {
        #[cfg(target_os = "macos")]
        {
            if self.last_tree_from_browser {
                self.bring_browser_to_front();
                return;
            }
            if let Some(target) = self.target_app_name.clone() {
                let already_front = Self::frontmost_app_name()
                    .is_some_and(|f| target_matches_frontmost(&f, &target));
                if !already_front {
                    Self::activate_macos_app(&target);
                    thread::sleep(Duration::from_millis(150));
                    self.target_app_pid = Self::resolve_macos_app_pid(&target);
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.last_tree_from_browser {
                self.bring_browser_to_front();
            }
        }
    }

    /// Protects the user's active focus when a single-focus OS action needs `target_app_name`:
    /// - If the user switched into another app (not Cluser itself), **auto-pauses cleanly** via the
    ///   floating HUD Continue button so Cluser NEVER steals focus or leaks keystrokes mid-sentence!
    /// - Once the user clicks Continue, briefly activates `target_app_name` and returns
    ///   `Some(previous_user_app)` so focus is restored right after the atomic shortcut/paste/type.
    #[cfg(target_os = "macos")]
    fn acquire_target_focus_guard(&mut self) -> Option<String> {
        let target = self.target_app_name.clone()?;
        let front = Self::frontmost_app_name()?;
        if target_matches_frontmost(&front, &target) {
            if self.target_app_pid.is_none() {
                self.target_app_pid = Self::resolve_macos_app_pid(&target);
            }
            return None;
        }
        if detect_focus_interference(&front, &target) && !self.is_stopped() {
            let reason = format!("En pause — tu as repris la main ({front})");
            let instructions = format!(
                "Cluser a suspendu son action sur « {target} » pour ne pas interrompre ton travail dans « {front} ». Clique sur Continuer quand tu veux qu'il reprenne."
            );
            // If user stops instead of continuing, don't reclaim focus.
            if self
                .perm_gate
                .request_user_takeover(&self.app, &self.stop_flag, &reason, &instructions)
                .is_err()
            {
                return None;
            }
        }
        Self::activate_macos_app(&target);
        thread::sleep(Duration::from_millis(120));
        self.target_app_pid = Self::resolve_macos_app_pid(&target);
        Some(front)
    }

    #[cfg(target_os = "macos")]
    fn restore_user_focus(prev_user_app: Option<String>) {
        if let Some(prev) = prev_user_app {
            let trimmed = prev.trim();
            if !trimmed.is_empty() {
                thread::sleep(Duration::from_millis(90));
                Self::activate_macos_app(trimmed);
            }
        }
    }

    /// Zero-focus-theft background text insertion for Microsoft Word & TextEdit on macOS.
    /// Inserts directly into the open document via AppleScript without touching the user's
    /// active app, keyboard focus, or physical mouse cursor!
    #[cfg(target_os = "macos")]
    fn try_background_type_macos(&self, text: &str, submit: bool) -> bool {
        use std::process::Command;
        let Some(target) = self.target_app_name.as_deref() else {
            return false;
        };
        let lower = target.to_lowercase();
        let mut payload = text.replace("\r\n", "\n");
        if submit {
            payload.push('\n');
        }

        if lower.contains("word") {
            let word_text = payload.replace('\n', "\r");
            let script = r#"
on run argv
    set txt to item 1 of argv
    tell application "Microsoft Word"
        if (count of documents) is 0 then
            make new document
        end if
        set endPos to (end of content of text object of active document) - 1
        if endPos < 0 then set endPos to 0
        set rng to create range active document start endPos end endPos
        insert text txt at rng
    end tell
end run
"#;
            let out = Command::new("osascript")
                .args(["-e", script, &word_text])
                .output();
            return out.is_ok_and(|o| o.status.success());
        }

        if lower == "textedit" {
            let script = r#"
on run argv
    set txt to item 1 of argv
    tell application "TextEdit"
        if (count of documents) is 0 then
            make new document
        end if
        set text of document 1 to (text of document 1 & txt)
    end tell
end run
"#;
            let out = Command::new("osascript")
                .args(["-e", script, &payload])
                .output();
            return out.is_ok_and(|o| o.status.success());
        }

        false
    }

    fn ensure_monitor_allowed(&self, gx: f64, gy: f64) -> Result<(), String> {
        if self.allowed_monitors.is_empty() {
            return Ok(());
        }
        let monitors = crate::collect_monitors(&self.app);
        if let Some(m) = crate::find_monitor_for_point(&monitors, gx, gy) {
            if !self.allowed_monitors.contains(&m.index) {
                let allowed_list = self
                    .allowed_monitors
                    .iter()
                    .map(|idx| format!("Screen {idx}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "Cluser Security: action blocked on Screen {} ({}) — Cluser is restricted to {} in Settings → Permissions.",
                    m.index, m.name, allowed_list
                ));
            }
        }
        Ok(())
    }

    pub fn take_pending_image(&mut self) -> Option<CapturedImage> {
        self.pending_image.take()
    }

    fn describe_tool_action(name: &str, args: &Value) -> String {
        match name {
            "launch_app" => format!(
                "Lancer l'application \"{}\"",
                args.get("name").and_then(Value::as_str).unwrap_or("?")
            ),
            "close_app" => format!(
                "Fermer l'application \"{}\"",
                args.get("name").and_then(Value::as_str).unwrap_or("?")
            ),
            "open_url" => format!(
                "Ouvrir l'URL {}",
                args.get("url").and_then(Value::as_str).unwrap_or("?")
            ),
            "open_search" => format!(
                "Rechercher \"{}\" sur {}",
                args.get("query").and_then(Value::as_str).unwrap_or("?"),
                args.get("site").and_then(Value::as_str).unwrap_or("google")
            ),
            "click_element" => format!(
                "Cliquer sur l'élément [{}]",
                args.get("id").and_then(Value::as_u64).unwrap_or(0)
            ),
            "type_text" => format!(
                "Saisir {} caractères au clavier",
                args.get("text")
                    .and_then(Value::as_str)
                    .map(|s| s.chars().count())
                    .unwrap_or(0)
            ),
            "press_hotkey" => {
                let keys = args
                    .get("keys")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join("+")
                    })
                    .unwrap_or_default();
                format!("Exécuter le raccourci {keys}")
            }
            "scroll" => format!(
                "Scroll {}",
                args.get("direction").and_then(Value::as_str).unwrap_or("down")
            ),
            "drag_mouse" => format!(
                "Drag mouse ({}) for 3D orbit/pan",
                args.get("button").and_then(Value::as_str).unwrap_or("left")
            ),
            "hold_key" => format!(
                "Hold key \"{}\" for {} ms",
                args.get("key").and_then(Value::as_str).unwrap_or("?"),
                args.get("duration_ms").and_then(Value::as_u64).unwrap_or(500)
            ),
            "inspect_canvas" => "Inspect 3D/WebGL viewport frame (<=640px)".to_string(),
            "inspect_screen" => format!(
                "Inspect native desktop ({})",
                args.get("scope").and_then(Value::as_str).unwrap_or("window")
            ),
            "clipboard" => format!(
                "Clipboard ({})",
                args.get("action").and_then(Value::as_str).unwrap_or("copy")
            ),
            "set_cursor_speed" => format!(
                "Cursor speed ({})",
                args.get("mode").and_then(Value::as_str).unwrap_or("normal")
            ),
            "manage_desktop" => format!(
                "Gérer le bureau virtuel ({})",
                args.get("action").and_then(Value::as_str).unwrap_or("?")
            ),
            "manage_window" => format!(
                "Disposer fenêtre ({}) {}",
                args.get("action").and_then(Value::as_str).unwrap_or("?"),
                args.get("app").and_then(Value::as_str).unwrap_or("")
            ),
            "list_files" => format!(
                "Lister le dossier \"{}\"",
                args.get("path").and_then(Value::as_str).unwrap_or("~")
            ),
            "read_file" => format!(
                "Lire le fichier local \"{}\"",
                args.get("path").and_then(Value::as_str).unwrap_or("?")
            ),
            "organize_files" => format!(
                "Organiser fichiers ({}) sur \"{}\"",
                args.get("action").and_then(Value::as_str).unwrap_or("?"),
                args.get("path").and_then(Value::as_str).unwrap_or("?")
            ),
            "request_user_takeover" => format!(
                "Passage de main utilisateur : {}",
                args.get("reason").and_then(Value::as_str).unwrap_or("action manuelle")
            ),
            "browser_switch_tab" => "Changer d'onglet navigateur".to_string(),
            "browser_history" => format!(
                "Historique navigateur ({})",
                args.get("direction").and_then(Value::as_str).unwrap_or("back")
            ),
            other => format!("Exécuter l'outil {other}"),
        }
    }

    #[cfg(target_os = "windows")]
    fn overlay_scale_factor(&self) -> f64 {
        self.app
            .get_webview_window("overlay")
            .and_then(|o| o.primary_monitor().ok().flatten())
            .map(|m| m.scale_factor())
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0)
    }

    pub fn is_stopped(&self) -> bool {
        self.stop_flag.load(Ordering::SeqCst)
    }

    pub fn stop_flag(&self) -> &AtomicBool {
        &self.stop_flag
    }

    #[cfg(target_os = "macos")]
    fn active_window_rect(&self) -> Option<UiRect> {
        use std::process::Command;

        let script = r#"
            try
                tell application "System Events"
                    set p to first application process whose frontmost is true
                    set w to front window of p
                    set pos to position of w
                    set sz to size of w
                    return (item 1 of pos as text) & "," & (item 2 of pos as text) & "," & (item 1 of sz as text) & "," & (item 2 of sz as text)
                end tell
            on error
                return ""
            end try
        "#;
        let out = Command::new("osascript").args(["-e", script]).output().ok()?;
        let txt = String::from_utf8_lossy(&out.stdout);
        let parts: Vec<f64> = txt
            .trim()
            .split(',')
            .filter_map(|s| s.trim().parse::<f64>().ok())
            .collect();
        if parts.len() == 4 && parts[2] > 60.0 && parts[3] > 60.0 {
            return Some(UiRect {
                x: parts[0],
                y: parts[1],
                w: parts[2],
                h: parts[3],
            });
        }
        None
    }

    #[cfg(target_os = "windows")]
    fn active_window_rect(&self) -> Option<UiRect> {
        use noname_os_adapter::OsAdapter;

        let mut adapter = noname_os_adapter::windows::WindowsAdapter::default();
        let wins = adapter.list_windows().ok()?;
        let fg = wins.into_iter().find(|w| w.is_foreground)?;
        if fg.bounds.w > 60 && fg.bounds.h > 60 {
            let scale = self.overlay_scale_factor();
            return Some(UiRect {
                x: fg.bounds.x as f64 / scale,
                y: fg.bounds.y as f64 / scale,
                w: fg.bounds.w as f64 / scale,
                h: fg.bounds.h as f64 / scale,
            });
        }
        None
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn active_window_rect(&self) -> Option<UiRect> {
        None
    }

    fn active_window_anchor(&self, fx: f64, fy: f64, fallback_x: f64, fallback_y: f64) -> (f64, f64) {
        if let Some(r) = self.active_window_rect() {
            return (
                r.x + r.w * fx.clamp(0.08, 0.92),
                r.y + r.h * fy.clamp(0.08, 0.92),
            );
        }
        (fallback_x, fallback_y)
    }

    fn show_cursor(&self, x: f64, y: f64, label: &str, bounds: Option<UiRect>) {
        let (lx, ly, ox, oy, monitor_idx) =
            crate::move_overlay_to_monitor_for_point(&self.app, x, y);
        let local_bounds = bounds.map(|b| UiRect {
            x: b.x - ox,
            y: b.y - oy,
            w: b.w,
            h: b.h,
        });
        let _ = self.app.emit_to(
            "overlay",
            "ai-cursor-move",
            json!({
                "x": lx,
                "y": ly,
                "label": label,
                "target_bounds": local_bounds,
                "monitor_index": monitor_idx,
                "show_border": self.show_active_border,
                "speed": self.cursor_speed,
            }),
        );
        let _ = self.app.emit_to(
            "main",
            "demo-cursor-step",
            json!({
                "x": x.round(),
                "y": y.round(),
                "label": label,
            }),
        );
    }

    fn pulse_click(&self, x: f64, y: f64, button: &str, double_click: bool) {
        let (lx, ly, _, _, _) = crate::move_overlay_to_monitor_for_point(&self.app, x, y);
        let _ = self.app.emit_to(
            "overlay",
            "ai-cursor-click",
            json!({
                "x": lx,
                "y": ly,
                "button": button,
                "double_click": double_click,
            }),
        );
    }

    pub fn execute_tool(&mut self, name: &str, args: &Value) -> Result<String, String> {
        if self.is_stopped() {
            return Err("Exécution interrompue par arrêt d'urgence".into());
        }

        // B8 : Gardien de permissions bloquant (respecte Supervisé/Autonome + politiques Paramètres)
        if name != "batch_actions" {
            let is_readonly_list = matches!(name, "manage_window" | "manage_desktop")
                && args.get("action").and_then(Value::as_str) == Some("list");
            let perm_tool = if is_readonly_list {
                "get_ui_tree"
            } else {
                name
            };
            let desc = Self::describe_tool_action(name, args);
            self.perm_gate.ensure_allowed(
                &self.app,
                &self.stop_flag,
                &self.control_mode,
                &self.policies,
                perm_tool,
                &desc,
            )?;
        }

        let raw_result = match name {
            "launch_app" => {
                let app_name = extract_app_name_arg(args)?;
                let lower = app_name.trim().to_lowercase();
                let is_browser = lower.contains("chrome")
                    || lower.contains("comet")
                    || lower.contains("safari")
                    || lower.contains("edge")
                    || lower.contains("firefox")
                    || lower.contains("brave")
                    || lower.contains("arc");
                self.prefer_browser_dom = is_browser;
                if !is_browser {
                    self.last_tree_from_browser = false;
                }
                self.nodes_invalidated = true;
                self.launch_app(app_name)
            }
            "close_app" => {
                let app_name = extract_app_name_arg(args)?;
                self.close_app(app_name)
            }
            "open_url" => {
                self.prefer_browser_dom = true;
                self.nodes_invalidated = true;
                let url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: url".to_string())?;
                let browser = args.get("browser").and_then(Value::as_str);
                self.open_url(url, browser)
            }
            "open_search" => {
                self.prefer_browser_dom = true;
                self.nodes_invalidated = true;
                let site = args
                    .get("site")
                    .and_then(Value::as_str)
                    .unwrap_or("google");
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: query".to_string())?;
                let browser = args.get("browser").and_then(Value::as_str);
                self.open_search(site, query, browser)
            }
            "get_ui_tree" => {
                let filter = args.get("filter").and_then(Value::as_str);
                self.get_ui_tree(filter).map(|mut out| {
                    self.ui_epoch = self.ui_epoch.saturating_add(1);
                    self.nodes_invalidated = false;
                    if self.last_nodes.len() < 4 {
                        out.push_str(
                            "\n[Tip: sparse UI tree — if this is a new, visual, or complex interface, call inspect_screen(scope=\"window\") to see the actual screen and click/drag accurately using 0.0..1.0 coordinates.]",
                        );
                    }
                    out
                })
            }
            "scroll" => {
                let direction = args
                    .get("direction")
                    .and_then(Value::as_str)
                    .unwrap_or("down");
                let amount = args.get("amount").and_then(Value::as_i64).unwrap_or(6) as i32;
                self.scroll(direction, amount)
            }
            "click_element" => {
                let id = args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                let x = args.get("x").and_then(Value::as_f64);
                let y = args.get("y").and_then(Value::as_f64);
                let button = args
                    .get("button")
                    .and_then(Value::as_str)
                    .unwrap_or("left");
                let double_click = args
                    .get("double_click")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if id.is_some() && self.nodes_invalidated && x.is_none() && y.is_none() {
                    return Err(format!(
                        "Stale UI snapshot (epoch {}): the active app/page changed since your last read. Call browser_extract() or get_ui_tree() first to refresh element IDs before clicking.",
                        self.ui_epoch
                    ));
                }
                self.click_element(id, x, y, button, double_click)
            }
            "type_text" => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: text".to_string())?;
                let id = args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);
                self.type_text(text, id, submit)
            }
            "press_hotkey" => {
                let keys: Vec<String> = args
                    .get("keys")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "Paramètre manquant: keys".to_string())?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect();
                self.press_hotkey(&keys)
            }
            "wait_ms" => {
                let ms = args
                    .get("ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(250)
                    .min(5000);
                thread::sleep(Duration::from_millis(ms));
                Ok(format!("Attente de {ms} ms terminée"))
            }
            "batch_actions" => {
                let actions = args
                    .get("actions")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "Paramètre manquant: actions".to_string())?;
                let mut results = Vec::new();
                for step in actions {
                    if self.is_stopped() {
                        return Err("Exécution interrompue par arrêt d'urgence".into());
                    }
                    let tool = step.get("tool").and_then(Value::as_str).unwrap_or("");
                    let step_args = step.get("args").cloned().unwrap_or_else(|| json!({}));
                    let res = self.execute_tool(tool, &step_args)?;
                    results.push(res);
                }
                Ok(results.join(" | "))
            }
            "browser_extract" => self.browser_extract(),
            "browser_list_tabs" => self.browser_list_tabs(),
            "browser_switch_tab" => {
                let tab_id = args.get("tab_id").and_then(Value::as_u64);
                let index = args.get("index").and_then(Value::as_u64);
                let query = args.get("query").and_then(Value::as_str);
                self.browser_switch_tab(tab_id, index, query)
            }
            "browser_history" => {
                let direction = args
                    .get("direction")
                    .and_then(Value::as_str)
                    .unwrap_or("back");
                self.browser_history(direction)
            }
            "browser_media" => self.browser_media(args),
            "drag_mouse" => {
                let from_x = args.get("from_x").and_then(Value::as_f64).unwrap_or(0.5);
                let from_y = args.get("from_y").and_then(Value::as_f64).unwrap_or(0.5);
                let to_x = args.get("to_x").and_then(Value::as_f64).unwrap_or(0.75);
                let to_y = args.get("to_y").and_then(Value::as_f64).unwrap_or(0.5);
                let button = args
                    .get("button")
                    .and_then(Value::as_str)
                    .unwrap_or("left");
                let duration_ms = args
                    .get("duration_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(450)
                    .clamp(120, 2000);
                self.drag_mouse(from_x, from_y, to_x, to_y, button, duration_ms)
            }
            "hold_key" => {
                let key = args
                    .get("key")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing parameter: key".to_string())?;
                let duration_ms = args
                    .get("duration_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(600)
                    .clamp(50, 3000);
                self.hold_key(key, duration_ms)
            }
            "inspect_canvas" => {
                let max_dim = args
                    .get("max_dim")
                    .and_then(Value::as_u64)
                    .unwrap_or(640)
                    .clamp(240, 640) as u32;
                self.inspect_canvas(max_dim)
            }
            "inspect_screen" => {
                let scope = args
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or("window");
                let max_dim = args
                    .get("max_dim")
                    .and_then(Value::as_u64)
                    .unwrap_or(800)
                    .clamp(320, 960) as u32;
                self.inspect_screen(scope, max_dim)
            }
            "clipboard" => {
                let action = args
                    .get("action")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing parameter: action".to_string())?;
                let text = args
                    .get("text")
                    .or_else(|| args.get("url"))
                    .and_then(Value::as_str);
                let id = args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                self.clipboard(action, text, id)
            }
            "set_cursor_speed" => {
                let mode = args.get("mode").and_then(Value::as_str).unwrap_or("normal");
                let mult = args.get("multiplier").and_then(Value::as_f64);
                let next = mult.unwrap_or_else(|| match mode.trim().to_lowercase().as_str() {
                    "ultra_slow" | "cinematic" | "très lent" => 0.28,
                    "slow" | "lent" | "doucement" => 0.42,
                    "fast" | "rapide" => 1.75,
                    _ => 1.0,
                });
                self.cursor_speed = next.clamp(0.22, 2.5);
                Ok(format!(
                    "Cursor movement speed set to {:.2}x (mode={mode}). All following glides and drags will use this pace.",
                    self.cursor_speed
                ))
            }
            "manage_desktop" => {
                let action = args
                    .get("action")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: action".to_string())?;
                let desktop_id = args.get("desktop_id").and_then(Value::as_str);
                self.manage_desktop(action, desktop_id)
            }
            "manage_window" => {
                self.nodes_invalidated = true;
                self.manage_window(args)
            }
            "list_files" => {
                let path = args.get("path").and_then(Value::as_str).unwrap_or("~");
                let query = args.get("query").and_then(Value::as_str);
                let max_results = args
                    .get("max_results")
                    .and_then(Value::as_u64)
                    .unwrap_or(40) as usize;
                let recursive = args
                    .get("recursive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                crate::fs_tools::list_files(path, query, max_results, recursive)
            }
            "read_file" => {
                let path = args
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing parameter: path".to_string())?;
                let max_chars = args
                    .get("max_chars")
                    .and_then(Value::as_u64)
                    .unwrap_or(4000) as usize;
                crate::fs_tools::read_local_file(path, max_chars)
            }
            "organize_files" => {
                let action = args
                    .get("action")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing parameter: action".to_string())?;
                let path = args
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing parameter: path".to_string())?;
                let destination = args.get("destination").and_then(Value::as_str);
                crate::fs_tools::organize_files(action, path, destination)
            }
            "request_user_takeover" => {
                let reason = args
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("Manual step required");
                let instructions = args
                    .get("instructions")
                    .and_then(Value::as_str)
                    .unwrap_or("Complete this step on your screen, then click Continue.");
                self.perm_gate
                    .request_user_takeover(&self.app, &self.stop_flag, reason, instructions)
            }
            other => Err(format!("Outil inconnu: {other}")),
        };

        // Optimisation tokens : plafonner la sortie renvoyée au LLM (anti-explosion sur DOM géant)
        raw_result.map(|s| {
            const MAX_OUT_CHARS: usize = 3500;
            if s.chars().count() > MAX_OUT_CHARS {
                let truncated: String = s.chars().take(MAX_OUT_CHARS).collect();
                format!("{truncated}\n...[tronqué pour économiser les tokens]")
            } else {
                s
            }
        })
    }

    fn browser_extract(&mut self) -> Result<String, String> {
        if !self.browser.is_connected() {
            return Err(
                "Extension Browser Bridge non connectée — utilise get_ui_tree ou charge extensions/browser-bridge.".into(),
            );
        }
        let res = self.browser.call("extract", json!({}))?;
        if let Some(vp) = res
            .get("viewport_bounds")
            .cloned()
            .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
        {
            self.last_viewport_bounds = Some(vp);
        }
        let kind = res.get("kind").and_then(Value::as_str).unwrap_or("web");
        let title = res.get("title").and_then(Value::as_str).unwrap_or("Page web");
        self.bring_browser_to_front();
        let (ax, ay) = self.active_window_anchor(0.46, 0.34, 480.0, 260.0);
        self.show_cursor(
            ax,
            ay,
            &format!("Lecture DOM · {}", title.chars().take(24).collect::<String>()),
            None,
        );
        let url = res.get("url").and_then(Value::as_str).unwrap_or("");
        let summary = res.get("summary").and_then(Value::as_str).unwrap_or("");
        let cookie_banner = res
            .get("cookie_banner")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let items = res
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        self.last_nodes.clear();
        self.last_tree_from_browser = true;
        self.ui_epoch = self.ui_epoch.saturating_add(1);
        self.nodes_invalidated = false;

        let mut out = format!("EXTRACT[{kind}] \"{title}\" ({url})\n");
        if cookie_banner {
            out.push_str("[Note: cookie banner detected]\n");
        }
        if let Some(c3d) = res.get("canvas3d").filter(|v| !v.is_null()) {
            let cid = c3d.get("id").and_then(Value::as_u64).unwrap_or(0);
            let cw = c3d.get("width").and_then(Value::as_u64).unwrap_or(0);
            let ch = c3d.get("height").and_then(Value::as_u64).unwrap_or(0);
            let pct = c3d.get("viewport_pct").and_then(Value::as_u64).unwrap_or(0);
            out.push_str(&format!(
                "[3D/WEBGL CANVAS DETECTED] [{cid}] {cw}x{ch} ({pct}% viewport) — call inspect_canvas() to see the 3D scene, click_element({cid}) to focus, drag_mouse() to orbit/pan, hold_key(w/a/s/d/arrows) to walk, scroll() to zoom.\n"
            ));
        }
        if !summary.is_empty() {
            out.push_str(&format!("RÉSUMÉ: {summary}\n"));
        }
        for item in &items {
            let id = item.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
            let it_title = item.get("title").and_then(Value::as_str).unwrap_or("");
            let meta = item.get("meta").and_then(Value::as_str).unwrap_or("");
            let bounds = item
                .get("bounds")
                .cloned()
                .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
                .unwrap_or(UiRect {
                    x: 400.0,
                    y: 300.0,
                    w: 120.0,
                    h: 28.0,
                });
            self.last_nodes.push(CachedNode {
                id,
                role: "link".to_string(),
                name: it_title.to_string(),
                value: if meta.is_empty() { None } else { Some(meta.to_string()) },
                bounds,
            });
            if meta.is_empty() {
                out.push_str(&format!("[{id}] \"{it_title}\"\n"));
            } else {
                out.push_str(&format!("[{id}] \"{it_title}\" ({meta})\n"));
            }
        }
        if items.is_empty() && summary.is_empty() {
            out.push_str("(Aucun résultat structuré — appelle get_ui_tree())\n");
        }
        let images = res
            .get("images")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if !images.is_empty() {
            out.push_str("IMAGES (copiables dans le presse-papiers OS via clipboard(action=\"copy_image\", id=<id>)):\n");
            for img in &images {
                let id = img.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
                let alt = img.get("alt").and_then(Value::as_str).unwrap_or("Image");
                let src = img.get("src").and_then(Value::as_str).unwrap_or("");
                let iw = img.get("width").and_then(Value::as_u64).unwrap_or(0);
                let ih = img.get("height").and_then(Value::as_u64).unwrap_or(0);
                let bounds = img
                    .get("bounds")
                    .cloned()
                    .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
                    .unwrap_or(UiRect {
                        x: 400.0,
                        y: 300.0,
                        w: 180.0,
                        h: 120.0,
                    });
                self.last_nodes.push(CachedNode {
                    id,
                    role: "image".to_string(),
                    name: alt.to_string(),
                    value: Some(src.to_string()),
                    bounds,
                });
                out.push_str(&format!("[{id}] IMG \"{alt}\" ({iw}x{ih})\n"));
            }
        }
        Ok(out)
    }

    fn browser_list_tabs(&mut self) -> Result<String, String> {
        if !self.browser.is_connected() {
            return Err("Extension Browser Bridge non connectée.".into());
        }
        let res = self.browser.call("list_tabs", json!({}))?;
        let tabs = res
            .get("tabs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut out = format!("TABS ({})\n", tabs.len());
        for t in &tabs {
            let idx = t.get("index").and_then(Value::as_u64).unwrap_or(0);
            let active = if t.get("active").and_then(Value::as_bool).unwrap_or(false) {
                " *"
            } else {
                ""
            };
            let title = t.get("title").and_then(Value::as_str).unwrap_or("");
            let url = t.get("url").and_then(Value::as_str).unwrap_or("");
            out.push_str(&format!("[{idx}] \"{title}\" ({url}){active}\n"));
        }
        Ok(out)
    }

    fn browser_switch_tab(
        &mut self,
        tab_id: Option<u64>,
        index: Option<u64>,
        query: Option<&str>,
    ) -> Result<String, String> {
        if !self.browser.is_connected() {
            return Err("Extension Browser Bridge non connectée.".into());
        }
        let res = self.browser.call(
            "switch_tab",
            json!({ "tab_id": tab_id, "index": index, "query": query }),
        )?;
        self.bring_browser_to_front();
        Ok(res
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Onglet activé.")
            .to_string())
    }

    fn browser_media(&mut self, args: &Value) -> Result<String, String> {
        if !self.browser.is_connected() {
            return Err("Extension Browser Bridge non connectée.".into());
        }
        let res = self.browser.call("media", args.clone())?;
        self.bring_browser_to_front();
        let msg = res
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Action média effectuée.")
            .to_string();
        if let Some(b) = res
            .get("bounds")
            .cloned()
            .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
        {
            let cx = b.x + b.w / 2.0;
            let cy = b.y + b.h / 2.0;
            self.show_cursor(cx, cy, &format!("Vidéo · {msg}"), Some(b));
            thread::sleep(Duration::from_millis(320));
            self.pulse_click(cx, cy, "left", false);
        }
        Ok(msg)
    }

    fn browser_history(&mut self, direction: &str) -> Result<String, String> {
        if !self.browser.is_connected() {
            return Err("Extension Browser Bridge non connectée.".into());
        }
        let res = self
            .browser
            .call("history", json!({ "direction": direction }))?;
        self.bring_browser_to_front();
        thread::sleep(Duration::from_millis(450));
        Ok(res
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Navigation historique effectuée.")
            .to_string())
    }

    #[cfg(target_os = "macos")]
    fn normalize_macos_app_name(app_name: &str) -> &str {
        match app_name.trim().to_lowercase().as_str() {
            "word" | "ms word" | "microsoft word" => "Microsoft Word",
            "excel" | "ms excel" | "microsoft excel" => "Microsoft Excel",
            "powerpoint" | "ms powerpoint" | "microsoft powerpoint" => "Microsoft PowerPoint",
            "outlook" | "microsoft outlook" => "Microsoft Outlook",
            "onenote" | "microsoft onenote" => "Microsoft OneNote",
            "chrome" | "google chrome" => "Google Chrome",
            "vscode" | "vs code" | "code" => "Visual Studio Code",
            "notepad" | "bloc-notes" => "TextEdit",
            "calculatrice" | "calculator" | "calc" => "Calculator",
            "réglages" | "reglages" | "parametres" | "paramètres" | "settings" => "System Settings",
            "calendrier" | "calendar" => "Calendar",
            "fichiers" | "finder" => "Finder",
            "courrier" | "mail" => "Mail",
            "musique" | "music" | "apple music" | "apple musique" | "itunes" => "Music",
            "aperçu" | "apercu" | "preview" => "Preview",
            "rappels" | "reminders" => "Reminders",
            "messages" | "imessage" => "Messages",
            "photos" => "Photos",
            "terminal" => "Terminal",
            "safari" => "Safari",
            "spotify" => "Spotify",
            "discord" => "Discord",
            "slack" => "Slack",
            "whatsapp" => "WhatsApp",
            "figma" => "Figma",
            "notion" => "Notion",
            "obsidian" => "Obsidian",
            "fl studio" | "flstudio" | "fl" => "FL Studio",
            "ableton" | "ableton live" => "Ableton Live",
            "logic" | "logic pro" => "Logic Pro",
            "garageband" | "garage band" => "GarageBand",
            "blender" => "Blender",
            "photoshop" | "adobe photoshop" => "Adobe Photoshop",
            "premiere" | "premiere pro" => "Adobe Premiere Pro",
            _ => app_name.trim(),
        }
    }

    #[cfg(target_os = "macos")]
    fn find_macos_dock_icon(normalized: &str, raw_name: &str) -> Option<(String, UiRect)> {
        use std::process::Command;

        let script = r#"
            tell application "System Events"
                tell process "Dock"
                    set outText to ""
                    repeat with itemEl in UI elements of list 1
                        try
                            set nm to name of itemEl
                            set p to position of itemEl
                            set s to size of itemEl
                            if nm is not missing value then
                                set outText to outText & nm & "|" & (item 1 of p) & "," & (item 2 of p) & "," & (item 1 of s) & "," & (item 2 of s) & linefeed
                            end if
                        end try
                    end repeat
                    return outText
                end tell
            end tell
        "#;
        let out = Command::new("osascript").args(["-e", script]).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        match_dock_icon_entry(&stdout, normalized, raw_name)
    }

    #[cfg(target_os = "macos")]
    fn launch_app(&mut self, app_name: &str) -> Result<String, String> {
        use std::process::Command;

        let normalized = Self::normalize_macos_app_name(app_name);

        // v2: If the app is right there in the user's macOS Dock, glide the human-like AI cursor
        // directly onto the Dock icon and perform an expressive tactile click to launch it!
        let mut clicked_dock = false;
        if let Some((dock_label, bounds)) = Self::find_macos_dock_icon(normalized, app_name) {
            let cx = bounds.x + bounds.w / 2.0;
            let cy = bounds.y + bounds.h / 2.0;
            if self.ensure_monitor_allowed(cx, cy).is_ok() {
                self.show_cursor(cx, cy, &format!("Dock · {dock_label}"), Some(bounds.clone()));
                thread::sleep(Duration::from_millis(self.glide_wait_ms(360)));
                if self.is_stopped() {
                    return Err("Emergency stop".into());
                }
                self.pulse_click(cx, cy, "left", false);
                macos_cg::click_at(cx, cy, "left", false);
                thread::sleep(Duration::from_millis(450));
                clicked_dock = true;
            }
        }

        if !clicked_dock {
            self.show_cursor(420.0, 220.0, &format!("Ouverture · {normalized}"), None);
            if normalized.eq_ignore_ascii_case("finder") {
                let script = r#"
                    tell application "Finder"
                        activate
                        if (count of windows) is 0 then
                            make new Finder window
                        end if
                    end tell
                "#;
                let status = Command::new("osascript")
                    .args(["-e", script])
                    .status()
                    .map_err(|e| format!("Impossible d'ouvrir Finder: {e}"))?;
                if !status.success() {
                    return Err("osascript Finder a échoué".into());
                }
            } else {
                let status = Command::new("open")
                    .args(["-a", normalized])
                    .status()
                    .map_err(|e| format!("Impossible de lancer {normalized}: {e}"))?;
                if !status.success() {
                    return Err(format!("Application introuvable sur macOS: {normalized}"));
                }
            }
        }

        // Ensure frontmost focus & ready document for Word / TextEdit / Finder
        let safe_app = normalized.replace('"', "\\\"");
        let _ = Command::new("osascript")
            .args(["-e", &format!("tell application \"{safe_app}\" to activate")])
            .output();
        if normalized == "Microsoft Word" {
            thread::sleep(Duration::from_millis(650));
            let word_script = r#"
                tell application "Microsoft Word"
                    activate
                    if (count of documents) is 0 then
                        make new document
                    end if
                end tell
            "#;
            let _ = Command::new("osascript").args(["-e", word_script]).output();
            thread::sleep(Duration::from_millis(350));
        } else if normalized == "TextEdit" {
            thread::sleep(Duration::from_millis(350));
            let te_script = r#"
                tell application "TextEdit"
                    activate
                    if (count of documents) is 0 then
                        make new document
                    end if
                end tell
            "#;
            let _ = Command::new("osascript").args(["-e", te_script]).output();
        }

        thread::sleep(Duration::from_millis(260));
        self.set_target_app(Some(normalized.to_string()));
        let (ax, ay) = self.active_window_anchor(0.48, 0.30, 520.0, 240.0);
        self.show_cursor(ax, ay, &format!("Ouvert · {normalized}"), None);
        if clicked_dock {
            Ok(format!(
                "Application '{normalized}' ouverte par clic direct sur son icône dans le Dock."
            ))
        } else {
            Ok(format!(
                "Application '{normalized}' ouverte et mise au premier plan (document prêt)."
            ))
        }
    }

    #[cfg(target_os = "macos")]
    fn close_app(&mut self, app_name: &str) -> Result<String, String> {
        use std::process::Command;

        let normalized = Self::normalize_macos_app_name(app_name);
        if normalized.eq_ignore_ascii_case("finder") {
            return Err("Finder ne peut pas être quitté sur macOS.".into());
        }

        self.show_cursor(420.0, 220.0, &format!("Fermeture · {normalized}"), None);
        let safe_app = normalized.replace('"', "\\\"");
        let script = format!("tell application \"{safe_app}\" to quit");
        let output = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Impossible de fermer {normalized} : {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("Échec fermeture '{normalized}' : {err}"));
        }

        if self
            .target_app_name
            .as_deref()
            .is_some_and(|t| target_matches_frontmost(t, normalized))
        {
            self.set_target_app(None);
        }

        thread::sleep(Duration::from_millis(220));
        Ok(format!("Application '{normalized}' fermée proprement."))
    }

    #[cfg(target_os = "windows")]
    fn manage_desktop(&mut self, action: &str, desktop_id: Option<&str>) -> Result<String, String> {
        use noname_os_adapter::{DesktopAction, OsAdapter};

        let act = match action.trim().to_lowercase().as_str() {
            "create" | "new" => DesktopAction::Create,
            "list" => DesktopAction::List,
            "switch" => DesktopAction::Switch,
            "close" | "home" => DesktopAction::Close,
            "overview" | "mission_control" | "task_view" => {
                self.show_cursor(420.0, 200.0, "Vue des bureaux (Win+Tab)", None);
                self.press_hotkey(&["win".to_string(), "tab".to_string()])?;
                return Ok("Vue des bureaux Windows (Win+Tab) ouverte.".into());
            }
            "show_desktop" => {
                self.show_cursor(420.0, 200.0, "Afficher le bureau (Win+D)", None);
                self.press_hotkey(&["win".to_string(), "d".to_string()])?;
                return Ok("Bureau Windows affiché / restauré (Win+D).".into());
            }
            other => return Err(format!("Action manage_desktop inconnue : {other}")),
        };
        self.show_cursor(420.0, 200.0, &format!("Bureau IA · {action}"), None);
        self.win_adapter.manage_desktop(act, desktop_id)
    }

    #[cfg(target_os = "macos")]
    fn manage_desktop(&mut self, action: &str, desktop_id: Option<&str>) -> Result<String, String> {
        use std::process::Command;

        let act = action.trim().to_lowercase();
        self.show_cursor(420.0, 180.0, &format!("Spaces macOS · {act}"), None);

        match act.as_str() {
            "list" => {
                let script = r#"
                    tell application "System Events"
                        set appNames to name of every application process whose visible is true
                    end tell
                    set AppleScript's text item delimiters to ", "
                    return appNames as text
                "#;
                let apps_out = Command::new("osascript")
                    .args(["-e", script])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_default();

                let spaces_plist = Command::new("defaults")
                    .args(["read", "com.apple.spaces", "SpacesDisplayConfiguration"])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                    .unwrap_or_default();
                let space_count = spaces_plist.matches("ManagedSpaceID").count().max(1);

                Ok(format!(
                    "MACOS SPACES ({space_count} bureau(x) détecté(s))\nApps visibles : {apps_out}"
                ))
            }
            "create" => {
                // Ouvre Mission Control puis clique le bouton '+' (Ajouter un bureau)
                let _ = Command::new("open")
                    .args(["-a", "Mission Control"])
                    .status()
                    .map_err(|e| format!("Impossible d'ouvrir Mission Control : {e}"))?;
                thread::sleep(Duration::from_millis(550));

                let script = r#"
                    tell application "System Events"
                        tell process "Dock"
                            set clickedAdd to false
                            try
                                repeat with g in groups of group 1
                                    repeat with b in buttons of g
                                        set d to (description of b) as text
                                        if d contains "add desktop" or d contains "ajouter un bureau" or d contains "Add Desktop" then
                                            click b
                                            set clickedAdd to true
                                            exit repeat
                                        end if
                                    end repeat
                                    if clickedAdd then exit repeat
                                end repeat
                            end try
                            return clickedAdd
                        end tell
                    end tell
                "#;
                let out = Command::new("osascript").args(["-e", script]).output();
                let clicked = out
                    .as_ref()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
                    .unwrap_or(false);

                thread::sleep(Duration::from_millis(350));
                // Ferme Mission Control (Esc) puis bascule sur le nouveau Space à droite
                let _ = self.press_hotkey(&["escape".to_string()]);
                thread::sleep(Duration::from_millis(300));
                if clicked {
                    let _ = self.press_hotkey(&["ctrl".to_string(), "right".to_string()]);
                    Ok("Nouveau bureau macOS (Space) créé via Mission Control et activé.".into())
                } else {
                    Ok(
                        "Mission Control ouvert (si macOS demande l'accès Accessibilité pour le Dock, clique '+' en haut à droite ou utilise switch).".into(),
                    )
                }
            }
            "switch" => {
                let target = desktop_id.unwrap_or("next").trim().to_lowercase();
                let dir_key = if target == "prev" || target == "left" || target == "1" {
                    "left"
                } else {
                    "right"
                };
                self.press_hotkey(&["ctrl".to_string(), dir_key.to_string()])?;
                thread::sleep(Duration::from_millis(400));
                Ok(format!(
                    "Basculement de bureau macOS (Space) vers {dir_key} effectué."
                ))
            }
            "close" => {
                // Retour sûr sur le Space principal (Ctrl+Left) sans fermer de fenêtres utilisateur
                self.press_hotkey(&["ctrl".to_string(), "left".to_string()])?;
                thread::sleep(Duration::from_millis(400));
                Ok("Retour sur le bureau principal macOS effectué (fenêtres préservées).".into())
            }
            "overview" | "mission_control" | "task_view" => {
                let _ = Command::new("open")
                    .args(["-a", "Mission Control"])
                    .status()
                    .map_err(|e| format!("Impossible d'ouvrir Mission Control : {e}"))?;
                thread::sleep(Duration::from_millis(450));
                Ok("Mission Control (vue d'ensemble des Spaces et fenêtres) ouvert.".into())
            }
            "show_desktop" => {
                // Raccourci natif macOS pour révéler le bureau sans fermer d'apps
                let script = "tell application \"System Events\" to key code 103";
                let _ = Command::new("osascript").args(["-e", script]).output();
                thread::sleep(Duration::from_millis(300));
                Ok("Affichage du bureau macOS basculé (F11).".into())
            }
            other => Err(format!("Action manage_desktop inconnue : {other}")),
        }
    }

    fn resolve_target_monitor(&self, screen_idx: Option<usize>) -> Result<crate::MonitorDto, String> {
        let monitors = crate::collect_monitors(&self.app);
        if monitors.is_empty() {
            return Ok(crate::MonitorDto {
                index: 1,
                name: "Primary".into(),
                x: 0,
                y: 0,
                width: 1440,
                height: 900,
                scale_factor: 1.0,
                is_primary: true,
            });
        }
        let chosen = if let Some(idx) = screen_idx {
            monitors
                .iter()
                .find(|m| m.index == idx)
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "Écran {idx} introuvable ({} écran(s) détecté(s)).",
                        monitors.len()
                    )
                })?
        } else if !self.allowed_monitors.is_empty() {
            let has_valid_allowed = monitors
                .iter()
                .any(|m| self.allowed_monitors.contains(&m.index));
            if !has_valid_allowed {
                // Stale screen index (e.g. external display unplugged) -> gracefully pick primary
                return Ok(monitors
                    .iter()
                    .find(|m| m.is_primary)
                    .cloned()
                    .unwrap_or_else(|| monitors[0].clone()));
            }
            monitors
                .iter()
                .find(|m| self.allowed_monitors.contains(&m.index))
                .cloned()
                .unwrap_or_else(|| monitors[0].clone())
        } else {
            monitors
                .iter()
                .find(|m| m.is_primary)
                .cloned()
                .unwrap_or_else(|| monitors[0].clone())
        };
        let cx = chosen.x as f64 + chosen.width as f64 / 2.0;
        let cy = chosen.y as f64 + chosen.height as f64 / 2.0;
        self.ensure_monitor_allowed(cx, cy)?;
        Ok(chosen)
    }

    fn manage_window(&mut self, args: &Value) -> Result<String, String> {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("list")
            .trim()
            .to_lowercase();
        let app_name = args
            .get("app")
            .or_else(|| args.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let second_app = args
            .get("second_app")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let screen_idx = args.get("screen").and_then(Value::as_u64).map(|v| v as usize);
        let direction = args
            .get("direction")
            .and_then(Value::as_str)
            .unwrap_or("next")
            .trim()
            .to_lowercase();

        self.manage_window_native(&action, app_name, second_app, screen_idx, &direction)
    }

    #[cfg(target_os = "macos")]
    fn macos_usable_screen_rect(&self, mon: &crate::MonitorDto) -> UiRect {
        use std::process::Command;
        let fallback = UiRect {
            x: mon.x as f64,
            y: mon.y as f64 + 28.0,
            w: (mon.width as f64).max(320.0),
            h: (mon.height as f64 - 34.0).max(240.0),
        };
        let jxa = format!(
            r#"ObjC.import("AppKit");
const screens = $.NSScreen.screens;
const count = screens.count;
if (count === 0) {{ ""; }} else {{
  const primaryH = screens.objectAtIndex(0).frame.size.height;
  const tx = {mx};
  const ty = {my};
  const tw = {mw};
  const th = {mh};
  let best = null;
  let bestDist = 1e18;
  for (let i = 0; i < count; i++) {{
    const s = screens.objectAtIndex(i);
    const f = s.frame;
    const v = s.visibleFrame;
    const fx = f.origin.x;
    const fy = primaryH - (f.origin.y + f.size.height);
    const d = Math.abs(fx - tx) + Math.abs(fy - ty) + Math.abs(f.size.width - tw) + Math.abs(f.size.height - th);
    if (d < bestDist) {{
      bestDist = d;
      const vx = v.origin.x;
      const vy = primaryH - (v.origin.y + v.size.height);
      best = [Math.round(vx), Math.round(vy), Math.round(v.size.width), Math.round(v.size.height)].join(",");
    }}
  }}
  best || "";
}}"#,
            mx = mon.x,
            my = mon.y,
            mw = mon.width,
            mh = mon.height
        );
        let Ok(out) = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", &jxa])
            .output()
        else {
            return fallback;
        };
        if !out.status.success() {
            return fallback;
        }
        let txt = String::from_utf8_lossy(&out.stdout);
        let parts: Vec<f64> = txt
            .trim()
            .split(',')
            .filter_map(|s| s.trim().parse::<f64>().ok())
            .collect();
        if parts.len() == 4 && parts[2] >= 320.0 && parts[3] >= 240.0 {
            UiRect {
                x: parts[0],
                y: parts[1],
                w: parts[2],
                h: parts[3],
            }
        } else {
            fallback
        }
    }

    #[cfg(target_os = "macos")]
    fn set_macos_window_bounds(&self, app_name: &str, rect: &UiRect) -> Result<WindowBoundsOutcome, String> {
        use std::process::Command;
        let safe_app = app_name.replace('"', "\\\"");
        let x = rect.x.round() as i32;
        let y = rect.y.round() as i32;
        let w = rect.w.round().max(320.0) as i32;
        let h = rect.h.round().max(240.0) as i32;

        // Rectangle-style 2-pass set (position -> size -> position) prevents macOS / Electron
        // from clamping or drifting windows when moving across displays with different sizes.
        let script = format!(
            r#"
tell application "System Events"
    if not (exists process "{safe_app}") then
        error "App not running"
    end if
    tell process "{safe_app}"
        if (count of windows) is 0 then
            error "No open window"
        end if
        set canResize to true
        try
            if exists attribute "AXSize" of window 1 then
                set canResize to settable of attribute "AXSize" of window 1
            else
                set canResize to false
            end if
        on error
            set canResize to true
        end try
        set position of window 1 to {{{x}, {y}}}
        if canResize then
            try
                set size of window 1 to {{{w}, {h}}}
                delay 0.04
                set position of window 1 to {{{x}, {y}}}
                set actualSz to size of window 1
                return "RESIZED:" & (item 1 of actualSz as text) & "," & (item 2 of actualSz as text)
            on error
                return "POSITION_ONLY"
            end try
        else
            return "POSITION_ONLY"
        end if
    end tell
end tell
"#
        );
        let out = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Erreur redimensionnement macOS : {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("Impossible de placer '{app_name}' : {err}"));
        }
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if stdout == "POSITION_ONLY" {
            return Ok(WindowBoundsOutcome::PositionOnly);
        }
        if let Some(dims) = stdout.strip_prefix("RESIZED:") {
            let parts: Vec<i32> = dims
                .split(',')
                .filter_map(|s| s.trim().parse::<f64>().ok().map(|v| v.round() as i32))
                .collect();
            if parts.len() == 2 && (parts[0] > w + 24 || parts[1] > h + 24) {
                return Ok(WindowBoundsOutcome::Clamped {
                    actual_w: parts[0],
                    actual_h: parts[1],
                });
            }
        }
        Ok(WindowBoundsOutcome::Resized)
    }

    #[cfg(target_os = "macos")]
    fn set_macos_window_position_only(&self, app_name: &str, x: f64, y: f64) -> Result<(), String> {
        use std::process::Command;
        let safe_app = app_name.replace('"', "\\\"");
        let xi = x.round() as i32;
        let yi = y.round() as i32;
        let script = format!(
            r#"
tell application "System Events"
    if not (exists process "{safe_app}") then
        error "App not running"
    end if
    tell process "{safe_app}"
        if (count of windows) is 0 then
            error "No open window"
        end if
        set position of window 1 to {{{xi}, {yi}}}
    end tell
end tell
"#
        );
        let out = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Erreur positionnement macOS : {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("Impossible de positionner '{app_name}' : {err}"));
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn macos_window_bounds(&self, app_name: &str) -> Option<UiRect> {
        use std::process::Command;
        let safe_app = app_name.replace('"', "\\\"");
        let script = format!(
            r#"
try
    tell application "System Events"
        tell process "{safe_app}"
            set pos to position of window 1
            set sz to size of window 1
            return (item 1 of pos as text) & "," & (item 2 of pos as text) & "," & (item 1 of sz as text) & "," & (item 2 of sz as text)
        end tell
    end tell
on error
    return ""
end try
"#
        );
        let out = Command::new("osascript").args(["-e", &script]).output().ok()?;
        let txt = String::from_utf8_lossy(&out.stdout);
        let parts: Vec<f64> = txt
            .trim()
            .split(',')
            .filter_map(|s| s.trim().parse::<f64>().ok())
            .collect();
        if parts.len() == 4 && parts[2] > 60.0 && parts[3] > 60.0 {
            Some(UiRect { x: parts[0], y: parts[1], w: parts[2], h: parts[3] })
        } else {
            None
        }
    }

    #[cfg(target_os = "macos")]
    fn manage_window_native(
        &mut self,
        action: &str,
        app_name: Option<&str>,
        second_app: Option<&str>,
        screen_idx: Option<usize>,
        direction: &str,
    ) -> Result<String, String> {
        use std::process::Command;

        if action == "list" {
            let script = r#"
tell application "System Events"
    set out to ""
    repeat with p in (every application process whose visible is true)
        set pname to name of p
        try
            if (count of windows of p) > 0 then
                set w to window 1 of p
                set wt to ""
                try
                    set wt to name of w as text
                end try
                set pos to position of w
                set sz to size of w
                set out to out & pname & " | " & wt & " (" & (item 1 of pos) & "," & (item 2 of pos) & " " & (item 1 of sz) & "x" & (item 2 of sz) & ")" & linefeed
            end if
        end try
    end repeat
    return out
end tell
"#;
            let out = Command::new("osascript")
                .args(["-e", script])
                .output()
                .map_err(|e| format!("Erreur lecture fenêtres macOS : {e}"))?;
            let list = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok(if list.is_empty() {
                "Aucune fenêtre visible détectée.".into()
            } else {
                format!("FENÊTRES OUVERTES :\n{list}")
            });
        }

        let resolved_target: String = if let Some(raw) = app_name {
            Self::normalize_macos_app_name(raw).to_string()
        } else if let Some(t) = &self.target_app_name {
            t.clone()
        } else if let Some(f) = Self::frontmost_app_name() {
            f
        } else {
            return Err("Impossible d'identifier la fenêtre cible.".into());
        };

        if action == "focus" {
            return self.launch_app(&resolved_target);
        }

        if action == "side_by_side" {
            let right_raw = second_app
                .ok_or_else(|| "Paramètre manquant : second_app pour side_by_side".to_string())?;
            let right_app = Self::normalize_macos_app_name(right_raw).to_string();
            let mon = self.resolve_target_monitor(screen_idx)?;
            let left_policy = classify_app_window_placement(&resolved_target);
            let right_policy = classify_app_window_placement(&right_app);

            // Ensure both apps are running & have open windows
            if self.macos_window_bounds(&resolved_target).is_none() {
                let _ = self.launch_app(&resolved_target);
                thread::sleep(Duration::from_millis(350));
            }
            if self.macos_window_bounds(&right_app).is_none() {
                let _ = self.launch_app(&right_app);
                thread::sleep(Duration::from_millis(350));
            }

            let usable = self.macos_usable_screen_rect(&mon);
            let left_rect = compute_window_layout_rect(
                usable.x,
                usable.y,
                usable.w,
                usable.h,
                "left",
                0.0,
                0.0,
            )
            .ok_or_else(|| "Layout left invalide".to_string())?;
            let right_rect = compute_window_layout_rect(
                usable.x,
                usable.y,
                usable.w,
                usable.h,
                "right",
                0.0,
                0.0,
            )
            .ok_or_else(|| "Layout right invalide".to_string())?;

            let mut notes = Vec::new();

            // Place left app (adapt smartly if FixedUtility)
            let left_bounds = self.macos_window_bounds(&resolved_target);
            let right_bounds = self.macos_window_bounds(&right_app);

            if left_policy == WindowPlacementPolicy::FixedUtility {
                let (nw, nh) = left_bounds
                    .as_ref()
                    .map(|b| (b.w, b.h))
                    .unwrap_or((360.0, 480.0));
                let (px, py) = compute_natural_anchor_position(&usable, (nw, nh), "left", 0.0, 0.0);
                self.show_cursor(px + nw / 2.0, py + 24.0, &format!("Position · {resolved_target}"), None);
                self.set_macos_window_position_only(&resolved_target, px, py)?;
                notes.push(format!("'{resolved_target}' gardé à sa taille naturelle"));
            } else {
                let mut target_left = left_rect.clone();
                if right_policy == WindowPlacementPolicy::FixedUtility {
                    let rw = right_bounds.as_ref().map(|b| b.w).unwrap_or(360.0);
                    let main_w = (usable.w - rw - 24.0).max(left_rect.w);
                    target_left.w = main_w;
                }
                let lc_x = target_left.x + target_left.w / 2.0;
                let lc_y = target_left.y + 32.0;
                self.show_cursor(lc_x, lc_y, &format!("Split gauche · {resolved_target}"), Some(target_left.clone()));
                let outcome = self.set_macos_window_bounds(&resolved_target, &target_left)?;
                let note = format_bounds_outcome_note(outcome, target_left.w, target_left.h);
                if !note.is_empty() {
                    notes.push(format!("'{resolved_target}'{note}"));
                }
            }
            thread::sleep(Duration::from_millis(160));

            // Place right app (adapt smartly if FixedUtility)
            if right_policy == WindowPlacementPolicy::FixedUtility {
                let (nw, nh) = right_bounds
                    .as_ref()
                    .map(|b| (b.w, b.h))
                    .unwrap_or((360.0, 480.0));
                let (px, py) = compute_natural_anchor_position(&usable, (nw, nh), "right", 0.0, 0.0);
                self.show_cursor(px + nw / 2.0, py + 24.0, &format!("Position · {right_app}"), None);
                self.set_macos_window_position_only(&right_app, px, py)?;
                notes.push(format!("'{right_app}' gardé à sa taille naturelle"));
            } else {
                let mut target_right = right_rect.clone();
                if left_policy == WindowPlacementPolicy::FixedUtility {
                    let lw = left_bounds.as_ref().map(|b| b.w).unwrap_or(360.0);
                    let x_start = usable.x + lw + 24.0;
                    let main_w = (usable.x + usable.w - x_start).max(right_rect.w);
                    target_right.x = x_start;
                    target_right.w = main_w;
                }
                let rc_x = target_right.x + target_right.w / 2.0;
                let rc_y = target_right.y + 32.0;
                self.show_cursor(rc_x, rc_y, &format!("Split droite · {right_app}"), Some(target_right.clone()));
                let outcome = self.set_macos_window_bounds(&right_app, &target_right)?;
                let note = format_bounds_outcome_note(outcome, target_right.w, target_right.h);
                if !note.is_empty() {
                    notes.push(format!("'{right_app}'{note}"));
                }
            }

            // Bring BOTH tiled windows visibly above background apps
            Self::activate_macos_app(&right_app);
            thread::sleep(Duration::from_millis(80));
            Self::activate_macos_app(&resolved_target);
            self.set_target_app(Some(resolved_target.clone()));

            let suffix = if notes.is_empty() {
                String::new()
            } else {
                format!(" — {}", notes.join(" ; "))
            };
            return Ok(format!(
                "Disposition côte à côte appliquée sur Écran {} : '{resolved_target}' à gauche, '{right_app}' à droite{suffix}.",
                mon.index
            ));
        }

        if action == "minimize" {
            let safe = resolved_target.replace('"', "\\\"");
            let script = format!(
                "tell application \"System Events\" to tell process \"{safe}\" to set value of attribute \"AXMinimized\" of window 1 to true"
            );
            let _ = Command::new("osascript").args(["-e", &script]).output();
            return Ok(format!("Fenêtre '{resolved_target}' réduite dans le Dock."));
        }

        if action == "fullscreen" {
            Self::activate_macos_app(&resolved_target);
            thread::sleep(Duration::from_millis(180));
            self.set_target_app(Some(resolved_target.clone()));
            self.press_hotkey(&["ctrl".to_string(), "command".to_string(), "f".to_string()])?;
            return Ok(format!("Plein écran basculé sur '{resolved_target}'."));
        }

        if action == "move_to_desktop" {
            let dir_key = if direction == "prev" || direction == "left" {
                "left"
            } else {
                "right"
            };
            if direction == "new" {
                let _ = self.manage_desktop("create", None);
                thread::sleep(Duration::from_millis(350));
                let _ = self.press_hotkey(&["ctrl".to_string(), "left".to_string()]);
                thread::sleep(Duration::from_millis(380));
            }
            Self::activate_macos_app(&resolved_target);
            thread::sleep(Duration::from_millis(240));
            let bounds = self
                .macos_window_bounds(&resolved_target)
                .ok_or_else(|| format!("Fenêtre de '{resolved_target}' introuvable."))?;
            let grab_x = bounds.x + bounds.w * 0.50;
            let grab_y = bounds.y + 13.0;
            self.show_cursor(grab_x, grab_y, &format!("Space → {resolved_target}"), None);
            thread::sleep(Duration::from_millis(self.glide_wait_ms(260)));
            macos_cg::carry_window_to_space(grab_x, grab_y, dir_key)?;
            self.set_target_app(Some(resolved_target.clone()));
            return Ok(format!(
                "Fenêtre '{resolved_target}' déplacée vers le Space ({direction})."
            ));
        }

        // Tile / snap / move_to_screen
        let mon = self.resolve_target_monitor(screen_idx)?;
        let usable = self.macos_usable_screen_rect(&mon);
        let layout_key = if action == "move_to_screen" { "center" } else { action };
        let rect = compute_window_layout_rect(
            usable.x,
            usable.y,
            usable.w,
            usable.h,
            layout_key,
            0.0,
            0.0,
        )
        .ok_or_else(|| {
            format!("Action manage_window inconnue : '{action}'. Valides : list, focus, left, right, top, bottom, top_left, top_right, bottom_left, bottom_right, center, maximize, minimize, fullscreen, side_by_side, move_to_screen, move_to_desktop.")
        })?;

        if self.macos_window_bounds(&resolved_target).is_none() {
            let _ = self.launch_app(&resolved_target);
            thread::sleep(Duration::from_millis(350));
        }
        Self::activate_macos_app(&resolved_target);
        thread::sleep(Duration::from_millis(120));

        let policy = classify_app_window_placement(&resolved_target);
        if policy == WindowPlacementPolicy::FixedUtility && is_resize_window_layout(layout_key) {
            let cur = self.macos_window_bounds(&resolved_target);
            let (nw, nh) = cur.as_ref().map(|b| (b.w, b.h)).unwrap_or((360.0, 480.0));
            let (px, py) = compute_natural_anchor_position(&usable, (nw, nh), layout_key, 0.0, 0.0);
            self.show_cursor(px + nw / 2.0, py + 24.0, &format!("Position · {resolved_target}"), None);
            self.set_macos_window_position_only(&resolved_target, px, py)?;
            self.set_target_app(Some(resolved_target.clone()));
            return Ok(format!(
                "Fenêtre utilitaire à taille fixe '{resolved_target}' repositionnée ({action}) sur Écran {} — taille naturelle conservée ({nw:.0}×{nh:.0}).",
                mon.index
            ));
        }

        let should_upgrade_large = policy == WindowPlacementPolicy::PreferLarge
            && is_quarter_window_layout(layout_key)
            && (rect.w < 780.0 || rect.h < 500.0);
        let effective_rect = if should_upgrade_large {
            // Keep creative/DAW/IDE apps usable instead of squeezing them into tiny quadrants
            compute_window_layout_rect(
                usable.x,
                usable.y,
                usable.w,
                usable.h,
                "maximize",
                0.0,
                0.0,
            )
            .unwrap_or(rect)
        } else {
            rect
        };
        let upgraded_note = if should_upgrade_large {
            " (agrandie au lieu d'un petit quart d'écran car cette app créative/IDE nécessite de l'espace)"
        } else {
            ""
        };

        let cx = effective_rect.x + effective_rect.w / 2.0;
        let cy = effective_rect.y + 32.0;
        self.show_cursor(cx, cy, &format!("Fenêtre · {resolved_target} → {action}"), Some(effective_rect.clone()));
        let outcome = self.set_macos_window_bounds(&resolved_target, &effective_rect)?;
        self.set_target_app(Some(resolved_target.clone()));
        let outcome_note = format_bounds_outcome_note(outcome, effective_rect.w, effective_rect.h);
        Ok(format!(
            "Fenêtre '{resolved_target}' placée ({action}) sur Écran {} ({:.0}×{:.0}){upgraded_note}{outcome_note}.",
            mon.index, effective_rect.w, effective_rect.h
        ))
    }

    #[cfg(target_os = "windows")]
    fn resolve_windows_target_window(
        &mut self,
        title_hint: Option<&str>,
    ) -> Option<(isize, UiRect)> {
        use noname_os_adapter::OsAdapter;
        let wins = self.win_adapter.list_windows().ok()?;
        let found = if let Some(hint) = title_hint.map(str::trim).filter(|s| !s.is_empty()) {
            wins.into_iter().find(|w| {
                noname_os_adapter::windows::window_title_matches_app(&w.title, hint)
            })
        } else {
            wins.into_iter().find(|w| w.is_foreground)
        }?;
        let hwnd = parse_win_hwnd_id(&found.id)?;
        let rect = UiRect {
            x: found.bounds.x as f64,
            y: found.bounds.y as f64,
            w: found.bounds.w as f64,
            h: found.bounds.h as f64,
        };
        Some((hwnd, rect))
    }

    #[cfg(target_os = "windows")]
    fn set_windows_window_bounds(
        &self,
        title_hint: Option<&str>,
        hwnd_override: Option<isize>,
        rect: &UiRect,
        position_only: bool,
    ) -> Result<WindowBoundsOutcome, String> {
        let hint = title_hint.unwrap_or("");
        let hwnd_str = hwnd_override.unwrap_or(0).to_string();
        let x = rect.x.round() as i32;
        let y = rect.y.round() as i32;
        let w = rect.w.round().max(320.0) as i32;
        let h = rect.h.round().max(240.0) as i32;
        let ps = r#"
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class CluserWin {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int nWidth, int nHeight, bool bRepaint);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hAfter, int X, int Y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hWnd, int nIndex);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@
[CluserWin]::SetProcessDPIAware() | Out-Null
$target = [IntPtr]::Zero
if ($env:CLUSER_HWND -and $env:CLUSER_HWND -ne "0") {
  try { $target = [IntPtr][Int64]$env:CLUSER_HWND } catch {}
}
$hint = $env:CLUSER_WIN_HINT
if ($target -eq [IntPtr]::Zero -and $hint -and $hint.Length -gt 0) {
  $p = Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and ($_.ProcessName -like "*$hint*" -or $_.MainWindowTitle -like "*$hint*") } | Select-Object -First 1
  if ($p) { $target = $p.MainWindowHandle }
}
if ($target -eq [IntPtr]::Zero) { $target = [CluserWin]::GetForegroundWindow() }
if ($target -eq [IntPtr]::Zero) { exit 2 }
[CluserWin]::ShowWindow($target, 9) | Out-Null
$style = [CluserWin]::GetWindowLong($target, -16)
$canResize = (($style -band 0x00040000) -ne 0) -and ($env:CLUSER_POS_ONLY -ne "1")
if (-not $canResize) {
  [CluserWin]::SetWindowPos($target, [IntPtr]::Zero, [int]$env:CLUSER_X, [int]$env:CLUSER_Y, 0, 0, 0x0005) | Out-Null
  [CluserWin]::SetForegroundWindow($target) | Out-Null
  Write-Output "POSITION_ONLY"
} else {
  [CluserWin]::MoveWindow($target, [int]$env:CLUSER_X, [int]$env:CLUSER_Y, [int]$env:CLUSER_W, [int]$env:CLUSER_H, $true) | Out-Null
  [CluserWin]::SetForegroundWindow($target) | Out-Null
  $r = New-Object CluserWin+RECT
  [CluserWin]::GetWindowRect($target, [ref]$r) | Out-Null
  $aw = $r.Right - $r.Left
  $ah = $r.Bottom - $r.Top
  Write-Output "RESIZED:$aw,$ah"
}
"#;
        let out = silent_windows_command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", ps])
            .env("CLUSER_HWND", hwnd_str)
            .env("CLUSER_WIN_HINT", hint)
            .env("CLUSER_X", x.to_string())
            .env("CLUSER_Y", y.to_string())
            .env("CLUSER_W", w.to_string())
            .env("CLUSER_H", h.to_string())
            .env("CLUSER_POS_ONLY", if position_only { "1" } else { "0" })
            .output()
            .map_err(|e| format!("Windows MoveWindow failed: {e}"))?;
        if !out.status.success() {
            return Err("Impossible de trouver ou déplacer la fenêtre Windows cible.".into());
        }
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if stdout.contains("POSITION_ONLY") {
            return Ok(WindowBoundsOutcome::PositionOnly);
        }
        if let Some(dims) = stdout.lines().find_map(|l| l.trim().strip_prefix("RESIZED:")) {
            let parts: Vec<i32> = dims
                .split(',')
                .filter_map(|s| s.trim().parse::<i32>().ok())
                .collect();
            if parts.len() == 2 && (parts[0] > w + 24 || parts[1] > h + 24) {
                return Ok(WindowBoundsOutcome::Clamped {
                    actual_w: parts[0],
                    actual_h: parts[1],
                });
            }
        }
        Ok(WindowBoundsOutcome::Resized)
    }

#[cfg(target_os = "windows")]
fn format_windows_list_deduped(wins: &[noname_os_adapter::WindowInfo]) -> String {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut lines: Vec<String> = Vec::new();
    for w in wins {
        let title = w.title.trim();
        let low = title.to_lowercase();
        if low.is_empty()
            || matches!(
                low.as_str(),
                "program manager"
                    | "expérience d'entrée windows"
                    | "expérience d’entrée windows"
                    | "windows input experience"
                    | "microsoft text input application"
            )
        {
            continue;
        }
        let key = format!(
            "{low}|{}x{}@{},{}",
            w.bounds.w, w.bounds.h, w.bounds.x, w.bounds.y
        );
        if !seen.insert(key) || !seen.insert(format!("title:{low}")) {
            continue;
        }
        lines.push(format!(
            "{} ({},{} {}x{})",
            title, w.bounds.x, w.bounds.y, w.bounds.w, w.bounds.h
        ));
        if lines.len() >= 20 {
            break;
        }
    }
    format!("FENÊTRES OUVERTES :\n{}", lines.join("\n"))
}

    #[cfg(target_os = "windows")]
    fn manage_window_native(
        &mut self,
        action: &str,
        app_name: Option<&str>,
        second_app: Option<&str>,
        screen_idx: Option<usize>,
        direction: &str,
    ) -> Result<String, String> {
        use noname_os_adapter::OsAdapter;
        if action == "list" {
            let wins = self.win_adapter.list_windows()?;
            return Ok(Self::format_windows_list_deduped(&wins));
        }
        if action == "focus" {
            let target = app_name.ok_or_else(|| "Paramètre manquant : app".to_string())?;
            return self.launch_app(target);
        }
        if action == "minimize" {
            let hint = app_name.unwrap_or("");
            let hwnd_str = self
                .resolve_windows_target_window(app_name)
                .map(|(h, _)| h)
                .unwrap_or(0)
                .to_string();
            let ps = r#"
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class CW { [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c); }'
$h = [IntPtr]::Zero
if ($env:CLUSER_HWND -and $env:CLUSER_HWND -ne "0") {
  try { $h = [IntPtr][Int64]$env:CLUSER_HWND } catch {}
}
if ($h -eq [IntPtr]::Zero -and $env:CLUSER_WIN_HINT) {
  $p = Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and ($_.ProcessName -like "*$($env:CLUSER_WIN_HINT)*" -or $_.MainWindowTitle -like "*$($env:CLUSER_WIN_HINT)*") } | Select-Object -First 1
  if ($p) { $h = $p.MainWindowHandle }
}
if ($h -eq [IntPtr]::Zero) { $h = [CW]::GetForegroundWindow() }
[CW]::ShowWindow($h, 6) | Out-Null
"#;
            let _ = silent_windows_command("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", ps])
                .env("CLUSER_HWND", hwnd_str)
                .env("CLUSER_WIN_HINT", hint)
                .output();
            return Ok(format!("Fenêtre réduite ({hint})."));
        }
        if action == "fullscreen" {
            if let Some(target) = app_name {
                let _ = self.launch_app(target);
            }
            self.press_hotkey(&["f11".to_string()])?;
            return Ok("Plein écran basculé (F11).".into());
        }
        if action == "move_to_desktop" {
            if direction == "new" {
                let _ = self.manage_desktop("create", None);
                return Ok("Nouveau bureau virtuel Windows créé.".into());
            }
            let _ = self.manage_desktop("switch", Some(direction));
            return Ok(format!("Basculement de bureau Windows ({direction})."));
        }

        let mon = self.resolve_target_monitor(screen_idx)?;
        let scale = mon.scale_factor.max(1.0);
        let px_x = mon.x as f64 * scale;
        let px_y = mon.y as f64 * scale;
        let px_w = mon.width as f64 * scale;
        let px_h = mon.height as f64 * scale;
        let screen_rect = UiRect {
            x: px_x,
            y: px_y,
            w: px_w,
            h: px_h,
        };

        if action == "side_by_side" {
            let left_app = app_name.ok_or_else(|| "Paramètre manquant : app".to_string())?;
            let right_app = second_app.ok_or_else(|| "Paramètre manquant : second_app".to_string())?;
            let mut left_rect = compute_window_layout_rect(px_x, px_y, px_w, px_h, "left", 0.0, 48.0 * scale)
                .ok_or_else(|| "Layout left invalide".to_string())?;
            let mut right_rect = compute_window_layout_rect(px_x, px_y, px_w, px_h, "right", 0.0, 48.0 * scale)
                .ok_or_else(|| "Layout right invalide".to_string())?;
            let left_pos_only = classify_app_window_placement(left_app) == WindowPlacementPolicy::FixedUtility;
            let right_pos_only = classify_app_window_placement(right_app) == WindowPlacementPolicy::FixedUtility;
            let mut notes = Vec::new();

            let _ = self.launch_app(left_app);
            thread::sleep(Duration::from_millis(380));
            let left_resolved = self.resolve_windows_target_window(Some(left_app));
            let left_hwnd = left_resolved.as_ref().map(|(h, _)| *h);
            if left_pos_only {
                let nat_size = left_resolved
                    .as_ref()
                    .map(|(_, r)| (r.w.max(280.0), r.h.max(320.0)))
                    .unwrap_or((360.0 * scale, 520.0 * scale));
                let (px, py) = compute_natural_anchor_position(&screen_rect, nat_size, "left", 0.0, 48.0 * scale);
                left_rect = UiRect { x: px, y: py, w: nat_size.0, h: nat_size.1 };
            }
            self.show_cursor(
                (left_rect.x + left_rect.w / 2.0) / scale,
                (left_rect.y + 24.0 * scale) / scale,
                &format!("Fenêtre · {left_app} → gauche"),
                Some(UiRect {
                    x: left_rect.x / scale,
                    y: left_rect.y / scale,
                    w: left_rect.w / scale,
                    h: left_rect.h / scale,
                }),
            );
            let lo = self.set_windows_window_bounds(Some(left_app), left_hwnd, &left_rect, left_pos_only)?;
            let ln = format_bounds_outcome_note(lo, left_rect.w, left_rect.h);
            if !ln.is_empty() {
                notes.push(format!("'{left_app}'{ln}"));
            }

            let _ = self.launch_app(right_app);
            thread::sleep(Duration::from_millis(380));
            let right_resolved = self.resolve_windows_target_window(Some(right_app));
            let right_hwnd = right_resolved.as_ref().map(|(h, _)| *h);
            if right_pos_only {
                let nat_size = right_resolved
                    .as_ref()
                    .map(|(_, r)| (r.w.max(280.0), r.h.max(320.0)))
                    .unwrap_or((360.0 * scale, 520.0 * scale));
                let (px, py) = compute_natural_anchor_position(&screen_rect, nat_size, "right", 0.0, 48.0 * scale);
                right_rect = UiRect { x: px, y: py, w: nat_size.0, h: nat_size.1 };
            }
            self.show_cursor(
                (right_rect.x + right_rect.w / 2.0) / scale,
                (right_rect.y + 24.0 * scale) / scale,
                &format!("Fenêtre · {right_app} → droite"),
                Some(UiRect {
                    x: right_rect.x / scale,
                    y: right_rect.y / scale,
                    w: right_rect.w / scale,
                    h: right_rect.h / scale,
                }),
            );
            let ro = self.set_windows_window_bounds(Some(right_app), right_hwnd, &right_rect, right_pos_only)?;
            let rn = format_bounds_outcome_note(ro, right_rect.w, right_rect.h);
            if !rn.is_empty() {
                notes.push(format!("'{right_app}'{rn}"));
            }
            let suffix = if notes.is_empty() {
                String::new()
            } else {
                format!(" — {}", notes.join(" ; "))
            };
            return Ok(format!(
                "Disposition côte à côte appliquée sur Écran {} : '{left_app}' à gauche, '{right_app}' à droite{suffix}.",
                mon.index
            ));
        }

        let layout_key = if action == "move_to_screen" { "center" } else { action };
        let rect = compute_window_layout_rect(px_x, px_y, px_w, px_h, layout_key, 0.0, 48.0 * scale)
            .ok_or_else(|| format!("Action manage_window inconnue : '{action}'"))?;
        if let Some(target) = app_name {
            let _ = self.launch_app(target);
            thread::sleep(Duration::from_millis(320));
        }
        let resolved = self.resolve_windows_target_window(app_name);
        let hwnd_override = resolved.as_ref().map(|(h, _)| *h);
        let policy = app_name
            .map(classify_app_window_placement)
            .unwrap_or(WindowPlacementPolicy::Tileable);
        let pos_only = policy == WindowPlacementPolicy::FixedUtility && is_resize_window_layout(layout_key);
        let should_upgrade_large = policy == WindowPlacementPolicy::PreferLarge
            && is_quarter_window_layout(layout_key)
            && (rect.w < 780.0 * scale || rect.h < 500.0 * scale);
        let effective_rect = if pos_only {
            let nat_size = resolved
                .as_ref()
                .map(|(_, r)| (r.w.max(280.0), r.h.max(320.0)))
                .unwrap_or((360.0 * scale, 520.0 * scale));
            let (px, py) = compute_natural_anchor_position(&screen_rect, nat_size, layout_key, 0.0, 48.0 * scale);
            UiRect { x: px, y: py, w: nat_size.0, h: nat_size.1 }
        } else if should_upgrade_large {
            compute_window_layout_rect(px_x, px_y, px_w, px_h, "maximize", 0.0, 48.0 * scale)
                .unwrap_or(rect)
        } else {
            rect
        };
        let label_app = app_name.unwrap_or("fenêtre");
        self.show_cursor(
            (effective_rect.x + effective_rect.w / 2.0) / scale,
            (effective_rect.y + 24.0 * scale) / scale,
            &format!("Fenêtre · {label_app} → {action}"),
            Some(UiRect {
                x: effective_rect.x / scale,
                y: effective_rect.y / scale,
                w: effective_rect.w / scale,
                h: effective_rect.h / scale,
            }),
        );
        let outcome = self.set_windows_window_bounds(app_name, hwnd_override, &effective_rect, pos_only)?;
        let note = format_bounds_outcome_note(outcome, effective_rect.w, effective_rect.h);
        Ok(format!(
            "Fenêtre placée ({action}) sur Écran {} ({:.0}×{:.0} px){note}.",
            mon.index, effective_rect.w, effective_rect.h
        ))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn manage_window_native(
        &mut self,
        _action: &str,
        _app_name: Option<&str>,
        _second_app: Option<&str>,
        _screen_idx: Option<usize>,
        _direction: &str,
    ) -> Result<String, String> {
        Err("manage_window non supporté sur cet OS".into())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn manage_desktop(&mut self, _action: &str, _desktop_id: Option<&str>) -> Result<String, String> {
        Err("manage_desktop non supporté sur cet OS".into())
    }

    #[cfg(target_os = "windows")]
    fn launch_app(&mut self, app_name: &str) -> Result<String, String> {
        use noname_os_adapter::{MouseButton, OsAdapter};

        // 1) Éviter le toggle-minimize de la barre des tâches si l'app est déjà au premier plan
        if let Ok(wins) = self.win_adapter.list_windows() {
            if let Some(fg) = wins.into_iter().find(|w| w.is_foreground) {
                if noname_os_adapter::windows::window_title_matches_app(&fg.title, app_name) {
                    let (ax, ay) = self.active_window_anchor(0.50, 0.30, 520.0, 240.0);
                    self.show_cursor(ax, ay, &format!("Actif · {app_name}"), None);
                    return Ok(format!(
                        "Application '{app_name}' déjà active au premier plan."
                    ));
                }
            }
        }

        // 2) Parité Dock macOS : glisser le curseur 120 fps sur l'icône de la barre des tâches Windows
        if let Some((tb_label, bounds)) = self.win_adapter.find_taskbar_icon(app_name) {
            let phys_x = bounds.x as f64 + bounds.w as f64 / 2.0;
            let phys_y = bounds.y as f64 + bounds.h as f64 / 2.0;
            let scale = self.overlay_scale_factor();
            let log_x = phys_x / scale;
            let log_y = phys_y / scale;
            let log_bounds = UiRect {
                x: bounds.x as f64 / scale,
                y: bounds.y as f64 / scale,
                w: bounds.w as f64 / scale,
                h: bounds.h as f64 / scale,
            };
            if self.ensure_monitor_allowed(log_x, log_y).is_ok() {
                self.show_cursor(
                    log_x,
                    log_y,
                    &format!("Taskbar · {tb_label}"),
                    Some(log_bounds),
                );
                thread::sleep(Duration::from_millis(self.glide_wait_ms(340)));
                if self.is_stopped() {
                    return Err("Emergency stop".into());
                }
                self.pulse_click(log_x, log_y, "left", false);
                if self
                    .win_adapter
                    .click_point(phys_x.round() as i32, phys_y.round() as i32, MouseButton::Left, false)
                    .is_ok()
                {
                    thread::sleep(Duration::from_millis(420));
                    return Ok(format!(
                        "Application '{tb_label}' activée depuis la barre des tâches Windows."
                    ));
                }
            }
        }

        // 3) Fallback : lanceur universel Windows (chemins connus + raccourcis .lnk Menu Démarrer)
        let (ax, ay) = self.active_window_anchor(0.48, 0.30, 520.0, 240.0);
        self.show_cursor(ax, ay, &format!("Ouverture · {app_name}"), None);
        self.win_adapter.launch_app(app_name, &[])?;
        thread::sleep(Duration::from_millis(320));
        let (ax2, ay2) = self.active_window_anchor(0.48, 0.30, 520.0, 240.0);
        self.show_cursor(ax2, ay2, &format!("Actif · {app_name}"), None);
        Ok(format!("Application '{app_name}' ouverte sur Windows."))
    }

    #[cfg(target_os = "windows")]
    fn close_app(&mut self, app_name: &str) -> Result<String, String> {
        let exe = resolve_windows_close_exe(app_name)?;
        self.show_cursor(420.0, 220.0, &format!("Fermeture · {exe}"), None);
        let output = silent_windows_command("taskkill")
            .args(["/IM", &exe])
            .output()
            .map_err(|e| format!("Impossible de fermer {exe} : {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("Impossible de fermer '{exe}' : {err}"));
        }
        Ok(format!("Application '{exe}' fermée proprement."))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn launch_app(&mut self, app_name: &str) -> Result<String, String> {
        Err(format!("launch_app('{app_name}') non supporté sur cet OS"))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn close_app(&mut self, app_name: &str) -> Result<String, String> {
        Err(format!("close_app('{app_name}') non supporté sur cet OS"))
    }

    fn open_search(&mut self, site: &str, query: &str, browser: Option<&str>) -> Result<String, String> {
        let trimmed_query = query.trim();
        match resolve_open_search_target(site, trimmed_query) {
            SearchTarget::Spotify { uri, web_fallback } => {
                self.prefer_browser_dom = false;
                self.nodes_invalidated = true;
                #[cfg(target_os = "macos")]
                {
                    let spotify_installed = std::path::Path::new("/Applications/Spotify.app").exists();
                    if spotify_installed {
                        let _ = std::process::Command::new("open").arg(&uri).output();
                        thread::sleep(Duration::from_millis(850));
                        Self::activate_macos_app("Spotify");
                        self.set_target_app(Some("Spotify".to_string()));
                        return Ok(format!(
                            "Application Spotify ouverte sur la recherche « {trimmed_query} ». ATTENTION : aucune musique n'est encore lancée — appelle get_ui_tree(filter=\"{trimmed_query}\") ou inspect_screen(scope=\"window\") pour cliquer sur un résultat / bouton Lire avant d'affirmer que la musique joue."
                        ));
                    }
                    let _ = uri;
                    let res = self.open_url(&web_fallback, browser)?;
                    Ok(format!(
                        "Spotify Web ouvert sur la recherche « {trimmed_query} » ({res}). Clique sur un résultat pour lancer la lecture."
                    ))
                }
                #[cfg(target_os = "windows")]
                {
                    let spotify_installed = std::env::var_os("APPDATA")
                        .map(|d| std::path::PathBuf::from(d).join(r"Spotify\Spotify.exe").is_file())
                        .unwrap_or(false)
                        || std::env::var_os("LOCALAPPDATA")
                            .map(|d| {
                                std::path::PathBuf::from(d)
                                    .join(r"Microsoft\WindowsApps\Spotify.exe")
                                    .is_file()
                            })
                            .unwrap_or(false)
                        || silent_windows_command("reg")
                            .args(["query", r"HKCU\Software\Classes\spotify"])
                            .status()
                            .is_ok_and(|s| s.success());
                    if spotify_installed
                        && silent_windows_command("explorer")
                            .arg(&uri)
                            .spawn()
                            .is_ok()
                    {
                        thread::sleep(Duration::from_millis(900));
                        self.set_target_app(Some("Spotify".to_string()));
                        return Ok(format!(
                            "Spotify ouvert sur la recherche « {trimmed_query} ». ATTENTION : aucune musique n'est encore lancée — appelle get_ui_tree ou inspect_screen pour cliquer sur Lire avant d'affirmer que la musique joue."
                        ));
                    }
                    let res = self.open_url(&web_fallback, browser)?;
                    Ok(format!(
                        "Spotify Web ouvert sur la recherche « {trimmed_query} » ({res})."
                    ))
                }
                #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                {
                    let _ = uri;
                    self.open_url(&web_fallback, browser)
                }
            }
            SearchTarget::AppleMusic => {
                self.prefer_browser_dom = false;
                self.nodes_invalidated = true;
                let launched = self.launch_app("Music")?;
                Ok(format!(
                    "{launched} — Apple Music ouvert (pas une recherche Google). Utilise l'onglet Rechercher dans Apple Music puis saisis « {trimmed_query} » et clique sur Lire."
                ))
            }
            SearchTarget::Web { url, fallback_from } => {
                let res = self.open_url(&url, browser)?;
                if let Some(unknown) = fallback_from {
                    Ok(format!(
                        "⚠️ Site « {unknown} » non géré nativement par open_search : recherche ouverte sur Google à la place ({res}). Ne prétends PAS que l'application ou le site « {unknown} » a été ouvert — utilise launch_app si c'est une app native !"
                    ))
                } else {
                    Ok(res)
                }
            }
        }
    }

    fn open_url(&mut self, url: &str, browser: Option<&str>) -> Result<String, String> {
        let safe_url = validate_navigable_http_url(url)?;

        let target_label = browser.unwrap_or("Navigateur");
        self.show_cursor(480.0, 180.0, &format!("URL · {target_label}"), None);

        // Niveau 1 (cross-platform) : si l'extension Browser Bridge est connectée et aucun navigateur
        // différent n'est forcé, on navigue dans le MÊME onglet actif (0 onglet dupliqué).
        self.set_target_app(None);
        if self.browser.is_connected() && browser.is_none() {
            if let Ok(res) = self.browser.call("navigate", json!({ "url": safe_url })) {
                self.bring_browser_to_front();
                thread::sleep(Duration::from_millis(1150));
                let msg = res
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("Navigation effectuée dans l'onglet actif");
                return Ok(msg.to_string());
            }
        }

        self.open_url_native(safe_url, browser, target_label)
    }

    #[cfg(target_os = "macos")]
    fn open_url_native(
        &mut self,
        url: &str,
        browser: Option<&str>,
        target_label: &str,
    ) -> Result<String, String> {
        use std::process::Command;

        let mut cmd = Command::new("open");
        if let Some(b) = browser.filter(|s| !s.trim().is_empty()) {
            let normalized = match b.trim().to_lowercase().as_str() {
                "chrome" | "google chrome" => "Google Chrome",
                "safari" => "Safari",
                "firefox" => "Firefox",
                "brave" => "Brave Browser",
                "arc" => "Arc",
                _ => b.trim(),
            };
            cmd.args(["-a", normalized, url]);
            self.set_target_app(Some(normalized.to_string()));
        } else {
            cmd.arg(url);
        }

        let status = cmd
            .status()
            .map_err(|e| format!("Impossible d'ouvrir l'URL : {e}"))?;
        if !status.success() {
            return Err(format!("Échec d'ouverture de {url}"));
        }
        thread::sleep(Duration::from_millis(650));
        Ok(format!("URL ouverte dans {target_label} : {url}"))
    }

    #[cfg(target_os = "windows")]
    fn open_url_native(
        &mut self,
        url: &str,
        browser: Option<&str>,
        target_label: &str,
    ) -> Result<String, String> {
        use noname_os_adapter::OsAdapter;

        if let Some(b) = browser.filter(|s| !s.trim().is_empty()) {
            let exe = match b.trim().to_lowercase().as_str() {
                "chrome" | "google chrome" => "chrome",
                "edge" | "microsoft edge" | "msedge" => "msedge",
                "firefox" => "firefox",
                "brave" => "brave",
                _ => b.trim(),
            };
            self.win_adapter.launch_app(exe, &[url.to_string()])?;
        } else {
            let status = silent_windows_command("rundll32")
                .args(["url.dll,FileProtocolHandler", url])
                .status()
                .map_err(|e| format!("Impossible d'ouvrir l'URL sur Windows : {e}"))?;
            if !status.success() {
                return Err(format!("Échec d'ouverture de {url} sur Windows"));
            }
        }
        thread::sleep(Duration::from_millis(700));
        Ok(format!("URL ouverte dans {target_label} : {url}"))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn open_url_native(
        &mut self,
        url: &str,
        _browser: Option<&str>,
        _target_label: &str,
    ) -> Result<String, String> {
        Err(format!("open_url('{url}') non supporté sur cet OS"))
    }

    fn get_ui_tree(&mut self, filter: Option<&str>) -> Result<String, String> {
        // Niveau 1 (Adaptive App Driver, cross-platform macOS + Windows) :
        // si l'extension navigateur est connectée ET qu'on pilote le navigateur (pas Word/Finder/Notepad),
        // on lit le vrai DOM en ~5 ms !
        if self.prefer_browser_dom && self.browser.is_connected() {
            if let Ok(res) = self.browser.call("snapshot", json!({ "filter": filter.unwrap_or("") })) {
                if let Some(vp) = res
                    .get("viewport_bounds")
                    .cloned()
                    .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
                {
                    self.last_viewport_bounds = Some(vp);
                }
                let title = res.get("title").and_then(Value::as_str).unwrap_or("Page web");
                let url = res.get("url").and_then(Value::as_str).unwrap_or("");
                let nodes: Vec<CachedNode> = res
                    .get("nodes")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();

                self.last_nodes = nodes.clone();
                self.last_tree_from_browser = true;

                let mut compact = format!("WEB-DOM \"{title}\" ({url})\n");
                if nodes.is_empty() {
                    compact.push_str("(0 élément DOM trouvé — essaie scroll(direction=\"down\") ou un autre filtre)\n");
                } else {
                    for n in &nodes {
                        if let Some(val) = &n.value {
                            compact.push_str(&format!("[{}] {} \"{}\" val=\"{}\"\n", n.id, n.role, n.name, val));
                        } else {
                            compact.push_str(&format!("[{}] {} \"{}\"\n", n.id, n.role, n.name));
                        }
                    }
                }
                return Ok(compact);
            }
        }

        self.last_tree_from_browser = false;
        self.get_ui_tree_native(filter)
    }

    #[cfg(target_os = "macos")]
    fn resolve_macos_perception_helper(&self) -> Option<std::path::PathBuf> {
        use std::path::PathBuf;

        let mut candidates: Vec<PathBuf> = Vec::new();

        // 1. Chemin embarqué dans le bundle .app/.dmg Tauri (production)
        if let Ok(res_dir) = self.app.path().resource_dir() {
            candidates.push(res_dir.join("noname-macos-perception"));
            candidates.push(res_dir.join("resources").join("noname-macos-perception"));
        }

        // 2. À côté de l'exécutable ou dans Contents/Resources (installateur macOS)
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("noname-macos-perception"));
                candidates.push(dir.join("../Resources/noname-macos-perception"));
                candidates.push(dir.join("../Resources/resources/noname-macos-perception"));
            }
        }

        // 3. Chemin de compilation dev (OUT_DIR via build.rs)
        if let Some(bin_path) = option_env!("NONAME_MACOS_PERCEPTION_BIN") {
            candidates.push(PathBuf::from(bin_path));
        }

        candidates.into_iter().find(|p| p.is_file())
    }

    #[cfg(target_os = "macos")]
    fn get_ui_tree_native(&mut self, filter: Option<&str>) -> Result<String, String> {
        use std::process::Command;

        // Étage 2 & 3 natifs (AXUIElement ~25-50 ms + OCR local Apple Vision auto si 0 nœud AX, ex: Discord/Electron)
        if let Some(bin_path) = self.resolve_macos_perception_helper() {
            let mut cmd = Command::new(&bin_path);
            if let Some(f) = filter.filter(|s| !s.trim().is_empty()) {
                cmd.args(["--filter", f.trim()]);
            }
            if let Ok(output) = cmd.output() {
                if output.status.success() {
                    let raw = String::from_utf8_lossy(&output.stdout);
                    if let Ok(parsed) = serde_json::from_str::<Value>(raw.trim()) {
                        let app_name = parsed.get("app").and_then(Value::as_str).unwrap_or("macOS");
                        let win_title = parsed.get("title").and_then(Value::as_str).unwrap_or("");
                        let source = parsed.get("source").and_then(Value::as_str).unwrap_or("ax");
                        let nodes: Vec<CachedNode> = parsed
                            .get("nodes")
                            .cloned()
                            .and_then(|v| serde_json::from_value(v).ok())
                            .unwrap_or_default();

                        self.last_nodes = nodes.clone();

                        let scope_tag = match source {
                            "ax-menu" => "MENU",
                            "ocr" => "OCR-LOCAL",
                            _ => "WIN",
                        };
                        let filter_tag = filter
                            .filter(|s| !s.trim().is_empty())
                            .map(|f| format!(" filter=\"{f}\""))
                            .unwrap_or_default();
                        let mut compact = format!("{scope_tag} \"{app_name} — {win_title}\"{filter_tag}\n");
                        if nodes.is_empty() {
                            compact.push_str("(0 élément trouvé — essaie scroll(direction=\"down\") ou un autre filtre)\n");
                        } else {
                            for n in &nodes {
                                if let Some(val) = &n.value {
                                    compact.push_str(&format!("[{}] {} \"{}\" val=\"{}\"\n", n.id, n.role, n.name, val));
                                } else {
                                    compact.push_str(&format!("[{}] {} \"{}\"\n", n.id, n.role, n.name));
                                }
                            }
                        }
                        return Ok(compact);
                    }
                }
            }
        }

        let jxa = r#"
ObjC.import("stdlib");
const rawFilter = $.getenv("NONAME_UI_FILTER");
const filterStr = rawFilter ? ObjC.unwrap(rawFilter).trim().toLowerCase() : "";

const se = Application("System Events");
const procs = se.applicationProcesses.whose({ frontmost: true });
if (procs.length === 0) {
  JSON.stringify({ app: "", title: "", web: false, nodes: [] });
} else {
  const proc = procs[0];
  const appName = proc.name();
  let winTitle = "";
  let winX = 0, winY = 0, winW = 1600, winH = 1000;
  let usedWebArea = false;
  const nodes = [];
  const maxNodes = filterStr ? 28 : 55;
  let staticTextCount = 0;
  const keepRoles = new Set([
    "AXButton", "AXTextField", "AXSearchField", "AXTextArea",
    "AXPopUpButton", "AXCheckBox", "AXRadioButton", "AXTabButton",
    "AXMenuButton", "AXMenuItem", "AXLink", "AXComboBox", "AXHeading", "AXStaticText"
  ]);

  function shortRole(r) {
    if (r === "AXButton" || r === "AXMenuButton" || r === "AXPopUpButton") return "btn";
    if (r === "AXMenuItem") return "menu";
    if (r === "AXTextField" || r === "AXSearchField" || r === "AXComboBox") return "input";
    if (r === "AXTextArea") return "edit";
    if (r === "AXCheckBox") return "chk";
    if (r === "AXRadioButton") return "radio";
    if (r === "AXTabButton") return "tab";
    if (r === "AXLink" || r === "AXHeading") return "link";
    if (r === "AXStaticText") return "text";
    return "other";
  }

  function findWebArea(el, depth) {
    if (depth > 10) return null;
    let role = "";
    try { role = el.role(); } catch (e) { return null; }
    if (role === "AXWebArea") return el;
    let children = [];
    try { children = el.uiElements(); } catch (e) { return null; }
    for (let i = 0; i < children.length; i++) {
      const found = findWebArea(children[i], depth + 1);
      if (found) return found;
    }
    return null;
  }

  function readLabel(el) {
    let label = "";
    try { label = el.title() || ""; } catch (e) {}
    if (!label) { try { label = el.description() || ""; } catch (e) {} }
    if (!label) { try { label = el.help() || ""; } catch (e) {} }
    if (!label) {
      try {
        const v = el.value();
        if (typeof v === "string") label = v;
      } catch (e) {}
    }
    return String(label).replace(/\s+/g, " ").trim();
  }

  function walk(el, depth) {
    if (depth > 22 || nodes.length >= maxNodes) return;
    let role = "";
    try { role = el.role(); } catch (e) { return; }

    if (keepRoles.has(role)) {
      try {
        const pos = el.position();
        const sz = el.size();
        if (sz[0] > 4 && sz[1] > 4) {
          const label = readLabel(el);
          const inViewport =
            pos[0] + sz[0] > winX &&
            pos[0] < winX + winW &&
            pos[1] + sz[1] > winY + 70 &&
            pos[1] < winY + winH;

          const matchesFilter = !filterStr || label.toLowerCase().includes(filterStr);
          const textAllowed = role !== "AXStaticText" || filterStr || (label.length >= 1 && staticTextCount < 14);

          if (matchesFilter && textAllowed && (inViewport || filterStr)) {
            if (role === "AXStaticText") staticTextCount++;
            let val = null;
            if (role === "AXTextField" || role === "AXSearchField" || role === "AXTextArea") {
              try {
                const v = el.value();
                if (typeof v === "string") val = v.slice(0, 100);
              } catch (e) {}
            }
            if (label || val !== null || role === "AXTextField" || role === "AXSearchField") {
              nodes.push({
                id: nodes.length + 1,
                role: shortRole(role),
                name: (label + (inViewport ? "" : " (offscreen)")).slice(0, 72),
                value: val,
                bounds: { x: pos[0], y: pos[1], w: sz[0], h: sz[1] }
              });
            }
          }
        }
      } catch (e) {}
    }

    let children = [];
    try { children = el.uiElements(); } catch (e) { return; }
    for (let i = 0; i < children.length && nodes.length < maxNodes; i++) {
      walk(children[i], depth + 1);
    }
  }

  try {
    // 1) Si un menu contextuel (clic droit) est ouvert, le lire en priorité absolue !
    let foundContextMenu = false;
    try {
      const topMenus = proc.menus();
      for (let m = 0; m < topMenus.length; m++) {
        const before = nodes.length;
        walk(topMenus[m], 0);
        if (nodes.length > before) foundContextMenu = true;
      }
    } catch (e) {}

    const wins = proc.windows();
    if (wins.length > 0) {
      const win = wins[0];
      try { winTitle = win.name() || ""; } catch (e) {}
      try {
        const wp = win.position();
        const ws = win.size();
        winX = wp[0]; winY = wp[1]; winW = ws[0]; winH = ws[1];
      } catch (e) {}
      try {
        const winMenus = win.menus();
        for (let m = 0; m < winMenus.length; m++) {
          const before = nodes.length;
          walk(winMenus[m], 0);
          if (nodes.length > before) foundContextMenu = true;
        }
      } catch (e) {}

      if (!foundContextMenu) {
        const webArea = findWebArea(win, 0);
        if (webArea) {
          usedWebArea = true;
          walk(webArea, 0);
        } else {
          walk(win, 0);
        }
      }
    }
  } catch (e) {}
  JSON.stringify({ app: appName, title: winTitle, web: usedWebArea, nodes });
}
"#;

        let mut cmd = Command::new("osascript");
        cmd.args(["-l", "JavaScript", "-e", jxa]);
        cmd.env("NONAME_UI_FILTER", filter.unwrap_or(""));

        let output = cmd
            .output()
            .map_err(|e| format!("Impossible de lire l'arbre UI macOS: {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Accès Accessibilité macOS requis (Réglages Système → Confidentialité et sécurité → Accessibilité). Détail: {}",
                err.trim()
            ));
        }

        let raw = String::from_utf8_lossy(&output.stdout);
        let parsed: Value = serde_json::from_str(raw.trim())
            .map_err(|e| format!("Arbre UI invalide: {e}"))?;

        let app_name = parsed.get("app").and_then(Value::as_str).unwrap_or("macOS");
        let win_title = parsed.get("title").and_then(Value::as_str).unwrap_or("");
        let is_web = parsed.get("web").and_then(Value::as_bool).unwrap_or(false);
        let nodes: Vec<CachedNode> = parsed
            .get("nodes")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        self.last_nodes = nodes.clone();

        let scope_tag = if is_web { "WEB" } else { "WIN" };
        let filter_tag = filter
            .filter(|s| !s.trim().is_empty())
            .map(|f| format!(" filter=\"{f}\""))
            .unwrap_or_default();
        let mut compact = format!("{scope_tag} \"{app_name} — {win_title}\"{filter_tag}\n");
        if nodes.is_empty() {
            compact.push_str("(0 élément trouvé — essaie scroll(direction=\"down\") ou un autre filtre)\n");
        } else {
            for n in &nodes {
                if let Some(val) = &n.value {
                    compact.push_str(&format!("[{}] {} \"{}\" val=\"{}\"\n", n.id, n.role, n.name, val));
                } else {
                    compact.push_str(&format!("[{}] {} \"{}\"\n", n.id, n.role, n.name));
                }
            }
        }
        Ok(compact)
    }

    #[cfg(target_os = "windows")]
    fn get_ui_tree_native(&mut self, filter: Option<&str>) -> Result<String, String> {
        use noname_os_adapter::OsAdapter;
        use noname_protocol::{format_compact, stabilize_ids, UiSnapshot};

        let mut snap = self.win_adapter.snapshot_active_window(8)?;
        if let Some(prev) = &self.last_win_snapshot {
            stabilize_ids(prev, &mut snap);
        }

        self.last_nodes = snap
            .nodes
            .iter()
            .map(|n| CachedNode {
                id: n.id,
                role: n.role.as_short().to_string(),
                name: n.name.clone(),
                value: n.value.clone(),
                bounds: UiRect {
                    x: n.bounds.x as f64,
                    y: n.bounds.y as f64,
                    w: n.bounds.w as f64,
                    h: n.bounds.h as f64,
                },
            })
            .collect();

        let trimmed_filter = filter.map(str::trim).filter(|s| !s.is_empty());
        let rendered = if let Some(q) = trimmed_filter {
            let ql = q.to_lowercase();
            let filtered = UiSnapshot {
                window_id: snap.window_id.clone(),
                window_title: snap.window_title.clone(),
                bounds: snap.bounds,
                nodes: snap
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.focused
                            || n.name.to_lowercase().contains(&ql)
                            || n.value
                                .as_deref()
                                .is_some_and(|v| v.to_lowercase().contains(&ql))
                            || n.role.as_short().contains(&ql)
                    })
                    .cloned()
                    .collect(),
            };
            format!("FILTER \"{q}\"\n{}", format_compact(&filtered))
        } else {
            format_compact(&snap)
        };

        self.last_win_snapshot = Some(snap);
        Ok(rendered)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn get_ui_tree_native(&mut self, _filter: Option<&str>) -> Result<String, String> {
        Err("get_ui_tree natif non supporté sur cet OS".into())
    }

    fn scroll(&mut self, direction: &str, amount: i32) -> Result<String, String> {
        let dir = direction.trim().to_lowercase();
        let (ax, ay) = self.active_window_anchor(0.50, 0.52, 640.0, 420.0);
        if self.last_tree_from_browser && self.browser.is_connected() {
            self.show_cursor(ax, ay, &format!("Scroll DOM · {dir}"), None);
            if self.browser.call("scroll", json!({ "direction": dir })).is_ok() {
                thread::sleep(Duration::from_millis(320));
                return Ok(format!("Défilement page web ({dir}) effectué"));
            }
        }
        self.scroll_native(&dir, amount)
    }

    #[cfg(target_os = "macos")]
    fn scroll_native(&mut self, dir: &str, amount: i32) -> Result<String, String> {
        let lines = amount.clamp(1, 20);
        let delta = if dir == "up" { lines } else { -lines };
        let (ax, ay) = self.active_window_anchor(0.50, 0.52, 640.0, 420.0);
        self.ensure_monitor_allowed(ax, ay)?;
        self.show_cursor(ax, ay, &format!("Scroll · {dir}"), None);
        macos_cg::scroll_vertical(ax, ay, delta);
        thread::sleep(Duration::from_millis(240));
        Ok(format!("Défilement {dir} ({lines} crans) effectué"))
    }

    #[cfg(target_os = "windows")]
    fn scroll_native(&mut self, dir: &str, amount: i32) -> Result<String, String> {
        use noname_os_adapter::{OsAdapter, ScrollDirection};

        let scroll_dir = match dir {
            "up" => ScrollDirection::Up,
            "left" => ScrollDirection::Left,
            "right" => ScrollDirection::Right,
            _ => ScrollDirection::Down,
        };
        let lines = amount.clamp(1, 20) as u32;
        let (ax, ay) = self.active_window_anchor(0.50, 0.52, 640.0, 420.0);
        self.ensure_monitor_allowed(ax, ay)?;
        self.show_cursor(ax, ay, &format!("Scroll · {dir}"), None);
        self.win_adapter.scroll(None, scroll_dir, lines)?;
        thread::sleep(Duration::from_millis(220));
        Ok(format!("Défilement {dir} ({lines} crans) effectué sur Windows"))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn scroll_native(&mut self, _dir: &str, _amount: i32) -> Result<String, String> {
        Err("scroll non supporté sur cet OS".into())
    }

    fn click_element(
        &mut self,
        id: Option<u32>,
        x: Option<f64>,
        y: Option<f64>,
        button: &str,
        double_click: bool,
    ) -> Result<String, String> {
        let btn = match button.trim().to_lowercase().as_str() {
            "right" => "right",
            "middle" => "middle",
            _ => "left",
        };

        // v2: Pour un clic gauche sur un élément DOM déjà lu via Browser Bridge :
        // glisser le curseur fluide EN PREMIER sur la cible, puis déclencher l'impact expressif + clic DOM en même temps !
        if btn == "left" && self.last_tree_from_browser && self.browser.is_connected() {
            if let Some(elem_id) = id {
                let cached = self.last_nodes.iter().find(|n| n.id == elem_id).cloned();
                if let Some(ref c) = cached {
                    if is_dangerous_click_label(&c.name) {
                        return Err(format!(
                            "Sécurité Cluser : clic bloqué sur l'action critique \"{}\". L'utilisateur doit la valider manuellement.",
                            c.name
                        ));
                    }
                    let cx = c.bounds.x + c.bounds.w / 2.0;
                    let cy = c.bounds.y + c.bounds.h / 2.0;
                    self.ensure_monitor_allowed(cx, cy)?;
                    if c.bounds.w > 2.0 && c.bounds.h > 2.0 {
                        self.show_cursor(
                            cx,
                            cy,
                            &format!("Clic · {}", if c.name.is_empty() { &c.role } else { &c.name }),
                            Some(c.bounds.clone()),
                        );
                        thread::sleep(Duration::from_millis(self.glide_wait_ms(330)));
                        if self.is_stopped() {
                            return Err("Arrêt d'urgence".into());
                        }
                    }
                }
                let res = self.browser.call("click", json!({ "id": elem_id }))?;
                let clicked = res.get("clicked").and_then(Value::as_str).unwrap_or("élément");
                if let Some(b) = res
                    .get("bounds")
                    .cloned()
                    .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
                {
                    let cx = b.x + b.w / 2.0;
                    let cy = b.y + b.h / 2.0;
                    if cached.is_none() {
                        self.show_cursor(cx, cy, &format!("Clic · {clicked}"), Some(b));
                        thread::sleep(Duration::from_millis(320));
                    }
                    self.pulse_click(cx, cy, "left", double_click);
                }
                thread::sleep(Duration::from_millis(240));
                return Ok(format!("Clic DOM effectué sur [{elem_id}] \"{clicked}\""));
            }
        }

        // Sinon (clic droit / milieu, élément natif, menu contextuel ou clic à coordonnées directes) :
        let node = if let Some(elem_id) = id {
            let found = self
                .last_nodes
                .iter()
                .find(|n| n.id == elem_id)
                .cloned()
                .ok_or_else(|| format!("Élément [{elem_id}] introuvable (appelle get_ui_tree d'abord)"))?;
            if is_dangerous_click_label(&found.name) {
                return Err(format!(
                    "Sécurité Cluser : clic bloqué sur l'action critique \"{}\". L'utilisateur doit la valider manuellement.",
                    found.name
                ));
            }
            found
        } else {
            let (cx, cy) = match (x, y) {
                (Some(rx), Some(ry)) => self.resolve_viewport_point(rx, ry),
                _ => self.active_window_anchor(0.5, 0.5, 640.0, 380.0),
            };
            CachedNode {
                id: 0,
                role: "point".to_string(),
                name: if btn == "right" { "Zone active".to_string() } else { "Point".to_string() },
                value: None,
                bounds: UiRect {
                    x: cx - 12.0,
                    y: cy - 12.0,
                    w: 24.0,
                    h: 24.0,
                },
            }
        };

        let target_cx = node.bounds.x + node.bounds.w / 2.0;
        let target_cy = node.bounds.y + node.bounds.h / 2.0;
        self.ensure_monitor_allowed(target_cx, target_cy)?;
        let res = self.click_node_native(&node, btn, double_click)?;

        // Après un clic droit, un menu contextuel natif OS s'ouvre : forcer le prochain get_ui_tree
        // à lire le menu natif (ex: "Actualiser", "Recharger", "Copier") plutôt que le DOM dessous !
        if btn == "right" {
            self.last_tree_from_browser = false;
            self.prefer_browser_dom = false;
            thread::sleep(Duration::from_millis(260));
        }
        Ok(res)
    }

    #[cfg(target_os = "macos")]
    fn click_node_native(
        &mut self,
        node: &CachedNode,
        button: &str,
        double_click: bool,
    ) -> Result<String, String> {
        let cx = node.bounds.x + node.bounds.w / 2.0;
        let cy = node.bounds.y + node.bounds.h / 2.0;
        let verb = match button {
            "right" => "Clic droit",
            "middle" => "Clic milieu",
            _ => "Clic",
        };

        self.ensure_target_visible_frontmost();
        self.show_cursor(
            cx,
            cy,
            &format!("{verb} · {}", if node.name.is_empty() { &node.role } else { &node.name }),
            if node.id > 0 { Some(node.bounds.clone()) } else { None },
        );
        thread::sleep(Duration::from_millis(self.glide_wait_ms(360)));
        if self.is_stopped() {
            return Err("Arrêt d'urgence".into());
        }

        self.pulse_click(cx, cy, button, double_click);
        macos_cg::click_at(cx, cy, button, double_click);
        thread::sleep(Duration::from_millis(90));

        Ok(format!(
            "{verb} effectué sur [{}] \"{}\" à ({:.0}, {:.0})",
            node.id, node.name, cx, cy
        ))
    }

    #[cfg(target_os = "windows")]
    fn click_node_native(
        &mut self,
        node: &CachedNode,
        button: &str,
        double_click: bool,
    ) -> Result<String, String> {
        use noname_os_adapter::{MouseButton, OsAdapter};

        let phys_x = node.bounds.x + node.bounds.w / 2.0;
        let phys_y = node.bounds.y + node.bounds.h / 2.0;
        let scale = self.overlay_scale_factor();
        let log_x = phys_x / scale;
        let log_y = phys_y / scale;
        let log_bounds = UiRect {
            x: node.bounds.x / scale,
            y: node.bounds.y / scale,
            w: node.bounds.w / scale,
            h: node.bounds.h / scale,
        };
        let (mouse_btn, verb) = match button {
            "right" => (MouseButton::Right, "Clic droit"),
            "middle" => (MouseButton::Middle, "Clic milieu"),
            _ => (MouseButton::Left, "Clic"),
        };

        self.show_cursor(
            log_x,
            log_y,
            &format!("{verb} · {}", if node.name.is_empty() { &node.role } else { &node.name }),
            if node.id > 0 { Some(log_bounds) } else { None },
        );
        thread::sleep(Duration::from_millis(self.glide_wait_ms(340)));
        if self.is_stopped() {
            return Err("Arrêt d'urgence".into());
        }

        self.pulse_click(log_x, log_y, button, double_click);
        self.win_adapter.click_point(
            phys_x.round() as i32,
            phys_y.round() as i32,
            mouse_btn,
            double_click,
        )?;
        thread::sleep(Duration::from_millis(90));

        Ok(format!(
            "{verb} effectué sur [{}] \"{}\" à ({:.0}, {:.0})",
            node.id, node.name, phys_x, phys_y
        ))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn click_node_native(
        &mut self,
        node: &CachedNode,
        _button: &str,
        _double_click: bool,
    ) -> Result<String, String> {
        Err(format!("click_element({}) non supporté sur cet OS", node.id))
    }

    fn type_text(&mut self, text: &str, id: Option<u32>, submit: bool) -> Result<String, String> {
        let clean = normalize_typed_text(text);
        let preview: String = clean
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(24)
            .collect();

        if let Some(target_id) = id {
            if let Some(cached) = self.last_nodes.iter().find(|n| n.id == target_id) {
                if is_sensitive_field_label(&cached.name) {
                    return Err(format!(
                        "Sécurité Cluser : saisie bloquée dans le champ sensible \"{}\".",
                        cached.name
                    ));
                }
            }
            if self.last_tree_from_browser && self.browser.is_connected() {
                let res = self.browser.call(
                    "type",
                    json!({ "id": target_id, "text": clean, "submit": submit }),
                )?;
                if let Some(b) = res.get("bounds").cloned().and_then(|v| serde_json::from_value::<UiRect>(v).ok()) {
                    let cx = b.x + b.w / 2.0;
                    let cy = b.y + b.h / 2.0;
                    self.show_cursor(cx, cy, &format!("Saisie DOM · {preview}"), Some(b));
                }
                thread::sleep(Duration::from_millis(240));
                return Ok(format!("Texte saisi dans champ DOM [{target_id}] : \"{clean}\" (submit={submit})"));
            }
            let _ = self.click_element(Some(target_id), None, None, "left", false)?;
        }
        let (ax, ay) = self.active_window_anchor(0.44, 0.36, 520.0, 260.0);
        self.show_cursor(ax, ay, &format!("Clavier · {preview}"), None);
        thread::sleep(Duration::from_millis(180));
        self.type_text_native(&clean, submit)
    }

    #[cfg(target_os = "macos")]
    fn type_text_native(&mut self, text: &str, submit: bool) -> Result<String, String> {
        // 1) Zero-focus-theft background write for Microsoft Word & TextEdit:
        //    never steals the user's keyboard focus or physical cursor!
        if self.try_background_type_macos(text, submit) {
            thread::sleep(Duration::from_millis(60));
            return Ok(format!(
                "Texte inséré en arrière-plan (sans voler ton focus) : \"{text}\" (submit={submit})"
            ));
        }

        // 2) Focus Guard + direct PID injection (`CGEventPostToPid`):
        //    prevents Cluser from ever leaking keystrokes into the user's chat/app
        //    even if the user clicks elsewhere mid-sentence!
        let prev_user_app = self.acquire_target_focus_guard();
        if self.is_stopped() {
            return Err("Emergency stop".into());
        }
        if let Some(pid) = self.target_app_pid {
            macos_cg::type_unicode_to_pid(pid, text);
            if submit {
                thread::sleep(Duration::from_millis(140));
                macos_cg::post_return_key_to_pid(pid);
            }
        } else {
            macos_cg::type_unicode(text);
            if submit {
                thread::sleep(Duration::from_millis(140));
                macos_cg::post_return_key();
            }
        }
        thread::sleep(Duration::from_millis(80));
        Self::restore_user_focus(prev_user_app);
        Ok(format!("Texte saisi : \"{text}\" (submit={submit})"))
    }

    #[cfg(target_os = "windows")]
    fn type_text_native(&mut self, text: &str, submit: bool) -> Result<String, String> {
        use noname_os_adapter::OsAdapter;

        self.acquire_target_focus_guard();
        if self.is_stopped() {
            return Err("Emergency stop".into());
        }
        self.win_adapter.type_text(text, submit)?;
        thread::sleep(Duration::from_millis(80));
        Ok(format!("Texte saisi sur Windows : \"{text}\" (submit={submit})"))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn type_text_native(&mut self, _text: &str, _submit: bool) -> Result<String, String> {
        Err("type_text non supporté sur cet OS".into())
    }

    #[cfg(target_os = "macos")]
    fn press_hotkey(&mut self, keys: &[String]) -> Result<String, String> {
        use std::process::Command;

        if keys.is_empty() {
            return Err("Liste keys vide".into());
        }

        let label = format!("Raccourci · {}", keys.join("+"));
        let (ax, ay) = self.active_window_anchor(0.50, 0.26, 480.0, 240.0);
        self.show_cursor(ax, ay, &label, None);

        // Focus Guard: if the user switched to another app while Cluser is working,
        // briefly send the shortcut to the target app and immediately restore the user's app.
        let prev_user_app = self.acquire_target_focus_guard();
        if self.is_stopped() {
            return Err("Emergency stop".into());
        }

        let mut modifiers = Vec::new();
        let mut main_key: Option<String> = None;

        for k in keys {
            let lower = k.trim().to_lowercase();
            match lower.as_str() {
                "cmd" | "command" | "meta" | "super" => modifiers.push("command down"),
                "ctrl" | "control" => modifiers.push("control down"),
                "alt" | "option" => modifiers.push("option down"),
                "shift" => modifiers.push("shift down"),
                _ => main_key = Some(lower),
            }
        }

        let using_clause = if modifiers.is_empty() {
            String::new()
        } else {
            format!(" using {{{}}}", modifiers.join(", "))
        };

        let action_line = match main_key.as_deref() {
            Some("return" | "enter") => format!("key code 36{using_clause}"),
            Some("escape" | "esc") => format!("key code 53{using_clause}"),
            Some("tab") => format!("key code 48{using_clause}"),
            Some("space") => format!("key code 49{using_clause}"),
            Some("backspace" | "delete") => format!("key code 51{using_clause}"),
            Some("up") => format!("key code 126{using_clause}"),
            Some("down") => format!("key code 125{using_clause}"),
            Some("left") => format!("key code 123{using_clause}"),
            Some("right") => format!("key code 124{using_clause}"),
            Some(ch) => {
                let safe = ch.replace('\\', "\\\\").replace('"', "\\\"");
                format!("keystroke \"{safe}\"{using_clause}")
            }
            None => return Err("Aucune touche principale dans press_hotkey".into()),
        };

        let script = format!("tell application \"System Events\" to {action_line}");
        let output = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Erreur raccourci macOS: {e}"))?;

        if !output.status.success() {
            Self::restore_user_focus(prev_user_app);
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Impossible d'envoyer le raccourci (vérifie Accessibilité macOS): {}",
                err.trim()
            ));
        }

        thread::sleep(Duration::from_millis(140));
        Self::restore_user_focus(prev_user_app);
        Ok(format!("Raccourci exécuté : {}", keys.join("+")))
    }

    #[cfg(target_os = "windows")]
    fn press_hotkey(&mut self, keys: &[String]) -> Result<String, String> {
        use noname_os_adapter::OsAdapter;

        if keys.is_empty() {
            return Err("Liste keys vide".into());
        }
        let normalized_keys = normalize_windows_hotkey_keys(keys);
        self.acquire_target_focus_guard();
        if self.is_stopped() {
            return Err("Emergency stop".into());
        }
        let label = format!("Raccourci · {}", normalized_keys.join("+"));
        let (ax, ay) = self.active_window_anchor(0.50, 0.26, 480.0, 240.0);
        self.show_cursor(ax, ay, &label, None);
        self.win_adapter.press_hotkey(&normalized_keys)?;
        thread::sleep(Duration::from_millis(120));
        Ok(format!(
            "Raccourci exécuté sur Windows : {}",
            normalized_keys.join("+")
        ))
    }

    fn resolve_viewport_point(&self, raw_x: f64, raw_y: f64) -> (f64, f64) {
        if (0.0..=1.0).contains(&raw_x) && (0.0..=1.0).contains(&raw_y) {
            let fx = raw_x.clamp(0.01, 0.99);
            let fy = raw_y.clamp(0.01, 0.99);
            // 1. Exact browser viewport captured by the latest inspect_canvas() frame (pixel-exact for any 3D/canvas/iframe button!)
            if let Some(vp) = &self.last_viewport_bounds {
                if vp.w > 100.0 && vp.h > 100.0 {
                    return (vp.x + vp.w * fx, vp.y + vp.h * fy);
                }
            }
            // 2. Detected 3D canvas bounds from DOM snapshot
            if let Some(canvas) = self
                .last_nodes
                .iter()
                .find(|n| n.role == "canvas3d" || n.name.contains("Interactive 3D Canvas"))
            {
                return (canvas.bounds.x + canvas.bounds.w * fx, canvas.bounds.y + canvas.bounds.h * fy);
            }
            // 3. Active native window anchor
            self.active_window_anchor(fx, fy, 640.0, 420.0)
        } else {
            (raw_x, raw_y)
        }
    }

    fn resolve_drag_point(&self, raw_x: f64, raw_y: f64) -> (f64, f64) {
        if (0.0..=1.0).contains(&raw_x) && (0.0..=1.0).contains(&raw_y) {
            self.resolve_viewport_point(raw_x.clamp(0.05, 0.95), raw_y.clamp(0.08, 0.92))
        } else {
            (raw_x, raw_y)
        }
    }

    fn inspect_canvas(&mut self, max_dim: u32) -> Result<String, String> {
        if !self.browser.is_connected() {
            return Err(
                "Browser Bridge extension is not connected — connect extensions/browser-bridge to inspect 3D/WebGL canvases.".into(),
            );
        }
        let res = self
            .browser
            .call("capture_canvas", json!({ "max_dim": max_dim.clamp(240, 640) }))?;
        let base64 = res
            .get("base64")
            .and_then(Value::as_str)
            .ok_or_else(|| "Canvas capture returned no image data.".to_string())?
            .to_string();
        let mime_type = res
            .get("mime_type")
            .and_then(Value::as_str)
            .unwrap_or("image/jpeg")
            .to_string();
        let width = res.get("width").and_then(Value::as_u64).unwrap_or(640) as u32;
        let height = res.get("height").and_then(Value::as_u64).unwrap_or(360) as u32;
        let viewport_pct = res.get("viewport_pct").and_then(Value::as_u64).unwrap_or(0);

        if let Some(vp) = res
            .get("viewport_bounds")
            .cloned()
            .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
        {
            self.last_viewport_bounds = Some(vp);
        }

        if let Some(b) = res
            .get("canvas_bounds")
            .cloned()
            .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
        {
            self.show_cursor(
                b.x + b.w / 2.0,
                b.y + b.h / 2.0,
                &format!("3D Vision · {width}x{height}"),
                Some(b),
            );
        } else {
            let (ax, ay) = self.active_window_anchor(0.5, 0.5, 640.0, 400.0);
            self.show_cursor(ax, ay, &format!("3D Vision · {width}x{height}"), None);
        }

        self.pending_image = Some(CapturedImage {
            mime_type,
            base64,
            width,
            height,
        });

        Ok(format!(
            "Captured 3D/Canvas viewport ({width}x{height} JPEG, canvas={viewport_pct}% viewport). Image attached for this turn — you can click ANY visual button/icon/hotspot in this image with click_element(x=0.0..1.0, y=0.0..1.0), drag_mouse(from_x, from_y, to_x, to_y) to orbit/pan, hold_key(w/a/s/d/arrows, duration_ms) to walk, or scroll(up/down) to zoom."
        ))
    }

    fn inspect_screen(&mut self, scope: &str, max_dim: u32) -> Result<String, String> {
        let want_monitor = matches!(scope.trim().to_lowercase().as_str(), "monitor" | "full" | "screen");
        let rect = if want_monitor {
            let monitors = crate::collect_monitors(&self.app);
            let anchor = self.active_window_anchor(0.5, 0.5, 640.0, 400.0);
            crate::find_monitor_for_point(&monitors, anchor.0, anchor.1)
                .map(|m| monitor_to_screen_rect(&m))
                .unwrap_or(UiRect {
                    x: 0.0,
                    y: 0.0,
                    w: 1440.0,
                    h: 900.0,
                })
        } else {
            self.active_window_rect().unwrap_or_else(|| {
                let monitors = crate::collect_monitors(&self.app);
                monitors
                    .iter()
                    .find(|m| m.is_primary)
                    .or_else(|| monitors.first())
                    .map(monitor_to_screen_rect)
                    .unwrap_or(UiRect {
                        x: 0.0,
                        y: 0.0,
                        w: 1440.0,
                        h: 900.0,
                    })
            })
        };

        let cx = rect.x + rect.w / 2.0;
        let cy = rect.y + rect.h / 2.0;
        self.ensure_monitor_allowed(cx, cy)?;

        let (jpeg_bytes, out_w, out_h) = os_capture_rect_jpeg(&rect, max_dim)?;
        let base64 = encode_base64_bytes(&jpeg_bytes);

        // Lock viewport bounds onto this exact captured window/monitor so click_element(0..1)
        // and drag_mouse(0..1) hit FL Studio pads, Blender controls, or Finder files pixel-exact!
        self.last_viewport_bounds = Some(rect.clone());
        self.prefer_browser_dom = false;
        self.last_tree_from_browser = false;

        self.show_cursor(
            cx,
            cy,
            &format!("Desktop Vision · {out_w}x{out_h}"),
            None,
        );

        self.pending_image = Some(CapturedImage {
            mime_type: "image/jpeg".to_string(),
            base64,
            width: out_w,
            height: out_h,
        });

        Ok(format!(
            "Captured native desktop ({scope}, {out_w}x{out_h} JPEG, screen rect x={:.0},y={:.0},w={:.0},h={:.0}). Image attached for this turn — click ANY button, FL Studio pad, mixer slider, or Finder file with click_element(x=0.0..1.0, y=0.0..1.0) or drag-and-drop across windows with drag_mouse(from_x, from_y, to_x, to_y)!",
            rect.x, rect.y, rect.w, rect.h
        ))
    }

    fn ensure_browser_focused_for_canvas(&mut self) {
        if self.prefer_browser_dom && self.browser.is_connected() {
            let _ = self.browser.call("focus_tab", json!({}));
            if self.last_viewport_bounds.is_none() {
                if let Ok(res) = self.browser.call("snapshot", json!({ "filter": "" })) {
                    if let Some(vp) = res
                        .get("viewport_bounds")
                        .cloned()
                        .and_then(|v| serde_json::from_value::<UiRect>(v).ok())
                    {
                        self.last_viewport_bounds = Some(vp);
                    }
                }
            }
            thread::sleep(Duration::from_millis(120));
        }
    }

    #[cfg(target_os = "macos")]
    fn drag_mouse(
        &mut self,
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
        button: &str,
        duration_ms: u64,
    ) -> Result<String, String> {
        self.ensure_browser_focused_for_canvas();
        let (sx, sy) = self.resolve_drag_point(from_x, from_y);
        let (ex, ey) = self.resolve_drag_point(to_x, to_y);
        self.ensure_monitor_allowed(sx, sy)?;
        self.ensure_monitor_allowed(ex, ey)?;
        self.show_cursor(sx, sy, &format!("3D Drag ({button})"), None);
        thread::sleep(Duration::from_millis(120));
        if self.is_stopped() {
            return Err("Emergency stop".into());
        }

        let app_clone = self.app.clone();
        let stop = self.stop_flag.clone();
        let show_border = self.show_active_border;
        let effective_drag_ms = ((duration_ms as f64) / self.cursor_speed)
            .round()
            .clamp(160.0, 3200.0) as u64;
        macos_cg::drag_mouse((sx, sy), (ex, ey), button, effective_drag_ms, &stop, |cx, cy| {
            let (lx, ly, _, _, monitor_idx) =
                crate::move_overlay_to_monitor_for_point(&app_clone, cx, cy);
            let _ = app_clone.emit_to(
                "overlay",
                "ai-cursor-move",
                json!({
                    "x": lx,
                    "y": ly,
                    "label": format!("3D Orbit ({button})"),
                    "target_bounds": null,
                    "monitor_index": monitor_idx,
                    "show_border": show_border,
                }),
            );
        })?;
        thread::sleep(Duration::from_millis(60));
        Ok(format!(
            "Dragged mouse ({button}) from ({sx:.0}, {sy:.0}) to ({ex:.0}, {ey:.0}) over {duration_ms} ms"
        ))
    }

    #[cfg(target_os = "windows")]
    fn drag_mouse(
        &mut self,
        from_x: f64,
        from_y: f64,
        to_x: f64,
        to_y: f64,
        button: &str,
        duration_ms: u64,
    ) -> Result<String, String> {
        self.ensure_browser_focused_for_canvas();
        let (sx, sy) = self.resolve_drag_point(from_x, from_y);
        let (ex, ey) = self.resolve_drag_point(to_x, to_y);
        let scale = self.overlay_scale_factor();
        self.ensure_monitor_allowed(sx / scale, sy / scale)?;
        self.ensure_monitor_allowed(ex / scale, ey / scale)?;
        self.show_cursor(sx / scale, sy / scale, &format!("3D Drag ({button})"), None);
        thread::sleep(Duration::from_millis(120));
        if self.is_stopped() {
            return Err("Emergency stop".into());
        }

        let app_clone = self.app.clone();
        let stop = self.stop_flag.clone();
        let show_border = self.show_active_border;
        let effective_drag_ms = ((duration_ms as f64) / self.cursor_speed)
            .round()
            .clamp(160.0, 3200.0) as u64;
        win32_3d::drag_mouse((sx, sy), (ex, ey), button, effective_drag_ms, &stop, |cx, cy| {
            let (lx, ly, _, _, monitor_idx) =
                crate::move_overlay_to_monitor_for_point(&app_clone, cx / scale, cy / scale);
            let _ = app_clone.emit_to(
                "overlay",
                "ai-cursor-move",
                json!({
                    "x": lx,
                    "y": ly,
                    "label": format!("3D Orbit ({button})"),
                    "target_bounds": null,
                    "monitor_index": monitor_idx,
                    "show_border": show_border,
                }),
            );
        })?;
        thread::sleep(Duration::from_millis(60));
        Ok(format!(
            "Dragged mouse ({button}) from ({sx:.0}, {sy:.0}) to ({ex:.0}, {ey:.0}) over {duration_ms} ms"
        ))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn drag_mouse(
        &mut self,
        _from_x: f64,
        _from_y: f64,
        _to_x: f64,
        _to_y: f64,
        _button: &str,
        _duration_ms: u64,
    ) -> Result<String, String> {
        Err("drag_mouse is not supported on this OS".into())
    }

    #[cfg(target_os = "macos")]
    fn hold_key(&mut self, key: &str, duration_ms: u64) -> Result<String, String> {
        self.ensure_browser_focused_for_canvas();
        let vk = macos_virtual_keycode(key)
            .ok_or_else(|| format!("Unsupported key for hold_key: \"{key}\""))?;
        let (ax, ay) = self.resolve_drag_point(0.5, 0.5);
        self.show_cursor(ax, ay, &format!("3D Move · {} ({duration_ms} ms)", key.to_uppercase()), None);
        macos_cg::hold_key(vk, duration_ms, &self.stop_flag)?;
        Ok(format!("Held key \"{key}\" for {duration_ms} ms"))
    }

    #[cfg(target_os = "windows")]
    fn hold_key(&mut self, key: &str, duration_ms: u64) -> Result<String, String> {
        self.ensure_browser_focused_for_canvas();
        let vk = windows_virtual_keycode(key)
            .ok_or_else(|| format!("Unsupported key for hold_key: \"{key}\""))?;
        let (ax, ay) = self.resolve_drag_point(0.5, 0.5);
        let scale = self.overlay_scale_factor();
        self.show_cursor(
            ax / scale,
            ay / scale,
            &format!("3D Move · {} ({duration_ms} ms)", key.to_uppercase()),
            None,
        );
        win32_3d::hold_key(vk, duration_ms, &self.stop_flag)?;
        Ok(format!("Held key \"{key}\" for {duration_ms} ms"))
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn hold_key(&mut self, _key: &str, _duration_ms: u64) -> Result<String, String> {
        Err("hold_key is not supported on this OS".into())
    }

    fn clipboard(&mut self, action: &str, text: Option<&str>, id: Option<u32>) -> Result<String, String> {
        let act = action.trim().to_lowercase();

        if act == "copy_image" {
            let mut target_src = text.map(String::from);
            let mut target_label = "Image".to_string();
            let mut target_bounds: Option<UiRect> = None;

            if let Some(target_id) = id {
                if let Some(cached) = self.last_nodes.iter().find(|n| n.id == target_id).cloned() {
                    if target_src.is_none() {
                        target_src = cached.value.clone();
                    }
                    if !cached.name.is_empty() {
                        target_label = cached.name.clone();
                    }
                    target_bounds = Some(cached.bounds);
                }
            } else if target_src.is_none() {
                if let Some(first_img) = self.last_nodes.iter().find(|n| n.role == "image").cloned() {
                    target_src = first_img.value.clone();
                    target_label = first_img.name.clone();
                    target_bounds = Some(first_img.bounds);
                }
            }

            let src = target_src.ok_or_else(|| {
                "No image source found. Call browser_extract() on Google Images/Wikipedia first, then pass id or url.".to_string()
            })?;

            // Ensure the browser showing Google Images / the source photo is visibly on top
            if self.last_tree_from_browser || target_bounds.is_some() {
                self.bring_browser_to_front();
            }

            let (cx, cy) = if let Some(ref b) = target_bounds {
                (b.x + b.w / 2.0, b.y + b.h / 2.0)
            } else {
                self.active_window_anchor(0.36, 0.44, 240.0, 180.0)
            };
            self.ensure_monitor_allowed(cx, cy)?;
            // Visible human-like right-click flow so the user sees the exact image being copied
            let short_lbl: String = target_label.chars().take(26).collect();
            self.show_cursor(cx, cy, &format!("Clic droit · {short_lbl}"), target_bounds.clone());
            thread::sleep(Duration::from_millis(self.glide_wait_ms(380)));
            self.pulse_click(cx, cy, "right", false);
            thread::sleep(Duration::from_millis(self.glide_wait_ms(220)));

            let bytes = fetch_image_bytes(&src)?;
            os_clipboard_write_image(&bytes)?;
            self.show_cursor(cx, cy, "Image copiée ✓", target_bounds);
            thread::sleep(Duration::from_millis(self.glide_wait_ms(180)));
            return Ok(format!(
                "Image \"{target_label}\" ({} KB) visibly right-clicked & copied to OS clipboard! Now switch back to the target app (Discord/Messages/WhatsApp/Word), focus the message box, call clipboard(action=\"paste\"), wait 700ms, and send it.",
                bytes.len().div_ceil(1024)
            ));
        }

        if let Some(target_id) = id {
            if let Some(cached) = self.last_nodes.iter().find(|n| n.id == target_id) {
                if is_sensitive_field_label(&cached.name) {
                    return Err(format!(
                        "Cluser Security: clipboard action blocked on sensitive field \"{}\".",
                        cached.name
                    ));
                }
            }
            let _ = self.click_element(Some(target_id), None, None, "left", false)?;
            thread::sleep(Duration::from_millis(80));
        }

        let mod_key = if cfg!(target_os = "macos") {
            "command"
        } else {
            "Ctrl"
        };

        let (ax, ay) = self.active_window_anchor(0.50, 0.34, 500.0, 260.0);
        self.show_cursor(ax, ay, &format!("Clipboard · {act}"), None);

        match act.as_str() {
            "copy" => {
                self.press_hotkey(&[mod_key.to_string(), "c".to_string()])?;
                thread::sleep(Duration::from_millis(120));
                let clip = os_clipboard_read().unwrap_or_default();
                if looks_like_clipboard_secret(&clip) {
                    return Ok("Copied selection to clipboard ([REDACTED: sensitive secret detected]).".into());
                }
                let preview: String = clip.chars().take(600).collect();
                if preview.is_empty() {
                    Ok("Copy shortcut sent (clipboard is empty or non-text).".into())
                } else {
                    Ok(format!("Copied to clipboard ({} chars): \"{preview}\"", clip.chars().count()))
                }
            }
            "cut" => {
                self.press_hotkey(&[mod_key.to_string(), "x".to_string()])?;
                thread::sleep(Duration::from_millis(120));
                let clip = os_clipboard_read().unwrap_or_default();
                if looks_like_clipboard_secret(&clip) {
                    return Ok("Cut selection to clipboard ([REDACTED: sensitive secret detected]).".into());
                }
                let preview: String = clip.chars().take(600).collect();
                if preview.is_empty() {
                    Ok("Cut shortcut sent (clipboard is empty or non-text).".into())
                } else {
                    Ok(format!("Cut to clipboard ({} chars): \"{preview}\"", clip.chars().count()))
                }
            }
            "select_all_copy" => {
                self.press_hotkey(&[mod_key.to_string(), "a".to_string()])?;
                thread::sleep(Duration::from_millis(90));
                self.press_hotkey(&[mod_key.to_string(), "c".to_string()])?;
                thread::sleep(Duration::from_millis(130));
                let clip = os_clipboard_read().unwrap_or_default();
                if looks_like_clipboard_secret(&clip) {
                    return Ok("Selected all & copied ([REDACTED: sensitive secret detected]).".into());
                }
                let preview: String = clip.chars().take(1200).collect();
                Ok(format!(
                    "Selected all & copied ({} chars): \"{preview}\"",
                    clip.chars().count()
                ))
            }
            "paste" => {
                if let Some(raw_text) = text {
                    let clean = normalize_typed_text(raw_text);
                    os_clipboard_write(&clean)?;
                    thread::sleep(Duration::from_millis(60));
                }
                self.ensure_target_visible_frontmost();
                let (px, py) = self.active_window_anchor(0.48, 0.86, 460.0, 56.0);
                let paste_lbl = if cfg!(target_os = "macos") {
                    "Coller (⌘V)"
                } else {
                    "Coller (Ctrl+V)"
                };
                self.show_cursor(px, py, paste_lbl, None);
                thread::sleep(Duration::from_millis(self.glide_wait_ms(220)));
                self.pulse_click(px, py, "left", false);
                self.press_hotkey(&[mod_key.to_string(), "v".to_string()])?;
                thread::sleep(Duration::from_millis(160));
                if let Some(raw_text) = text {
                    Ok(format!("Wrote & pasted {} chars via OS clipboard.", raw_text.chars().count()))
                } else {
                    Ok("Pasted current OS clipboard contents.".into())
                }
            }
            "read" => {
                let clip = os_clipboard_read()?;
                if looks_like_clipboard_secret(&clip) {
                    return Ok("Clipboard content: [REDACTED: sensitive secret detected].".into());
                }
                let preview: String = clip.chars().take(1500).collect();
                Ok(format!("Clipboard ({} chars): \"{preview}\"", clip.chars().count()))
            }
            "write" => {
                let raw = text.ok_or_else(|| "Missing parameter: text for clipboard(action=\"write\")".to_string())?;
                let clean = normalize_typed_text(raw);
                os_clipboard_write(&clean)?;
                Ok(format!("Wrote {} chars to OS clipboard.", clean.chars().count()))
            }
            other => Err(format!(
                "Unknown clipboard action \"{other}\". Use one of: copy, cut, paste, select_all_copy, read, write, copy_image."
            )),
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    fn press_hotkey(&mut self, _keys: &[String]) -> Result<String, String> {
        Err("press_hotkey non supporté sur cet OS".into())
    }
}

pub(crate) fn encode_base64_bytes(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn os_capture_rect_jpeg(rect: &UiRect, max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    use std::process::Command;

    let tmp_dir = std::env::temp_dir();
    let raw_png = tmp_dir.join("cluser_screen_raw.png");
    let out_jpg = tmp_dir.join("cluser_screen_bounded.jpg");
    let _ = std::fs::remove_file(&raw_png);
    let _ = std::fs::remove_file(&out_jpg);

    let region = format!(
        "{},{},{},{}",
        rect.x.round() as i32,
        rect.y.round() as i32,
        rect.w.round().max(32.0) as i32,
        rect.h.round().max(32.0) as i32
    );
    let cap = Command::new("screencapture")
        .args(["-x", "-R", &region])
        .arg(&raw_png)
        .output()
        .map_err(|e| format!("screencapture failed: {e}"))?;
    if !cap.status.success() || !raw_png.is_file() {
        return Err(
            "Unable to capture native desktop on macOS. Grant Screen Recording permission to Cluser in System Settings → Privacy & Security → Screen Recording.".into(),
        );
    }

    let cap_dim = max_dim.clamp(320, 960).to_string();
    let sips = Command::new("sips")
        .args(["-Z", &cap_dim, "-s", "format", "jpeg", "-s", "formatOptions", "68"])
        .arg(&raw_png)
        .arg("--out")
        .arg(&out_jpg)
        .output()
        .map_err(|e| format!("sips resize failed: {e}"))?;
    if !sips.status.success() || !out_jpg.is_file() {
        return Err("Failed to compress captured screen frame to JPEG".into());
    }

    let bytes = std::fs::read(&out_jpg).map_err(|e| format!("Failed reading JPEG frame: {e}"))?;
    let scale = (max_dim as f64 / rect.w.max(rect.h).max(1.0)).min(1.0);
    let out_w = (rect.w * scale).round().max(1.0) as u32;
    let out_h = (rect.h * scale).round().max(1.0) as u32;
    Ok((bytes, out_w, out_h))
}

#[cfg(any(target_os = "windows", test))]
fn normalize_windows_hotkey_keys(keys: &[String]) -> Vec<String> {
    if keys.len() < 2 {
        return keys.to_vec();
    }
    keys.iter()
        .map(|k| match k.trim().to_ascii_lowercase().as_str() {
            "cmd" | "command" => "ctrl".to_string(),
            "option" => "alt".to_string(),
            _ => k.clone(),
        })
        .collect()
}

#[cfg(target_os = "windows")]
fn silent_windows_command(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(target_os = "windows")]
fn monitor_to_screen_rect(m: &crate::MonitorDto) -> UiRect {
    let scale = m.scale_factor.max(0.5);
    UiRect {
        x: (m.x as f64 * scale).round(),
        y: (m.y as f64 * scale).round(),
        w: (m.width as f64 * scale).round().max(1.0),
        h: (m.height as f64 * scale).round().max(1.0),
    }
}

#[cfg(not(target_os = "windows"))]
fn monitor_to_screen_rect(m: &crate::MonitorDto) -> UiRect {
    UiRect {
        x: m.x as f64,
        y: m.y as f64,
        w: m.width as f64,
        h: m.height as f64,
    }
}

#[cfg(target_os = "windows")]
fn os_capture_rect_jpeg(rect: &UiRect, max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let out_jpg = std::env::temp_dir().join("cluser_screen_bounded.jpg");
    let _ = std::fs::remove_file(&out_jpg);
    let x = rect.x.round() as i32;
    let y = rect.y.round() as i32;
    let w = rect.w.round().max(32.0) as i32;
    let h = rect.h.round().max(32.0) as i32;
    let cap = max_dim.clamp(320, 960) as i32;
    let scale = (cap as f64 / (w.max(h) as f64).max(1.0)).min(1.0);
    let out_w = ((w as f64) * scale).round().max(1.0) as i32;
    let out_h = ((h as f64) * scale).round().max(1.0) as i32;
    let path_str = out_jpg.to_string_lossy().replace('\'', "''");

    let ps = format!(
        "Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class CluserDpi {{ [DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware(); }}'; \
         [CluserDpi]::SetProcessDPIAware() | Out-Null; \
         Add-Type -AssemblyName System.Drawing; \
         $bmp = New-Object System.Drawing.Bitmap({w}, {h}); \
         $g = [System.Drawing.Graphics]::FromImage($bmp); \
         $g.CopyFromScreen({x}, {y}, 0, 0, $bmp.Size); \
         $res = New-Object System.Drawing.Bitmap({out_w}, {out_h}); \
         $gr = [System.Drawing.Graphics]::FromImage($res); \
         $gr.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic; \
         $gr.DrawImage($bmp, 0, 0, {out_w}, {out_h}); \
         $res.Save('{path_str}', [System.Drawing.Imaging.ImageFormat]::Jpeg); \
         $gr.Dispose(); $res.Dispose(); $g.Dispose(); $bmp.Dispose()"
    );
    let out = silent_windows_command("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("Windows desktop capture failed: {e}"))?;
    if !out.status.success() || !out_jpg.is_file() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Windows desktop capture failed: {err}"));
    }
    let bytes = std::fs::read(&out_jpg).map_err(|e| format!("Failed reading JPEG frame: {e}"))?;
    Ok((bytes, out_w as u32, out_h as u32))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn os_capture_rect_jpeg(_rect: &UiRect, _max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    Err("inspect_screen is not supported on this OS".into())
}

pub(crate) fn decode_base64_bytes(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return Err("Invalid base64 byte in image data URL".into()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn fetch_image_bytes(src: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;

    const MAX_IMG_BYTES: usize = 8 * 1024 * 1024;
    let trimmed = src.trim();
    if let Some(rest) = trimmed.strip_prefix("data:image/") {
        let comma = rest
            .find(',')
            .ok_or_else(|| "Malformed data:image URL".to_string())?;
        let header = &rest[..comma];
        if !header.contains(";base64") {
            return Err("Only base64 data:image URLs are supported".into());
        }
        let bytes = decode_base64_bytes(&rest[comma + 1..])?;
        if bytes.is_empty() || bytes.len() > MAX_IMG_BYTES {
            return Err("Decoded image size out of bounds".into());
        }
        return Ok(bytes);
    }

    let safe_url = validate_remote_image_url(trimmed)?;

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(12))
        .build();
    let resp = agent
        .get(safe_url)
        .set("User-Agent", "Mozilla/5.0 Cluser/2.0")
        .call()
        .map_err(|e| format!("Failed to download image: {e}"))?;
    validate_remote_image_url(resp.get_url())?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take((MAX_IMG_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read image bytes: {e}"))?;
    if bytes.is_empty() || bytes.len() > MAX_IMG_BYTES {
        return Err("Image is empty or exceeds 8 MB limit".into());
    }
    Ok(bytes)
}

#[cfg(target_os = "macos")]
fn os_clipboard_write_image(bytes: &[u8]) -> Result<(), String> {
    use std::process::Command;

    let tmp_dir = std::env::temp_dir();
    let raw_path = tmp_dir.join("cluser_clip_raw.img");
    let png_path = tmp_dir.join("cluser_clip_ready.png");
    std::fs::write(&raw_path, bytes).map_err(|e| format!("Failed to write temp image: {e}"))?;

    // Convert any JPEG/WebP/GIF/PNG cleanly to PNG via macOS native `sips`
    let sips_ok = Command::new("sips")
        .args(["-s", "format", "png"])
        .arg(&raw_path)
        .arg("--out")
        .arg(&png_path)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let final_path = if sips_ok && png_path.is_file() {
        png_path
    } else {
        raw_path
    };
    let path_str = final_path.to_string_lossy().replace('"', "\\\"");
    let script = format!(
        "set the clipboard to (read (POSIX file \"{path_str}\") as «class PNGf»)"
    );
    let out = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| format!("Failed to set macOS image clipboard: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("macOS image clipboard failed: {err}"));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn normalize_image_to_png_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Failed to decode image (PNG/JPEG/WebP/GIF/BMP): {e}"))?;
    let mut cursor = std::io::Cursor::new(Vec::new());
    img.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode image as PNG: {e}"))?;
    Ok(cursor.into_inner())
}

#[cfg(target_os = "windows")]
fn os_clipboard_write_image(bytes: &[u8]) -> Result<(), String> {
    let (final_bytes, ext) = match normalize_image_to_png_bytes(bytes) {
        Ok(png) => (png, "png"),
        Err(_) => (bytes.to_vec(), "img"),
    };
    let img_path = std::env::temp_dir().join(format!("cluser_clip_ready.{ext}"));
    std::fs::write(&img_path, &final_bytes)
        .map_err(|e| format!("Failed to write temp image: {e}"))?;
    let path_str = img_path.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
         $img = [System.Drawing.Image]::FromFile('{path_str}'); \
         [System.Windows.Forms.Clipboard]::SetImage($img); \
         $img.Dispose()"
    );
    let out = silent_windows_command("powershell")
        .args(["-NoProfile", "-STA", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to set Windows image clipboard: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Windows image clipboard failed: {err}"));
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn os_clipboard_write_image(_bytes: &[u8]) -> Result<(), String> {
    Err("Image clipboard copy is not supported on this OS".into())
}

#[cfg(target_os = "macos")]
fn os_clipboard_read() -> Result<String, String> {
    let out = std::process::Command::new("pbpaste")
        .env("LANG", "en_US.UTF-8")
        .output()
        .map_err(|e| format!("Failed to run pbpaste: {e}"))?;
    if !out.status.success() {
        return Err("pbpaste failed".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(target_os = "macos")]
fn os_clipboard_write(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("pbcopy")
        .env("LANG", "en_US.UTF-8")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn pbcopy: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("Failed to write to pbcopy: {e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for pbcopy: {e}"))?;
    if !status.success() {
        return Err("pbcopy failed".into());
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn os_clipboard_read() -> Result<String, String> {
    let out = silent_windows_command("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-Clipboard -Raw",
        ])
        .output()
        .map_err(|e| format!("Failed to read Windows clipboard: {e}"))?;
    if !out.status.success() {
        return Err("Get-Clipboard failed".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(target_os = "windows")]
fn os_clipboard_write(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    if text.is_empty() {
        let status = silent_windows_command("powershell")
            .args(["-NoProfile", "-Command", "Set-Clipboard -Value ''"])
            .status()
            .map_err(|e| format!("Failed to clear Windows clipboard: {e}"))?;
        if !status.success() {
            return Err("Set-Clipboard failed".into());
        }
        return Ok(());
    }

    let mut child = silent_windows_command("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; [Console]::In.ReadToEnd() | Set-Clipboard",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn Windows Set-Clipboard: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("Failed to write to Windows clipboard: {e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for Set-Clipboard: {e}"))?;
    if !status.success() {
        return Err("Set-Clipboard failed".into());
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn os_clipboard_read() -> Result<String, String> {
    Err("Clipboard read not supported on this OS".into())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn os_clipboard_write(_text: &str) -> Result<(), String> {
    Err("Clipboard write not supported on this OS".into())
}

#[cfg(any(target_os = "macos", test))]
fn match_dock_icon_entry(raw_lines: &str, normalized: &str, raw_name: &str) -> Option<(String, UiRect)> {
    let mut targets: Vec<String> = vec![
        normalized.trim().to_lowercase(),
        raw_name.trim().to_lowercase(),
    ];
    match normalized.to_lowercase().as_str() {
        "music" => {
            targets.push("musique".into());
            targets.push("apple music".into());
        }
        "system settings" => {
            targets.push("réglages système".into());
            targets.push("reglages systeme".into());
            targets.push("préférences système".into());
        }
        "microsoft word" => targets.push("word".into()),
        "google chrome" => targets.push("chrome".into()),
        "visual studio code" => targets.push("code".into()),
        _ => {}
    }
    targets.retain(|t| !t.is_empty());

    for line in raw_lines.lines() {
        let Some((name_part, coords_part)) = line.split_once('|') else {
            continue;
        };
        let label = name_part.replace('\u{00A0}', " ").trim().to_string();
        if label.is_empty() {
            continue;
        }
        let lower_label = label.to_lowercase();
        let matched = targets
            .iter()
            .any(|t| lower_label == *t || lower_label.contains(t.as_str()));
        if !matched {
            continue;
        }
        let nums: Vec<f64> = coords_part
            .split(',')
            .filter_map(|s| s.trim().parse::<f64>().ok())
            .collect();
        if nums.len() == 4 && nums[2] > 10.0 && nums[3] > 10.0 {
            return Some((
                label,
                UiRect {
                    x: nums[0],
                    y: nums[1],
                    w: nums[2],
                    h: nums[3],
                },
            ));
        }
    }
    None
}

#[cfg(any(target_os = "macos", test))]
fn macos_virtual_keycode(key: &str) -> Option<u16> {
    match key.trim().to_lowercase().as_str() {
        "a" => Some(0),
        "s" => Some(1),
        "d" => Some(2),
        "f" => Some(3),
        "h" => Some(4),
        "g" => Some(5),
        "z" => Some(6),
        "x" => Some(7),
        "c" => Some(8),
        "v" => Some(9),
        "b" => Some(11),
        "q" => Some(12),
        "w" => Some(13),
        "e" => Some(14),
        "r" => Some(15),
        "y" => Some(16),
        "t" => Some(17),
        "1" => Some(18),
        "2" => Some(19),
        "3" => Some(20),
        "4" => Some(21),
        "6" => Some(22),
        "5" => Some(23),
        "=" | "+" => Some(24),
        "9" => Some(25),
        "7" => Some(26),
        "-" => Some(27),
        "8" => Some(28),
        "0" => Some(29),
        "o" => Some(31),
        "u" => Some(32),
        "i" => Some(34),
        "p" => Some(35),
        "enter" | "return" => Some(36),
        "l" => Some(37),
        "j" => Some(38),
        "k" => Some(40),
        "n" => Some(45),
        "m" => Some(46),
        "tab" => Some(48),
        "space" | " " => Some(49),
        "escape" | "esc" => Some(53),
        "shift" => Some(56),
        "alt" | "option" => Some(58),
        "ctrl" | "control" => Some(59),
        "left" | "arrowleft" => Some(123),
        "right" | "arrowright" => Some(124),
        "down" | "arrowdown" => Some(125),
        "up" | "arrowup" => Some(126),
        _ => None,
    }
}

#[cfg(any(target_os = "windows", test))]
fn windows_virtual_keycode(key: &str) -> Option<u16> {
    let lower = key.trim().to_lowercase();
    if lower.len() == 1 {
        let b = lower.as_bytes()[0];
        if b.is_ascii_lowercase() {
            return Some((b - b'a' + 0x41) as u16);
        }
        if b.is_ascii_digit() {
            return Some(b as u16);
        }
    }
    match lower.as_str() {
        "enter" | "return" => Some(0x0D),
        "tab" => Some(0x09),
        "shift" => Some(0x10),
        "ctrl" | "control" => Some(0x11),
        "alt" | "option" => Some(0x12),
        "escape" | "esc" => Some(0x1B),
        "space" | " " => Some(0x20),
        "left" | "arrowleft" => Some(0x25),
        "up" | "arrowup" => Some(0x26),
        "right" | "arrowright" => Some(0x27),
        "down" | "arrowdown" => Some(0x28),
        "+" | "=" => Some(0xBB),
        "-" => Some(0xBD),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
mod macos_cg {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    const CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
    const CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
    const CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
    const CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
    const CG_EVENT_MOUSE_MOVED: u32 = 5;
    const CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
    const CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7;
    const CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
    const CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
    const CG_EVENT_OTHER_MOUSE_DRAGGED: u32 = 27;
    const CG_MOUSE_BUTTON_LEFT: u32 = 0;
    const CG_MOUSE_BUTTON_RIGHT: u32 = 1;
    const CG_MOUSE_BUTTON_CENTER: u32 = 2;
    const CG_HID_EVENT_TAP: u32 = 0;
    const CG_MOUSE_EVENT_CLICK_STATE: u32 = 1;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateMouseEvent(
            source: *const c_void,
            mouse_type: u32,
            mouse_cursor_position: CGPoint,
            mouse_button: u32,
        ) -> *mut c_void;
        fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
        fn CGEventCreateKeyboardEvent(
            source: *const c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> *mut c_void;
        fn CGEventKeyboardSetUnicodeString(
            event: *mut c_void,
            string_length: usize,
            unicode_string: *const u16,
        );
        fn CGEventCreateScrollWheelEvent(
            source: *const c_void,
            units: u32,
            wheel_count: u32,
            wheel1: i32,
        ) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventCreate(source: *const c_void) -> *mut c_void;
        fn CGEventGetLocation(event: *const c_void) -> CGPoint;
        fn CGWarpMouseCursorPosition(new_cursor_position: CGPoint) -> i32;
        fn CGEventPost(tap: u32, event: *mut c_void);
        fn CGEventPostToPid(pid: i32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    fn current_cursor_location() -> Option<CGPoint> {
        unsafe {
            let ev = CGEventCreate(std::ptr::null());
            if ev.is_null() {
                return None;
            }
            let pt = CGEventGetLocation(ev);
            CFRelease(ev);
            Some(pt)
        }
    }

    pub fn click_at(x: f64, y: f64, button: &str, double_click: bool) {
        // Mémoriser la vraie souris de l'utilisateur pour la lui rendre intacte après le clic :
        // seul le curseur virtuel IA glisse sur l'overlay, sans emporter la souris physique !
        let saved_user_pos = current_cursor_location();

        let pt = CGPoint { x, y };
        unsafe {
            let mv = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_MOUSE_MOVED, pt, CG_MOUSE_BUTTON_LEFT);
            if !mv.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, mv);
                CFRelease(mv);
            }
            thread::sleep(Duration::from_millis(22));

            let (ev_down, ev_up, cg_btn) = match button {
                "right" => (
                    CG_EVENT_RIGHT_MOUSE_DOWN,
                    CG_EVENT_RIGHT_MOUSE_UP,
                    CG_MOUSE_BUTTON_RIGHT,
                ),
                "middle" => (
                    CG_EVENT_OTHER_MOUSE_DOWN,
                    CG_EVENT_OTHER_MOUSE_UP,
                    CG_MOUSE_BUTTON_CENTER,
                ),
                _ => (
                    CG_EVENT_LEFT_MOUSE_DOWN,
                    CG_EVENT_LEFT_MOUSE_UP,
                    CG_MOUSE_BUTTON_LEFT,
                ),
            };

            let clicks = if double_click && button == "left" { 2 } else { 1 };
            for i in 1..=clicks {
                let down = CGEventCreateMouseEvent(std::ptr::null(), ev_down, pt, cg_btn);
                let up = CGEventCreateMouseEvent(std::ptr::null(), ev_up, pt, cg_btn);
                if !down.is_null() {
                    CGEventSetIntegerValueField(down, CG_MOUSE_EVENT_CLICK_STATE, i);
                    CGEventPost(CG_HID_EVENT_TAP, down);
                    CFRelease(down);
                }
                thread::sleep(Duration::from_millis(28));
                if !up.is_null() {
                    CGEventSetIntegerValueField(up, CG_MOUSE_EVENT_CLICK_STATE, i);
                    CGEventPost(CG_HID_EVENT_TAP, up);
                    CFRelease(up);
                }
                if double_click && i == 1 {
                    thread::sleep(Duration::from_millis(55));
                }
            }

            // Rendre immédiatement le curseur matériel à sa position d'origine
            if let Some(orig) = saved_user_pos {
                let dist = ((orig.x - x).powi(2) + (orig.y - y).powi(2)).sqrt();
                if dist > 6.0 {
                    thread::sleep(Duration::from_millis(45));
                    let _ = CGWarpMouseCursorPosition(orig);
                    let restore = CGEventCreateMouseEvent(
                        std::ptr::null(),
                        CG_EVENT_MOUSE_MOVED,
                        orig,
                        CG_MOUSE_BUTTON_LEFT,
                    );
                    if !restore.is_null() {
                        CGEventPost(CG_HID_EVENT_TAP, restore);
                        CFRelease(restore);
                    }
                }
            }
        }
    }

    pub fn post_return_key_to_pid(pid: i32) {
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), 36, true);
            let up = CGEventCreateKeyboardEvent(std::ptr::null(), 36, false);
            if !down.is_null() {
                CGEventPostToPid(pid, down);
                CFRelease(down);
            }
            thread::sleep(Duration::from_millis(16));
            if !up.is_null() {
                CGEventPostToPid(pid, up);
                CFRelease(up);
            }
        }
        thread::sleep(Duration::from_millis(24));
    }

    pub fn type_unicode_to_pid(pid: i32, text: &str) {
        let normalized = text.replace("\r\n", "\n");
        let lines: Vec<&str> = normalized.split('\n').collect();
        for (idx, line) in lines.iter().enumerate() {
            for ch in line.chars() {
                let mut buf = [0u16; 2];
                let slice = ch.encode_utf16(&mut buf);
                unsafe {
                    let down = CGEventCreateKeyboardEvent(std::ptr::null(), 0, true);
                    let up = CGEventCreateKeyboardEvent(std::ptr::null(), 0, false);
                    if !down.is_null() {
                        CGEventKeyboardSetUnicodeString(down, slice.len(), slice.as_ptr());
                        CGEventPostToPid(pid, down);
                        CFRelease(down);
                    }
                    thread::sleep(Duration::from_millis(6));
                    if !up.is_null() {
                        CGEventKeyboardSetUnicodeString(up, slice.len(), slice.as_ptr());
                        CGEventPostToPid(pid, up);
                        CFRelease(up);
                    }
                }
                let pause_ms = if ch == ' ' || ch == '.' || ch == ',' { 14 } else { 9 };
                thread::sleep(Duration::from_millis(pause_ms));
            }
            if idx + 1 < lines.len() {
                post_return_key_to_pid(pid);
                thread::sleep(Duration::from_millis(16));
            }
        }
    }

    pub fn post_return_key() {
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), 36, true);
            let up = CGEventCreateKeyboardEvent(std::ptr::null(), 36, false);
            if !down.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
            thread::sleep(Duration::from_millis(16));
            if !up.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }
        }
        thread::sleep(Duration::from_millis(24));
    }

    pub fn type_unicode(text: &str) {
        let normalized = text.replace("\r\n", "\n");
        let lines: Vec<&str> = normalized.split('\n').collect();
        for (idx, line) in lines.iter().enumerate() {
            // Envoyer caractère par caractère (1 codepoint Unicode à la fois) sur down ET up :
            // évite que SwiftUI / NSSearchField (ex: Apple Music) n'efface le champ lors du Return.
            for ch in line.chars() {
                let mut buf = [0u16; 2];
                let slice = ch.encode_utf16(&mut buf);
                unsafe {
                    let down = CGEventCreateKeyboardEvent(std::ptr::null(), 0, true);
                    let up = CGEventCreateKeyboardEvent(std::ptr::null(), 0, false);
                    if !down.is_null() {
                        CGEventKeyboardSetUnicodeString(down, slice.len(), slice.as_ptr());
                        CGEventPost(CG_HID_EVENT_TAP, down);
                        CFRelease(down);
                    }
                    thread::sleep(Duration::from_millis(6));
                    if !up.is_null() {
                        CGEventKeyboardSetUnicodeString(up, slice.len(), slice.as_ptr());
                        CGEventPost(CG_HID_EVENT_TAP, up);
                        CFRelease(up);
                    }
                }
                // Légère pause supplémentaire après les espaces/ponctuations pour éviter les espaces avalés dans Word
                let pause_ms = if ch == ' ' || ch == '.' || ch == ',' { 16 } else { 11 };
                thread::sleep(Duration::from_millis(pause_ms));
            }
            if idx + 1 < lines.len() {
                post_return_key();
                thread::sleep(Duration::from_millis(16));
            }
        }
    }

    pub fn scroll_vertical(x: f64, y: f64, delta_lines: i32) {
        let saved_user_pos = current_cursor_location();
        let pt = CGPoint { x, y };
        unsafe {
            let mv = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_MOUSE_MOVED, pt, CG_MOUSE_BUTTON_LEFT);
            if !mv.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, mv);
                CFRelease(mv);
            }
            thread::sleep(Duration::from_millis(20));
            // units = 1 (kCGScrollEventUnitLine)
            let ev = CGEventCreateScrollWheelEvent(std::ptr::null(), 1, 1, delta_lines);
            if !ev.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, ev);
                CFRelease(ev);
            }
            if let Some(orig) = saved_user_pos {
                let dist = ((orig.x - x).powi(2) + (orig.y - y).powi(2)).sqrt();
                if dist > 6.0 {
                    thread::sleep(Duration::from_millis(30));
                    let _ = CGWarpMouseCursorPosition(orig);
                    let restore = CGEventCreateMouseEvent(
                        std::ptr::null(),
                        CG_EVENT_MOUSE_MOVED,
                        orig,
                        CG_MOUSE_BUTTON_LEFT,
                    );
                    if !restore.is_null() {
                        CGEventPost(CG_HID_EVENT_TAP, restore);
                        CFRelease(restore);
                    }
                }
            }
        }
    }

    pub fn drag_mouse<F: Fn(f64, f64)>(
        start: (f64, f64),
        end: (f64, f64),
        button: &str,
        duration_ms: u64,
        stop_flag: &AtomicBool,
        on_step: F,
    ) -> Result<(), String> {
        let (sx, sy) = start;
        let (ex, ey) = end;
        let saved_user_pos = current_cursor_location();
        let (ev_down, ev_drag, ev_up, cg_btn) = match button {
            "right" => (
                CG_EVENT_RIGHT_MOUSE_DOWN,
                CG_EVENT_RIGHT_MOUSE_DRAGGED,
                CG_EVENT_RIGHT_MOUSE_UP,
                CG_MOUSE_BUTTON_RIGHT,
            ),
            "middle" => (
                CG_EVENT_OTHER_MOUSE_DOWN,
                CG_EVENT_OTHER_MOUSE_DRAGGED,
                CG_EVENT_OTHER_MOUSE_UP,
                CG_MOUSE_BUTTON_CENTER,
            ),
            _ => (
                CG_EVENT_LEFT_MOUSE_DOWN,
                CG_EVENT_LEFT_MOUSE_DRAGGED,
                CG_EVENT_LEFT_MOUSE_UP,
                CG_MOUSE_BUTTON_LEFT,
            ),
        };

        let start_pt = CGPoint { x: sx, y: sy };
        let steps = ((duration_ms / 16).clamp(10, 60)) as usize;
        let step_ms = (duration_ms / steps as u64).max(10);
        let mut last_pt = start_pt;

        unsafe {
            let mv = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_MOUSE_MOVED, start_pt, CG_MOUSE_BUTTON_LEFT);
            if !mv.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, mv);
                CFRelease(mv);
            }
            thread::sleep(Duration::from_millis(24));

            // On macOS multi-monitor setups, if the target window (e.g. Chrome/Comet on Screen 2)
            // is unfocused because Cluser on Screen 1 was frontmost, macOS can swallow the first
            // drag gesture just to activate the window. A quick focus tap ensures the real drag lands!
            if button == "left" {
                let focus_down = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_LEFT_MOUSE_DOWN, start_pt, CG_MOUSE_BUTTON_LEFT);
                let focus_up = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_LEFT_MOUSE_UP, start_pt, CG_MOUSE_BUTTON_LEFT);
                if !focus_down.is_null() {
                    CGEventPost(CG_HID_EVENT_TAP, focus_down);
                    CFRelease(focus_down);
                }
                thread::sleep(Duration::from_millis(16));
                if !focus_up.is_null() {
                    CGEventPost(CG_HID_EVENT_TAP, focus_up);
                    CFRelease(focus_up);
                }
                thread::sleep(Duration::from_millis(95));
            }

            let down = CGEventCreateMouseEvent(std::ptr::null(), ev_down, start_pt, cg_btn);
            if !down.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
            thread::sleep(Duration::from_millis(18));

            for i in 1..=steps {
                if stop_flag.load(Ordering::Relaxed) {
                    let up = CGEventCreateMouseEvent(std::ptr::null(), ev_up, last_pt, cg_btn);
                    if !up.is_null() {
                        CGEventPost(CG_HID_EVENT_TAP, up);
                        CFRelease(up);
                    }
                    return Err("Emergency stop".into());
                }
                let t = i as f64 / steps as f64;
                // Smooth ease-in-out cubic so 3D camera inertia feels natural
                let eased = if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                };
                let cx = sx + (ex - sx) * eased;
                let cy = sy + (ey - sy) * eased;
                last_pt = CGPoint { x: cx, y: cy };
                let drag = CGEventCreateMouseEvent(std::ptr::null(), ev_drag, last_pt, cg_btn);
                if !drag.is_null() {
                    CGEventPost(CG_HID_EVENT_TAP, drag);
                    CFRelease(drag);
                }
                if i % 2 == 0 || i == steps {
                    on_step(cx, cy);
                }
                thread::sleep(Duration::from_millis(step_ms));
            }

            let up = CGEventCreateMouseEvent(std::ptr::null(), ev_up, last_pt, cg_btn);
            if !up.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }

            if let Some(orig) = saved_user_pos {
                thread::sleep(Duration::from_millis(35));
                let _ = CGWarpMouseCursorPosition(orig);
                let restore = CGEventCreateMouseEvent(
                    std::ptr::null(),
                    CG_EVENT_MOUSE_MOVED,
                    orig,
                    CG_MOUSE_BUTTON_LEFT,
                );
                if !restore.is_null() {
                    CGEventPost(CG_HID_EVENT_TAP, restore);
                    CFRelease(restore);
                }
            }
        }
        Ok(())
    }

    /// Real native macOS gesture to carry a window across Spaces:
    /// holds left click on the title bar while pressing Ctrl+Right/Left, then releases & restores user cursor.
    pub fn carry_window_to_space(grab_x: f64, grab_y: f64, direction: &str) -> Result<(), String> {
        let saved_user_pos = current_cursor_location();
        let pt = CGPoint { x: grab_x, y: grab_y };
        let arrow_vk: u16 = if direction == "left" { 123 } else { 124 };
        const CG_EVENT_FLAG_MASK_CONTROL: u64 = 1 << 18;

        unsafe {
            let mv = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_MOUSE_MOVED, pt, CG_MOUSE_BUTTON_LEFT);
            if !mv.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, mv);
                CFRelease(mv);
            }
            thread::sleep(Duration::from_millis(35));

            let down = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_LEFT_MOUSE_DOWN, pt, CG_MOUSE_BUTTON_LEFT);
            if !down.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
            thread::sleep(Duration::from_millis(120));

            let kdown = CGEventCreateKeyboardEvent(std::ptr::null(), arrow_vk, true);
            let kup = CGEventCreateKeyboardEvent(std::ptr::null(), arrow_vk, false);
            if !kdown.is_null() {
                CGEventSetFlags(kdown, CG_EVENT_FLAG_MASK_CONTROL);
                CGEventPost(CG_HID_EVENT_TAP, kdown);
                CFRelease(kdown);
            }
            thread::sleep(Duration::from_millis(60));
            if !kup.is_null() {
                CGEventSetFlags(kup, CG_EVENT_FLAG_MASK_CONTROL);
                CGEventPost(CG_HID_EVENT_TAP, kup);
                CFRelease(kup);
            }
            // Wait for macOS Space slide animation to finish carrying the window
            thread::sleep(Duration::from_millis(650));

            let up = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_LEFT_MOUSE_UP, pt, CG_MOUSE_BUTTON_LEFT);
            if !up.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }

            if let Some(orig) = saved_user_pos {
                thread::sleep(Duration::from_millis(45));
                let _ = CGWarpMouseCursorPosition(orig);
                let restore = CGEventCreateMouseEvent(
                    std::ptr::null(),
                    CG_EVENT_MOUSE_MOVED,
                    orig,
                    CG_MOUSE_BUTTON_LEFT,
                );
                if !restore.is_null() {
                    CGEventPost(CG_HID_EVENT_TAP, restore);
                    CFRelease(restore);
                }
            }
        }
        Ok(())
    }

    pub fn hold_key(vk: u16, duration_ms: u64, stop_flag: &AtomicBool) -> Result<(), String> {
        let start = Instant::now();
        let target = Duration::from_millis(duration_ms.clamp(50, 3000));
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), vk, true);
            if !down.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
        }
        let mut last_pulse = Instant::now();
        let mut aborted = false;
        while start.elapsed() < target {
            if stop_flag.load(Ordering::Relaxed) {
                aborted = true;
                break;
            }
            // Re-pulse keyDown every 65 ms so both key-state loops and keydown listeners move smoothly
            if last_pulse.elapsed() >= Duration::from_millis(65) {
                unsafe {
                    let rep = CGEventCreateKeyboardEvent(std::ptr::null(), vk, true);
                    if !rep.is_null() {
                        CGEventPost(CG_HID_EVENT_TAP, rep);
                        CFRelease(rep);
                    }
                }
                last_pulse = Instant::now();
            }
            thread::sleep(Duration::from_millis(20));
        }
        unsafe {
            let up = CGEventCreateKeyboardEvent(std::ptr::null(), vk, false);
            if !up.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }
        }
        if aborted {
            Err("Emergency stop".into())
        } else {
            Ok(())
        }
    }
}

#[cfg(target_os = "windows")]
#[allow(clippy::upper_case_acronyms)]
mod win32_3d {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
    const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
    const KEYEVENTF_SCANCODE: u32 = 0x0008;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MOUSEINPUT {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KEYBDINPUT {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct HARDWAREINPUT {
        u_msg: u32,
        w_param_l: u16,
        w_param_h: u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union INPUT_UNION {
        mi: MOUSEINPUT,
        ki: KEYBDINPUT,
        hi: HARDWAREINPUT,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct INPUT {
        r#type: u32,
        u: INPUT_UNION,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SendInput(c_inputs: u32, p_inputs: *const INPUT, cb_size: i32) -> u32;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn GetCursorPos(lp_point: *mut POINT) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn MapVirtualKeyW(u_code: u32, u_map_type: u32) -> u32;
    }

    fn to_abs(x: f64, y: f64) -> (i32, i32) {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN) as f64;
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN) as f64;
            let vw = (GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) - 1).max(1) as f64;
            let vh = (GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) - 1).max(1) as f64;
            let nx = (((x - vx) * 65535.0) / vw).round() as i32;
            let ny = (((y - vy) * 65535.0) / vh).round() as i32;
            (nx, ny)
        }
    }

    fn send_mouse(dx: i32, dy: i32, flags: u32) {
        let inp = INPUT {
            r#type: INPUT_MOUSE,
            u: INPUT_UNION {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouse_data: 0,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe {
            let _ = SendInput(1, &inp, std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn drag_mouse<F: Fn(f64, f64)>(
        start: (f64, f64),
        end: (f64, f64),
        button: &str,
        duration_ms: u64,
        stop_flag: &AtomicBool,
        on_step: F,
    ) -> Result<(), String> {
        let (sx, sy) = start;
        let (ex, ey) = end;
        let mut orig = POINT { x: 0, y: 0 };
        let has_orig = unsafe { GetCursorPos(&mut orig) != 0 };

        let (down_flag, up_flag) = match button {
            "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        };

        let (ax0, ay0) = to_abs(sx, sy);
        send_mouse(ax0, ay0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
        thread::sleep(Duration::from_millis(20));
        send_mouse(ax0, ay0, down_flag | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
        thread::sleep(Duration::from_millis(18));

        let steps = ((duration_ms / 16).clamp(10, 60)) as usize;
        let step_ms = (duration_ms / steps as u64).max(10);
        let mut last_abs = (ax0, ay0);

        for i in 1..=steps {
            if stop_flag.load(Ordering::Relaxed) {
                send_mouse(last_abs.0, last_abs.1, up_flag | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                return Err("Emergency stop".into());
            }
            let t = i as f64 / steps as f64;
            let eased = if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
            };
            let cx = sx + (ex - sx) * eased;
            let cy = sy + (ey - sy) * eased;
            last_abs = to_abs(cx, cy);
            send_mouse(
                last_abs.0,
                last_abs.1,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            );
            if i % 2 == 0 || i == steps {
                on_step(cx, cy);
            }
            thread::sleep(Duration::from_millis(step_ms));
        }

        send_mouse(last_abs.0, last_abs.1, up_flag | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
        if has_orig {
            thread::sleep(Duration::from_millis(35));
            unsafe {
                let _ = SetCursorPos(orig.x, orig.y);
            }
        }
        Ok(())
    }

    pub fn hold_key(vk: u16, duration_ms: u64, stop_flag: &AtomicBool) -> Result<(), String> {
        let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u16 };
        let send_k = |up: bool| {
            let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
            if scan != 0 {
                flags |= KEYEVENTF_SCANCODE;
            }
            let inp = INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_UNION {
                    ki: KEYBDINPUT {
                        w_vk: vk,
                        w_scan: scan,
                        dw_flags: flags,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            };
            unsafe {
                let _ = SendInput(1, &inp, std::mem::size_of::<INPUT>() as i32);
            }
        };

        let start = Instant::now();
        let target = Duration::from_millis(duration_ms.clamp(50, 3000));
        send_k(false);
        let mut last_pulse = Instant::now();
        let mut aborted = false;
        while start.elapsed() < target {
            if stop_flag.load(Ordering::Relaxed) {
                aborted = true;
                break;
            }
            if last_pulse.elapsed() >= Duration::from_millis(65) {
                send_k(false);
                last_pulse = Instant::now();
            }
            thread::sleep(Duration::from_millis(20));
        }
        send_k(true);
        if aborted {
            Err("Emergency stop".into())
        } else {
            Ok(())
        }
    }
}

fn validate_navigable_http_url(raw: &str) -> Result<&str, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL invalide : vide.".into());
    }
    if trimmed.len() > 2048 {
        return Err("URL invalide : dépasse 2048 caractères.".into());
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("URL invalide : doit commencer par http:// ou https://".into());
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '`')
    {
        return Err("URL invalide : contient des caractères interdits.".into());
    }
    Ok(trimmed)
}

fn validate_remote_image_url(raw: &str) -> Result<&str, String> {
    let url = validate_navigable_http_url(raw)?;
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or("");
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host_raw = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host_raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host == "0.0.0.0"
    {
        return Err("Blocked internal/local image host (SSRF protection).".into());
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let blocked = match ip {
            std::net::IpAddr::V4(v4) => {
                let o = v4.octets();
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_multicast()
                    || v4.is_broadcast()
                    || (o[0] == 100 && (o[1] & 0b1100_0000) == 64)
            }
            std::net::IpAddr::V6(v6) => {
                let seg0 = v6.segments()[0];
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (seg0 & 0xfe00) == 0xfc00
                    || (seg0 & 0xffc0) == 0xfe80
            }
        };
        if blocked {
            return Err("Blocked private/loopback IP address for image fetch (SSRF protection).".into());
        }
    }
    Ok(url)
}

#[cfg(any(target_os = "windows", test))]
fn resolve_windows_close_exe(app_name: &str) -> Result<String, String> {
    let trimmed = app_name.trim();
    if trimmed.is_empty() {
        return Err("Paramètre manquant : nom d'application vide.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    const PROTECTED: &[&str] = &[
        "cluser",
        "cluser.exe",
        "noname-mcp-server",
        "noname-mcp-server.exe",
        "explorer",
        "explorer.exe",
        "dwm",
        "dwm.exe",
        "csrss",
        "csrss.exe",
        "winlogon",
        "winlogon.exe",
        "lsass",
        "lsass.exe",
        "services",
        "services.exe",
        "smss",
        "smss.exe",
        "svchost",
        "svchost.exe",
        "system",
        "wininit",
        "wininit.exe",
    ];
    if PROTECTED.contains(&lower.as_str()) {
        return Err(format!(
            "Sécurité : fermeture refusée pour le processus protégé '{trimmed}'."
        ));
    }

    let mapped = match lower.as_str() {
        "spotify" => Some("Spotify.exe"),
        "music" | "apple music" | "apple musique" | "musique" => Some("AppleMusic.exe"),
        "discord" => Some("Discord.exe"),
        "chrome" | "google chrome" => Some("chrome.exe"),
        "edge" | "microsoft edge" => Some("msedge.exe"),
        "firefox" | "mozilla firefox" => Some("firefox.exe"),
        "brave" => Some("brave.exe"),
        "word" | "microsoft word" => Some("WINWORD.EXE"),
        "excel" | "microsoft excel" => Some("EXCEL.EXE"),
        "powerpoint" | "microsoft powerpoint" => Some("POWERPNT.EXE"),
        "outlook" | "microsoft outlook" => Some("OUTLOOK.EXE"),
        "notepad" | "bloc-notes" => Some("Notepad.exe"),
        "calculator" | "calculatrice" | "calc" => Some("CalculatorApp.exe"),
        "vscode" | "vs code" | "visual studio code" | "code" => Some("Code.exe"),
        "paint" | "mspaint" => Some("mspaint.exe"),
        "terminal" | "windows terminal" => Some("WindowsTerminal.exe"),
        "vlc" => Some("vlc.exe"),
        "obs" | "obs studio" => Some("obs64.exe"),
        "blender" => Some("blender.exe"),
        "fl studio" => Some("FL64.exe"),
        "photoshop" | "adobe photoshop" => Some("Photoshop.exe"),
        "slack" => Some("slack.exe"),
        "notion" => Some("Notion.exe"),
        "obsidian" => Some("Obsidian.exe"),
        "figma" => Some("Figma.exe"),
        _ => None,
    };
    if let Some(exe) = mapped {
        return Ok(exe.to_string());
    }

    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!(
            "Nom de processus Windows invalide : '{trimmed}'."
        ));
    }
    let candidate = if lower.ends_with(".exe") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.exe")
    };
    if PROTECTED.contains(&candidate.to_ascii_lowercase().as_str()) {
        return Err(format!(
            "Sécurité : fermeture refusée pour le processus protégé '{candidate}'."
        ));
    }
    Ok(candidate)
}

#[cfg(test)]
mod common_tests {
    use super::{
        is_dangerous_click_label, is_sensitive_field_label, looks_like_clipboard_secret,
        macos_virtual_keycode, normalize_typed_text, windows_virtual_keycode,
    };

    #[test]
    fn clipboard_secret_detector_redacts_keys_and_cards() {
        assert!(looks_like_clipboard_secret("sk-proj-1234567890abcdef"));
        assert!(looks_like_clipboard_secret("AIzaSyD1234567890"));
        assert!(looks_like_clipboard_secret("4111 2222 3333 4444"));
        assert!(looks_like_clipboard_secret("-----BEGIN RSA PRIVATE KEY-----\nabc"));
        assert!(!looks_like_clipboard_secret("Alan Turing was a pioneer of computer science."));
        assert!(!looks_like_clipboard_secret("Order #12345 shipped today"));
    }

    #[test]
    fn base64_image_data_url_decodes_cleanly() {
        let decoded = super::fetch_image_bytes("data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!(&decoded[0..4], &[0x89, b'P', b'N', b'G']);
        assert_eq!(super::encode_base64_bytes(&decoded), "iVBORw0KGgo=");
        assert!(super::fetch_image_bytes("javascript:alert(1)").is_err());
    }

    #[test]
    fn dock_icon_matcher_finds_fr_and_en_apps() {
        let sample = "Finder|1838,80,72,56\nSpotify|1838,417,72,56\nMusique|1838,473,72,56\nRéglages\u{00A0}Système|1838,361,72,56\nMicrosoft Word|1838,667,72,56\n";
        let (lbl, rect) = super::match_dock_icon_entry(sample, "Music", "apple musique").unwrap();
        assert_eq!(lbl, "Musique");
        assert_eq!(rect.x, 1838.0);
        assert_eq!(rect.y, 473.0);

        let (lbl2, _) = super::match_dock_icon_entry(sample, "System Settings", "settings").unwrap();
        assert_eq!(lbl2, "Réglages Système");

        let (lbl3, _) = super::match_dock_icon_entry(sample, "Spotify", "spotify").unwrap();
        assert_eq!(lbl3, "Spotify");
        assert!(super::match_dock_icon_entry(sample, "Photoshop", "photoshop").is_none());
    }

    #[test]
    fn key_mappings_cover_3d_navigation_keys() {
        for k in ["w", "a", "s", "d", "q", "e", "up", "down", "left", "right", "space", "shift"] {
            assert!(macos_virtual_keycode(k).is_some(), "missing macOS vk for {k}");
            assert!(windows_virtual_keycode(k).is_some(), "missing Windows vk for {k}");
        }
        assert!(macos_virtual_keycode("unknown_key_xyz").is_none());
    }

    #[test]
    fn monitor_lookup_handles_multi_screen_and_negative_coords() {
        let screens = vec![
            crate::MonitorDto {
                index: 1,
                name: "Built-in".into(),
                x: 0,
                y: 0,
                width: 1512,
                height: 982,
                scale_factor: 2.0,
                is_primary: true,
            },
            crate::MonitorDto {
                index: 2,
                name: "External Left".into(),
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
                scale_factor: 1.0,
                is_primary: false,
            },
        ];
        assert_eq!(crate::find_monitor_for_point(&screens, 500.0, 400.0).unwrap().index, 1);
        assert_eq!(crate::find_monitor_for_point(&screens, -800.0, 500.0).unwrap().index, 2);
    }

    #[test]
    fn normalize_typed_text_unescapes_literal_newlines_and_tabs() {
        assert_eq!(
            normalize_typed_text("Titre\\n\\nParagraphe 1\\n\\tPuce"),
            "Titre\n\nParagraphe 1\n    Puce"
        );
        assert_eq!(normalize_typed_text("A\r\nB\\r\\nC"), "A\nB\nC");
    }

    #[test]
    fn normalize_typed_text_preserves_windows_paths_with_t_n_r() {
        let p1 = r"C:\Users\elies\Documents\Cluser_E2E_Test\test_cluser.docx";
        assert_eq!(normalize_typed_text(p1), p1);
        let p2 = r"C:\new\repo\target\notes.txt";
        assert_eq!(normalize_typed_text(p2), p2);
        let p3 = r"\\fileserver\temp\notes.md";
        assert_eq!(normalize_typed_text(p3), p3);
    }

    #[test]
    fn extract_app_name_arg_accepts_common_llm_aliases() {
        assert_eq!(
            super::extract_app_name_arg(&serde_json::json!({ "name": "  Notepad  " })).unwrap(),
            "Notepad"
        );
        assert_eq!(
            super::extract_app_name_arg(&serde_json::json!({ "app_name": "Calculator" })).unwrap(),
            "Calculator"
        );
        assert_eq!(
            super::extract_app_name_arg(&serde_json::json!({ "app": "Chrome" })).unwrap(),
            "Chrome"
        );
        assert_eq!(
            super::extract_app_name_arg(&serde_json::json!({ "application": "VS Code" })).unwrap(),
            "VS Code"
        );
        assert!(super::extract_app_name_arg(&serde_json::json!({})).is_err());
        assert!(super::extract_app_name_arg(&serde_json::json!({ "app": "   " })).is_err());
    }

    #[test]
    fn native_safety_guards_block_payments_and_passwords() {
        assert!(is_dangerous_click_label("Acheter cet article"));
        assert!(is_dangerous_click_label("Place Your Order"));
        assert!(is_dangerous_click_label("Supprimer mon compte"));
        assert!(!is_dangerous_click_label("Ajouter au panier"));
        assert!(!is_dangerous_click_label("Rechercher"));

        assert!(is_sensitive_field_label("Mot de passe"));
        assert!(is_sensitive_field_label("Credit card number"));
        assert!(is_sensitive_field_label("Code 2FA / OTP"));
        assert!(!is_sensitive_field_label("Rechercher sur Wikipédia"));
    }

    #[test]
    fn window_layout_engine_tiles_primary_and_negative_monitors() {
        let left = super::compute_window_layout_rect(0.0, 0.0, 1920.0, 1080.0, "left", 28.0, 6.0).unwrap();
        assert_eq!((left.x, left.y, left.w, left.h), (0.0, 28.0, 960.0, 1046.0));

        let right = super::compute_window_layout_rect(0.0, 0.0, 1920.0, 1080.0, "right", 28.0, 6.0).unwrap();
        assert_eq!((right.x, right.y, right.w, right.h), (960.0, 28.0, 960.0, 1046.0));

        let br = super::compute_window_layout_rect(-1470.0, -100.0, 1470.0, 956.0, "bottom_right", 28.0, 0.0).unwrap();
        assert_eq!(br.x, -735.0);
        assert_eq!(br.y, -100.0 + 28.0 + 464.0);
        assert_eq!((br.w, br.h), (735.0, 464.0));

        let center = super::compute_window_layout_rect(0.0, 0.0, 1920.0, 1080.0, "center", 0.0, 48.0).unwrap();
        assert!(center.x > 100.0 && center.w < 1920.0 && center.h < 1032.0);
        assert!(super::compute_window_layout_rect(0.0, 0.0, 1920.0, 1080.0, "invalid_xyz", 0.0, 0.0).is_none());
    }

    #[test]
    fn window_placement_policy_classifies_apps_accurately() {
        use super::{
            classify_app_window_placement, compute_natural_anchor_position,
            format_bounds_outcome_note, is_quarter_window_layout, is_resize_window_layout,
            WindowBoundsOutcome, WindowPlacementPolicy,
        };

        assert_eq!(classify_app_window_placement("Calculator"), WindowPlacementPolicy::FixedUtility);
        assert_eq!(classify_app_window_placement("Calculatrice"), WindowPlacementPolicy::FixedUtility);
        assert_eq!(classify_app_window_placement("Spotlight"), WindowPlacementPolicy::FixedUtility);

        assert_eq!(classify_app_window_placement("FL Studio"), WindowPlacementPolicy::PreferLarge);
        assert_eq!(classify_app_window_placement("Blender"), WindowPlacementPolicy::PreferLarge);
        assert_eq!(classify_app_window_placement("Adobe Photoshop"), WindowPlacementPolicy::PreferLarge);
        assert_eq!(classify_app_window_placement("Xcode"), WindowPlacementPolicy::PreferLarge);

        assert_eq!(classify_app_window_placement("Google Chrome"), WindowPlacementPolicy::Tileable);
        assert_eq!(classify_app_window_placement("Microsoft Word"), WindowPlacementPolicy::Tileable);
        assert_eq!(classify_app_window_placement("Discord"), WindowPlacementPolicy::Tileable);

        assert!(is_quarter_window_layout("bottom_right"));
        assert!(!is_quarter_window_layout("left"));
        assert!(is_resize_window_layout("maximize"));
        assert!(!is_resize_window_layout("focus"));

        let retina = super::UiRect { x: -1470.0, y: -100.0, w: 1470.0, h: 956.0 };
        let (px, py) = compute_natural_anchor_position(&retina, (320.0, 480.0), "right", 28.0, 0.0);
        assert!(px < 0.0 && px > -400.0 && py > -100.0);

        assert!(format_bounds_outcome_note(WindowBoundsOutcome::Resized, 960.0, 1046.0).is_empty());
        assert!(format_bounds_outcome_note(WindowBoundsOutcome::PositionOnly, 960.0, 1046.0).contains("non redimensionnable"));
        assert!(format_bounds_outcome_note(WindowBoundsOutcome::Clamped { actual_w: 940, actual_h: 600 }, 735.0, 464.0).contains("940×600"));
    }

    #[test]
    fn parse_win_hwnd_id_validates_hex_handles() {
        assert_eq!(super::parse_win_hwnd_id("hwnd-1a2b"), Some(0x1a2b));
        assert_eq!(super::parse_win_hwnd_id("0xFF"), Some(0xff));
        assert_eq!(super::parse_win_hwnd_id("hwnd-0"), None);
        assert_eq!(super::parse_win_hwnd_id("invalid"), None);
    }

    #[test]
    fn open_search_routes_spotify_and_flags_unknown_sites() {
        use super::{resolve_open_search_target, SearchTarget};

        assert_eq!(
            resolve_open_search_target("spotify", "Ninho Jefe"),
            SearchTarget::Spotify {
                uri: "spotify:search:Ninho%20Jefe".to_string(),
                web_fallback: "https://open.spotify.com/search/Ninho%20Jefe".to_string(),
            }
        );
        assert_eq!(
            resolve_open_search_target("apple music", "Daft Punk"),
            SearchTarget::AppleMusic
        );
        match resolve_open_search_target("wikipedia", "SpaceX") {
            SearchTarget::Web { url, fallback_from } => {
                assert!(url.contains("fr.wikipedia.org"));
                assert!(fallback_from.is_none());
            }
            other => panic!("unexpected target: {other:?}"),
        }
        match resolve_open_search_target("unknownapp", "Ninho") {
            SearchTarget::Web { url, fallback_from } => {
                assert!(url.contains("google.com/search"));
                assert_eq!(fallback_from.as_deref(), Some("unknownapp"));
            }
            other => panic!("unexpected target: {other:?}"),
        }
    }

    #[test]
    fn stress_test_weird_window_and_search_inputs() {
        use super::{
            classify_app_window_placement, compute_window_layout_rect, resolve_open_search_target,
            SearchTarget, WindowPlacementPolicy,
        };

        // Massive Unicode + emoji query must never panic and must percent-encode cleanly
        let wild_query = "🎧 Ninho & Beyoncé — été 2027 / 100% #top?!";
        match resolve_open_search_target("SPOTIFY", wild_query) {
            SearchTarget::Spotify { uri, web_fallback } => {
                assert!(uri.starts_with("spotify:search:"));
                assert!(!uri.contains(' '));
                assert!(web_fallback.starts_with("https://open.spotify.com/search/"));
            }
            other => panic!("expected Spotify target, got {other:?}"),
        }

        // Empty site / empty query must still produce safe URL
        match resolve_open_search_target("", "   ") {
            SearchTarget::Web { url, fallback_from } => {
                assert!(url.starts_with("https://www.google.com/search?q="));
                assert!(fallback_from.is_none());
            }
            other => panic!("expected Google web target, got {other:?}"),
        }

        // Tiny / degenerate monitor dims must clamp safely without panics or NaN
        let tiny = compute_window_layout_rect(-1470.0, -425.0, 10.0, 10.0, "center", 28.0, 6.0).unwrap();
        assert!(tiny.w.is_finite() && tiny.h.is_finite() && tiny.w >= 320.0 && tiny.h >= 240.0);

        // Weird app names with case/spaces/accents
        assert_eq!(classify_app_window_placement("  CALCULATRICE  "), WindowPlacementPolicy::FixedUtility);
        assert_eq!(classify_app_window_placement("fl studio 2025"), WindowPlacementPolicy::PreferLarge);
        assert_eq!(classify_app_window_placement(""), WindowPlacementPolicy::Tileable);
        assert!(compute_window_layout_rect(0.0, 0.0, 1920.0, 1080.0, "💥", 0.0, 0.0).is_none());
    }

    #[test]
    fn target_app_matcher_handles_aliases_and_rejects_other_apps() {
        assert!(super::target_matches_frontmost("Microsoft Word", "Microsoft Word"));
        assert!(super::target_matches_frontmost("Microsoft Word", "word"));
        assert!(super::target_matches_frontmost("Music", "Apple Music"));
        assert!(super::target_matches_frontmost("Google Chrome", "chrome"));
        assert!(!super::target_matches_frontmost("Discord", "Microsoft Word"));
        assert!(!super::target_matches_frontmost("Cluser", "Microsoft Word"));

        // Auto-Pause on User Interference: trigger only on a DIFFERENT user app, never on Cluser or target itself.
        assert!(super::detect_focus_interference("Antigravity", "Google Chrome"));
        assert!(super::detect_focus_interference("Discord", "Microsoft Word"));
        assert!(!super::detect_focus_interference("Microsoft Word", "word"));
        assert!(!super::detect_focus_interference("Cluser", "Google Chrome"));
        assert!(!super::detect_focus_interference("Cluser — AI Desktop", "Notepad"));
        assert!(!super::detect_focus_interference("", "Google Chrome"));
        // Windows localized FR/EN app pairs
        assert!(super::detect_focus_interference("Discord", "Bloc-notes"));
        assert!(!super::detect_focus_interference("Bloc-notes", "notepad"));
        assert!(!super::detect_focus_interference("Calculatrice", "calc"));
        assert!(!super::detect_focus_interference("Microsoft Edge", "edge"));
    }

    #[test]
    fn normalize_windows_hotkey_maps_cmd_to_ctrl_and_preserves_win() {
        assert_eq!(
            super::normalize_windows_hotkey_keys(&["command".into(), "k".into()]),
            vec!["ctrl", "k"]
        );
        assert_eq!(
            super::normalize_windows_hotkey_keys(&["Cmd".into(), "Option".into(), "v".into()]),
            vec!["ctrl", "alt", "v"]
        );
        assert_eq!(
            super::normalize_windows_hotkey_keys(&["win".into()]),
            vec!["win"]
        );
        assert_eq!(
            super::normalize_windows_hotkey_keys(&["Win".into(), "Ctrl".into(), "D".into()]),
            vec!["Win", "Ctrl", "D"]
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_normalize_image_to_png_converts_webp_and_bmp() {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([24, 160, 255, 255]));
        let mut bmp_buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bmp_buf, image::ImageFormat::Bmp)
            .expect("encode bmp");
        let png_from_bmp =
            super::normalize_image_to_png_bytes(bmp_buf.get_ref()).expect("bmp -> png");
        assert!(png_from_bmp.starts_with(b"\x89PNG\r\n\x1a\n"));

        let mut webp_buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut webp_buf, image::ImageFormat::WebP)
            .expect("encode webp");
        let png_from_webp =
            super::normalize_image_to_png_bytes(webp_buf.get_ref()).expect("webp -> png");
        assert!(png_from_webp.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_monitor_to_screen_rect_applies_dpi_scale() {
        let m = crate::MonitorDto {
            index: 1,
            name: "Laptop".into(),
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
            scale_factor: 1.5,
            is_primary: true,
        };
        let r = super::monitor_to_screen_rect(&m);
        assert_eq!((r.x, r.y, r.w, r.h), (0.0, 0.0, 1920.0, 1080.0));
    }

    #[cfg(any(target_os = "windows", test))]
    #[test]
    fn windows_close_app_resolver_maps_office_apps_and_blocks_system_processes() {
        assert_eq!(super::resolve_windows_close_exe("Excel").unwrap(), "EXCEL.EXE");
        assert_eq!(super::resolve_windows_close_exe("Microsoft PowerPoint").unwrap(), "POWERPNT.EXE");
        assert_eq!(super::resolve_windows_close_exe("VS Code").unwrap(), "Code.exe");
        assert_eq!(super::resolve_windows_close_exe("firefox").unwrap(), "firefox.exe");
        assert_eq!(super::resolve_windows_close_exe("FL Studio").unwrap(), "FL64.exe");
        assert_eq!(super::resolve_windows_close_exe("CustomApp").unwrap(), "CustomApp.exe");

        assert!(super::resolve_windows_close_exe("Cluser").is_err());
        assert!(super::resolve_windows_close_exe("cluser.exe").is_err());
        assert!(super::resolve_windows_close_exe("noname-mcp-server.exe").is_err());
        assert!(super::resolve_windows_close_exe("explorer.exe").is_err());
        assert!(super::resolve_windows_close_exe("dwm").is_err());
        assert!(super::resolve_windows_close_exe("lsass").is_err());
        assert!(super::resolve_windows_close_exe("notepad && calc").is_err());
        assert!(super::resolve_windows_close_exe("   ").is_err());
    }

    #[test]
    fn navigable_http_url_rejects_control_chars_and_non_http() {
        assert_eq!(
            super::validate_navigable_http_url("  https://github.com/touregaming48-prog/Cluser  ").unwrap(),
            "https://github.com/touregaming48-prog/Cluser"
        );
        assert!(super::validate_navigable_http_url("file:///C:/Windows/System32").is_err());
        assert!(super::validate_navigable_http_url("javascript:alert(1)").is_err());
        assert!(super::validate_navigable_http_url("https://example.com/a b").is_err());
        assert!(super::validate_navigable_http_url("https://example.com/\"bad").is_err());
        assert!(super::validate_navigable_http_url("https://example.com/\nbad").is_err());
        assert!(super::validate_navigable_http_url(&format!("https://a.com/{}", "x".repeat(2050))).is_err());
    }

    #[test]
    fn remote_image_url_blocks_loopback_and_private_ssrf_targets() {
        assert!(super::validate_remote_image_url("https://upload.wikimedia.org/wikipedia/a.png").is_ok());
        assert!(super::validate_remote_image_url("https://8.8.8.8/img.png").is_ok());
        assert!(super::validate_remote_image_url("http://127.0.0.1:47890/secret").is_err());
        assert!(super::validate_remote_image_url("http://localhost:11434/api/tags").is_err());
        assert!(super::validate_remote_image_url("http://169.254.169.254/latest/meta-data").is_err());
        assert!(super::validate_remote_image_url("http://10.0.0.1/internal.png").is_err());
        assert!(super::validate_remote_image_url("http://192.168.1.10/router.png").is_err());
        assert!(super::validate_remote_image_url("http://100.64.0.1/cgnat.png").is_err());
        assert!(super::validate_remote_image_url("http://[::1]:8080/x.png").is_err());
        assert!(super::validate_remote_image_url("http://[fe80::1]/x.png").is_err());
        assert!(super::validate_remote_image_url("http://printer.local/logo.png").is_err());
        assert!(super::validate_remote_image_url("https://user@127.0.0.1/a.png").is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_list_formatter_deduplicates_uwp_frames_and_skips_shell_chrome() {
        use noname_os_adapter::WindowInfo;
        use noname_protocol::Rect;
        let wins = vec![
            WindowInfo {
                id: "1".into(),
                title: "Cluser — AI Desktop".into(),
                bounds: Rect { x: 0, y: 0, w: 1200, h: 800 },
                is_foreground: true,
            },
            WindowInfo {
                id: "2".into(),
                title: "Paramètres".into(),
                bounds: Rect { x: 10, y: 10, w: 900, h: 700 },
                is_foreground: false,
            },
            WindowInfo {
                id: "3".into(),
                title: "Paramètres".into(),
                bounds: Rect { x: 20, y: 20, w: 900, h: 700 },
                is_foreground: false,
            },
            WindowInfo {
                id: "4".into(),
                title: "Expérience d’entrée Windows".into(),
                bounds: Rect { x: 0, y: 0, w: 1920, h: 1080 },
                is_foreground: false,
            },
            WindowInfo {
                id: "5".into(),
                title: "Program Manager".into(),
                bounds: Rect { x: 0, y: 0, w: 1920, h: 1080 },
                is_foreground: false,
            },
        ];
        let out = super::DesktopExecutor::format_windows_list_deduped(&wins);
        assert!(out.contains("Cluser — AI Desktop"));
        assert_eq!(out.matches("Paramètres").count(), 1, "got: {out}");
        assert!(!out.contains("Program Manager"), "got: {out}");
        assert!(!out.contains("Expérience"), "got: {out}");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn macos_perception_helper_is_compiled_by_build_script() {
        let bin = env!("NONAME_MACOS_PERCEPTION_BIN");
        assert!(
            std::path::Path::new(bin).is_file(),
            "Le helper compilé noname-macos-perception doit exister à {bin}"
        );
    }
}
