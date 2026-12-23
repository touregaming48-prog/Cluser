use crate::{
    encode_base64, format_desktop_list, DesktopAction, DesktopInfo, MouseButton, OsAdapter,
    RegionCapture, ScrollDirection, WindowInfo, MAX_REGION_CAPTURE_DIM,
};
use noname_protocol::{Rect, UiNode, UiRole, UiSnapshot};

/// Adaptateur simulé permettant de tester le serveur MCP et l'UI en parallèle sur Windows et macOS.
pub struct MockAdapter {
    editor_text: String,
    saved_banner: bool,
    desktops: Vec<DesktopInfo>,
    next_desktop_id: usize,
}

impl Default for MockAdapter {
    fn default() -> Self {
        Self {
            editor_text: String::new(),
            saved_banner: false,
            desktops: vec![DesktopInfo {
                id: "desktop-1".into(),
                index: 0,
                name: "Bureau 1".into(),
                is_current: true,
            }],
            next_desktop_id: 2,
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
                bounds: Rect {
                    x: 40,
                    y: 90,
                    w: 720,
                    h: 420,
                },
            },
            UiNode {
                id: 2,
                role: UiRole::Btn,
                name: "Enregistrer".into(),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: 660,
                    y: 30,
                    w: 100,
                    h: 32,
                },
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
                bounds: Rect {
                    x: 40,
                    y: 36,
                    w: 200,
                    h: 24,
                },
            });
        }

        Ok(UiSnapshot {
            window_id: "mock-notepad".into(),
            window_title: "Notepad (Mock)".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 1280,
                h: 720,
            },
            nodes,
        })
    }

    fn click_point(
        &mut self,
        x: i32,
        y: i32,
        _button: MouseButton,
        _double_click: bool,
    ) -> Result<(), String> {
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

    fn scroll(
        &mut self,
        _target: Option<Rect>,
        _direction: ScrollDirection,
        _amount: u32,
    ) -> Result<(), String> {
        Ok(())
    }

    fn launch_app(&mut self, _name: &str, _args: &[String]) -> Result<(), String> {
        Ok(())
    }

    fn manage_desktop(
        &mut self,
        action: DesktopAction,
        desktop_id: Option<&str>,
    ) -> Result<String, String> {
        let find_idx = |desktops: &[DesktopInfo], target: &str| -> Option<usize> {
            let trimmed = target.trim();
            if let Ok(num) = trimmed.parse::<usize>() {
                if num >= 1 && num <= desktops.len() {
                    return Some(num - 1);
                }
            }
            let lower = trimmed.to_ascii_lowercase();
            desktops.iter().position(|d| {
                d.id.eq_ignore_ascii_case(&lower) || d.name.eq_ignore_ascii_case(&lower)
            })
        };

        let reindex = |desktops: &mut Vec<DesktopInfo>| {
            for (i, d) in desktops.iter_mut().enumerate() {
                d.index = i;
            }
        };

        match action {
            DesktopAction::List => Ok(format_desktop_list(&self.desktops)),
            DesktopAction::Create => {
                for d in &mut self.desktops {
                    d.is_current = false;
                }
                let num = self.next_desktop_id;
                self.next_desktop_id += 1;
                self.desktops.push(DesktopInfo {
                    id: format!("desktop-{num}"),
                    index: self.desktops.len(),
                    name: format!("Bureau {num}"),
                    is_current: true,
                });
                reindex(&mut self.desktops);
                Ok(format!(
                    "Created dedicated desktop\n{}",
                    format_desktop_list(&self.desktops)
                ))
            }
            DesktopAction::Switch => {
                let target = desktop_id.ok_or_else(|| {
                    "Paramètre requis : desktop_id pour action='switch'".to_string()
                })?;
                let idx = find_idx(&self.desktops, target)
                    .ok_or_else(|| format!("Bureau introuvable : '{target}'"))?;
                for (i, d) in self.desktops.iter_mut().enumerate() {
                    d.is_current = i == idx;
                }
                Ok(format_desktop_list(&self.desktops))
            }
            DesktopAction::Close => {
                if self.desktops.len() <= 1 {
                    return Err("Impossible de fermer le dernier bureau".into());
                }
                let idx = match desktop_id {
                    Some(target) => find_idx(&self.desktops, target)
                        .ok_or_else(|| format!("Bureau introuvable : '{target}'"))?,
                    None => self.desktops.iter().position(|d| d.is_current).unwrap_or(0),
                };
                let was_current = self.desktops[idx].is_current;
                self.desktops.remove(idx);
                reindex(&mut self.desktops);
                if was_current {
                    let fallback = idx.saturating_sub(1).min(self.desktops.len() - 1);
                    self.desktops[fallback].is_current = true;
                }
                Ok(format_desktop_list(&self.desktops))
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
        Ok(RegionCapture {
            mime_type: "image/bmp".into(),
            width: region.w,
            height: region.h,
            base64_data: encode_base64(b"BMmock"),
        })
    }

    fn list_windows(&mut self) -> Result<Vec<WindowInfo>, String> {
        Ok(vec![
            WindowInfo {
                id: "mock-notepad".into(),
                title: "Notepad (Mock)".into(),
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 1280,
                    h: 720,
                },
                is_foreground: true,
            },
            WindowInfo {
                id: "mock-browser".into(),
                title: "Docs - Mock Browser".into(),
                bounds: Rect {
                    x: -1280,
                    y: 0,
                    w: 1280,
                    h: 720,
                },
                is_foreground: false,
            },
        ])
    }

    fn snapshot_window(&mut self, window_id: &str, max_depth: usize) -> Result<UiSnapshot, String> {
        let trimmed = window_id.trim();
        if trimmed.is_empty() {
            return self.snapshot_active_window(max_depth);
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower == "mock-notepad" || "notepad (mock)".contains(&lower) {
            return self.snapshot_active_window(max_depth);
        }
        if lower == "mock-browser" || "docs - mock browser".contains(&lower) {
            return Ok(UiSnapshot {
                window_id: "mock-browser".into(),
                window_title: "Docs - Mock Browser".into(),
                bounds: Rect {
                    x: -1280,
                    y: 0,
                    w: 1280,
                    h: 720,
                },
                nodes: vec![
                    UiNode {
                        id: 1,
                        role: UiRole::Input,
                        name: "Barre d'adresse".into(),
                        value: Some("https://docs.example.com".into()),
                        enabled: true,
                        focused: false,
                        bounds: Rect {
                            x: -1240,
                            y: 40,
                            w: 800,
                            h: 32,
                        },
                    },
                    UiNode {
                        id: 2,
                        role: UiRole::Btn,
                        name: "Rechercher".into(),
                        value: None,
                        enabled: true,
                        focused: false,
                        bounds: Rect {
                            x: -420,
                            y: 40,
                            w: 100,
                            h: 32,
                        },
                    },
                ],
            });
        }
        Err(format!("Fenêtre introuvable : '{trimmed}'"))
    }
}
