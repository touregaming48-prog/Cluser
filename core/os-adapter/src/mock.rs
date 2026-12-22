use crate::{MouseButton, OsAdapter, ScrollDirection};
use noname_protocol::{Rect, UiNode, UiRole, UiSnapshot};

/// Adaptateur simulé permettant de tester le serveur MCP et l'UI en parallèle sur Windows et macOS.
pub struct MockAdapter {
    editor_text: String,
    saved_banner: bool,
}

impl Default for MockAdapter {
    fn default() -> Self {
        Self {
            editor_text: String::new(),
            saved_banner: false,
        }
    }
}

impl OsAdapter for MockAdapter {
    fn snapshot_active_window(&mut self, _max_depth: usize) -> Result<UiSnapshot, String> {
        let mut nodes = vec![
            UiNode {
                id: 1,
                role: UiRole::Edit,
                name: "Éditeur de texte".into(),
                value: Some(self.editor_text.clone()),
                enabled: true,
                focused: true,
                bounds: Rect { x: 40, y: 90, w: 720, h: 420 },
            },
            UiNode {
                id: 2,
                role: UiRole::Btn,
                name: "Enregistrer".into(),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect { x: 660, y: 30, w: 100, h: 32 },
            },
        ];

        if self.saved_banner {
            nodes.push(UiNode {
                id: 3,
                role: UiRole::Text,
                name: "Fichier enregistré".into(),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect { x: 40, y: 36, w: 200, h: 24 },
            });
        }

        Ok(UiSnapshot {
            window_id: "mock-notepad".into(),
            window_title: "Notepad (Mock)".into(),
            bounds: Rect { x: 0, y: 0, w: 1280, h: 720 },
            nodes,
        })
    }

    fn click_point(&mut self, x: i32, y: i32, _button: MouseButton, _double_click: bool) -> Result<(), String> {
        // Si clic sur le bouton Enregistrer (660..760, 30..62)
        if (660..=760).contains(&x) && (30..=62).contains(&y) {
            self.saved_banner = true;
        }
        Ok(())
    }

    fn type_text(&mut self, text: &str, submit: bool) -> Result<(), String> {
        self.editor_text.push_str(text);
        if submit {
            self.editor_text.push('\n');
        }
        Ok(())
    }

    fn press_hotkey(&mut self, keys: &[String]) -> Result<(), String> {
        if keys.iter().any(|k| k.eq_ignore_ascii_case("s")) {
            self.saved_banner = true;
        }
        Ok(())
    }

    fn scroll(&mut self, _target: Option<Rect>, _direction: ScrollDirection, _amount: u32) -> Result<(), String> {
        Ok(())
    }

    fn launch_app(&mut self, _name: &str, _args: &[String]) -> Result<(), String> {
        Ok(())
    }
}
