//! Implémentation macOS (Phase 4) — Accessibility API (`AXUIElement`) + `CGEvent`.

use crate::{MouseButton, OsAdapter, ScrollDirection};
use noname_protocol::{Rect, UiSnapshot};

#[derive(Default)]
pub struct MacosAdapter;

impl OsAdapter for MacosAdapter {
    fn snapshot_active_window(&mut self, _max_depth: usize) -> Result<UiSnapshot, String> {
        Err("macOS AXUIElement adapter planned for Phase 4 — run with --mock for development".into())
    }

    fn click_point(&mut self, _x: i32, _y: i32, _button: MouseButton, _double_click: bool) -> Result<(), String> {
        Err("macOS CGEvent click planned for Phase 4".into())
    }

    fn type_text(&mut self, _text: &str, _submit: bool) -> Result<(), String> {
        Err("macOS CGEvent type_text planned for Phase 4".into())
    }

    fn press_hotkey(&mut self, _keys: &[String]) -> Result<(), String> {
        Err("macOS CGEvent hotkey planned for Phase 4".into())
    }

    fn scroll(&mut self, _target: Option<Rect>, _direction: ScrollDirection, _amount: u32) -> Result<(), String> {
        Err("macOS CGEvent scroll planned for Phase 4".into())
    }

    fn launch_app(&mut self, _name: &str, _args: &[String]) -> Result<(), String> {
        Err("macOS launch_app planned for Phase 4".into())
    }
}
