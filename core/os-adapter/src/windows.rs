//! Implémentation Windows (prioritaire) — UI Automation (`IUIAutomation`) + `SendInput`.
//!
//! État :
//! - [x] A1 : lecture de la fenêtre active via `GetForegroundWindow` + `IUIAutomation` avec cache de sous-arbre (`TreeScope_Subtree`),
//!   parcours filtré (`ControlViewCondition`) et extraction rôle / nom / valeur / rectangle.
//! - [ ] A2 : `click_point`, `type_text`, `press_hotkey`, `scroll` via `SendInput`.

use crate::{MouseButton, OsAdapter, ScrollDirection};
use noname_protocol::{Rect, UiNode, UiRole, UiSnapshot};
use windows::core::BSTR;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// Nombre maximal de nœuds renvoyés dans un snapshot (garde-fou tokens).
const MAX_NODES: usize = 300;
/// Longueur maximale d'un nom d'élément (en caractères).
const MAX_NAME_CHARS: usize = 80;
/// Longueur maximale d'une valeur (champ texte, document…) en caractères.
const MAX_VALUE_CHARS: usize = 200;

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

    /// Construit la requête de cache UIA (1 seul appel COM par élément au lieu de 7–8).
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
                // Un texte sans contenu n'apporte rien à l'IA.
                let useful = !(role == UiRole::Text && name.is_empty());
                if visible && useful {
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

impl OsAdapter for WindowsAdapter {
    fn snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String> {
        let automation = self.automation()?;
        let cache_req = self.cache_request()?;
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Err("Aucune fenêtre active (GetForegroundWindow a renvoyé NULL)".into());
            }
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

            let mut walk = Walk {
                max_depth: max_depth.max(1),
                nodes: Vec::new(),
            };
            walk.visit_children(&root, 1);

            Ok(UiSnapshot {
                window_id: format!("hwnd-{:x}", hwnd.0 as usize),
                window_title: truncate_chars(&window_title, MAX_NAME_CHARS),
                bounds,
                nodes: walk.nodes,
            })
        }
    }

    fn click_point(
        &mut self,
        _x: i32,
        _y: i32,
        _button: MouseButton,
        _double_click: bool,
    ) -> Result<(), String> {
        Err("Windows SendInput click not implemented yet".into())
    }

    fn type_text(&mut self, _text: &str, _submit: bool) -> Result<(), String> {
        Err("Windows SendInput type_text not implemented yet".into())
    }

    fn press_hotkey(&mut self, _keys: &[String]) -> Result<(), String> {
        Err("Windows SendInput hotkey not implemented yet".into())
    }

    fn scroll(
        &mut self,
        _target: Option<Rect>,
        _direction: ScrollDirection,
        _amount: u32,
    ) -> Result<(), String> {
        Err("Windows SendInput scroll not implemented yet".into())
    }

    fn launch_app(&mut self, _name: &str, _args: &[String]) -> Result<(), String> {
        Err("Windows launch_app not implemented yet".into())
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
