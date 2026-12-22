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

/// Contrat unique implémenté par chaque OS (Windows en priorité, macOS ensuite, Mock pour tests).
pub trait OsAdapter {
    fn snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String>;
    fn click_point(&mut self, x: i32, y: i32, button: MouseButton, double_click: bool) -> Result<(), String>;
    fn type_text(&mut self, text: &str, submit: bool) -> Result<(), String>;
    fn press_hotkey(&mut self, keys: &[String]) -> Result<(), String>;
    fn scroll(&mut self, target: Option<Rect>, direction: ScrollDirection, amount: u32) -> Result<(), String>;
    fn launch_app(&mut self, name: &str, args: &[String]) -> Result<(), String>;
}
