pub mod mock;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

use noname_protocol::{Rect, UiSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopAction {
    Create,
    List,
    Switch,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopInfo {
    pub id: String,
    pub index: usize,
    pub name: String,
    pub is_current: bool,
}

pub fn format_desktop_list(desktops: &[DesktopInfo]) -> String {
    let mut out = format!("DESKTOPS ({})\n", desktops.len());
    for d in desktops {
        let marker = if d.is_current { " *" } else { "" };
        out.push_str(&format!(
            "[{}] {} ({}){}\n",
            d.index + 1,
            d.name,
            d.id,
            marker
        ));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedApp {
    pub pid: u32,
    pub name: String,
    pub desktop_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopSessionState {
    pub user_desktop_id: Option<String>,
    pub ai_desktop_id: Option<String>,
    pub tracked_apps: Vec<TrackedApp>,
}

pub fn format_desktop_session_summary(state: &DesktopSessionState) -> String {
    if state.ai_desktop_id.is_none() && state.tracked_apps.is_empty() {
        return String::new();
    }
    let ai = state.ai_desktop_id.as_deref().unwrap_or("-");
    let user = state.user_desktop_id.as_deref().unwrap_or("-");
    let apps = if state.tracked_apps.is_empty() {
        "none".to_string()
    } else {
        state
            .tracked_apps
            .iter()
            .map(|a| format!("{}(pid={})", a.name, a.pid))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "SESSION ai_desktop={ai} user_desktop={user} tracked_apps({}): {apps}\n",
        state.tracked_apps.len()
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: String,
    pub title: String,
    pub bounds: Rect,
    pub is_foreground: bool,
}

fn sanitize_window_title(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(128));
    let mut prev_space = false;
    for ch in raw.chars() {
        let mapped = match ch {
            '\r' | '\n' | '\t' => ' ',
            c if c.is_control() => ' ',
            '"' => '\'',
            c => c,
        };
        if mapped.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(mapped);
            prev_space = false;
        }
    }
    let trimmed = cleaned.trim_end();
    if trimmed.chars().count() > 120 {
        let mut out: String = trimmed.chars().take(119).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

pub fn format_window_list(windows: &[WindowInfo]) -> String {
    let mut out = format!("WINDOWS ({})\n", windows.len());
    for w in windows {
        let marker = if w.is_foreground { " *" } else { "" };
        out.push_str(&format!(
            "[{}] \"{}\" ({},{},{}x{}){}\n",
            w.id,
            sanitize_window_title(&w.title),
            w.bounds.x,
            w.bounds.y,
            w.bounds.w,
            w.bounds.h,
            marker
        ));
    }
    out
}

/// Taille maximale autorisée par côté pour une capture de zone ciblée (anti screenshot plein écran).
pub const MAX_REGION_CAPTURE_DIM: u32 = 640;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionCapture {
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub base64_data: String,
}

/// Encodage Base64 RFC 4648 sans dépendance externe.
pub fn encode_base64(bytes: &[u8]) -> String {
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

/// Contrat unique implémenté par chaque OS (Windows en priorité, macOS ensuite, Mock pour tests).
pub trait OsAdapter {
    fn snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String>;
    fn click_point(
        &mut self,
        x: i32,
        y: i32,
        button: MouseButton,
        double_click: bool,
    ) -> Result<(), String>;
    fn type_text(&mut self, text: &str, submit: bool) -> Result<(), String>;
    fn press_hotkey(&mut self, keys: &[String]) -> Result<(), String>;
    fn scroll(
        &mut self,
        target: Option<Rect>,
        direction: ScrollDirection,
        amount: u32,
    ) -> Result<(), String>;
    fn launch_app(&mut self, name: &str, args: &[String]) -> Result<(), String>;

    fn manage_desktop(
        &mut self,
        action: DesktopAction,
        desktop_id: Option<&str>,
    ) -> Result<String, String> {
        let _ = (action, desktop_id);
        Err("manage_desktop not supported on this platform yet".into())
    }

    fn capture_region(&mut self, region: Rect) -> Result<RegionCapture, String> {
        let _ = region;
        Err("capture_region not supported on this platform yet".into())
    }

    fn list_windows(&mut self) -> Result<Vec<WindowInfo>, String> {
        Err("list_windows not supported on this platform yet".into())
    }

    fn snapshot_window(&mut self, window_id: &str, max_depth: usize) -> Result<UiSnapshot, String> {
        let _ = (window_id, max_depth);
        Err("snapshot_window not supported on this platform yet".into())
    }

    fn desktop_session_state(&self) -> DesktopSessionState {
        DesktopSessionState::default()
    }

    fn return_to_user_desktop(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn cleanup_desktop_session(&mut self, close_ai_desktop: bool) -> Result<String, String> {
        let _ = close_ai_desktop;
        Ok("Session bureau déjà propre".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_base64_matches_rfc4648() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(encode_base64(b"BM"), "Qk0=");
    }

    #[test]
    fn format_window_list_marks_foreground_and_negative_bounds() {
        let windows = vec![
            WindowInfo {
                id: "hwnd-1a".into(),
                title: "Bloc-notes".into(),
                bounds: Rect {
                    x: 100,
                    y: 50,
                    w: 800,
                    h: 600,
                },
                is_foreground: true,
            },
            WindowInfo {
                id: "hwnd-2b".into(),
                title: "Navigateur".into(),
                bounds: Rect {
                    x: -1920,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                is_foreground: false,
            },
        ];
        let out = format_window_list(&windows);
        assert!(out.starts_with("WINDOWS (2)\n"));
        assert!(out.contains("[hwnd-1a] \"Bloc-notes\" (100,50,800x600) *\n"));
        assert!(out.contains("[hwnd-2b] \"Navigateur\" (-1920,0,1920x1080)\n"));
    }

    #[test]
    fn format_window_list_sanitizes_newlines_and_quotes() {
        let long_title = format!("Line1\r\n[99] \"Spoof\"\t\x07{}", "A".repeat(140));
        let windows = vec![WindowInfo {
            id: "hwnd-spoof".into(),
            title: long_title,
            bounds: Rect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
            is_foreground: true,
        }];
        let out = format_window_list(&windows);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "must not inject extra lines: {out}");
        assert!(lines[1].starts_with("[hwnd-spoof] \"Line1 [99] 'Spoof' A"));
        assert!(lines[1].contains("…\" (0,0,800x600) *"));
    }

    #[test]
    fn format_desktop_session_summary_renders_ai_desktop_and_tracked_apps() {
        let empty = DesktopSessionState::default();
        assert_eq!(format_desktop_session_summary(&empty), "");

        let active = DesktopSessionState {
            user_desktop_id: Some("desktop-1".into()),
            ai_desktop_id: Some("desktop-2".into()),
            tracked_apps: vec![
                TrackedApp {
                    pid: 4000,
                    name: "notepad".into(),
                    desktop_id: Some("desktop-2".into()),
                },
                TrackedApp {
                    pid: 4001,
                    name: "chrome".into(),
                    desktop_id: Some("desktop-2".into()),
                },
            ],
        };
        let summary = format_desktop_session_summary(&active);
        assert_eq!(
            summary,
            "SESSION ai_desktop=desktop-2 user_desktop=desktop-1 tracked_apps(2): notepad(pid=4000), chrome(pid=4001)\n"
        );
    }
}
