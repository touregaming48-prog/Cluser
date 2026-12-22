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
}
