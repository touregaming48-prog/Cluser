//! Implémentation Windows (prioritaire) — UI Automation (`IUIAutomation`) + `SendInput`.
//!
//! Prochaines étapes (Dev 1) :
//! 1. Ajouter la crate `windows` (features: `Win32_UI_Accessibility`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`).
//! 2. Lire la fenêtre active via `GetForegroundWindow` + `IUIAutomation::ElementFromHandle`.
//! 3. Parcourir l'arbre filtré (`ControlViewWalker`) pour extraire uniquement les éléments interactifs + `CurrentBoundingRectangle`.
//! 4. Implémenter `click_point`, `type_text`, `press_hotkey` via `SendInput`.

use crate::{MouseButton, OsAdapter, ScrollDirection};
use noname_protocol::{Rect, UiSnapshot};

#[derive(Default)]
pub struct WindowsAdapter;

impl OsAdapter for WindowsAdapter {
    fn snapshot_active_window(&mut self, _max_depth: usize) -> Result<UiSnapshot, String> {
        Err("Windows UI Automation adapter not implemented yet — run with --mock or implement core/os-adapter/src/windows.rs".into())
    }

    fn click_point(&mut self, _x: i32, _y: i32, _button: MouseButton, _double_click: bool) -> Result<(), String> {
        Err("Windows SendInput click not implemented yet".into())
    }

    fn type_text(&mut self, _text: &str, _submit: bool) -> Result<(), String> {
        Err("Windows SendInput type_text not implemented yet".into())
    }

    fn press_hotkey(&mut self, _keys: &[String]) -> Result<(), String> {
        Err("Windows SendInput hotkey not implemented yet".into())
    }

    fn scroll(&mut self, _target: Option<Rect>, _direction: ScrollDirection, _amount: u32) -> Result<(), String> {
        Err("Windows SendInput scroll not implemented yet".into())
    }

    fn launch_app(&mut self, _name: &str, _args: &[String]) -> Result<(), String> {
        Err("Windows launch_app not implemented yet".into())
    }
}
