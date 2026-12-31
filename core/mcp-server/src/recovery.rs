//! Moteur de reprise automatique & self-healing (A10).
//!
//! Permet de ré-ancrer rapidement un élément par `(role, name)` (et proximité spatiale)
//! lorsqu'une fenêtre bouge ou que l'arbre UIA/DOM rafraîchit, et de produire des erreurs
//! structurées avec un mini-delta compact lorsque l'élément a réellement disparu.

use noname_protocol::{format_compact, format_delta, Rect, UiNode, UiRole, UiSnapshot};
use std::collections::HashMap;

/// Nombre maximal de lignes du mini-delta joint à une erreur `RECOVERY_FAILED`.
const MAX_RECOVERY_DELTA_LINES: usize = 25;

/// Distance de Manhattan maximale (en pixels) pour ré-ancrer un élément sans nom.
const MAX_UNNAMED_REANCHOR_DISTANCE: i64 = 200;

/// Borne mémoire pour les sessions MCP longues (24/7).
const MAX_ANCHOR_HISTORY: usize = 1024;

/// Longueur maximale du nom d'ancre affiché dans l'en-tête `RECOVERY_FAILED`.
const MAX_RECOVERY_ANCHOR_NAME_CHARS: usize = 120;

fn sanitize_header_text(raw: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        let mapped = if ch.is_control() || matches!(ch, '\r' | '\n' | '\t') {
            ' '
        } else if ch == '"' {
            '\''
        } else {
            ch
        };
        if mapped.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(mapped);
            last_space = false;
        }
    }
    let trimmed = out.trim_end();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut clipped: String = trimmed.chars().take(max_chars).collect();
    clipped.push('…');
    clipped
}

/// Empreinte légère d'un nœud UI déjà observé (jamais de valeur texte saisie).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeAnchor {
    pub role: UiRole,
    pub name: String,
    pub bounds: Rect,
}

/// Mémoire des derniers ancres observés par `id` pour pouvoir ré-ancrer même si l'ID a disparu.
#[derive(Default)]
pub struct AnchorHistory {
    anchors: HashMap<u32, NodeAnchor>,
}

impl AnchorHistory {
    pub fn record_snapshot(&mut self, snap: &UiSnapshot) {
        if self.anchors.len().saturating_add(snap.nodes.len()) > MAX_ANCHOR_HISTORY {
            self.anchors.clear();
        }
        for node in &snap.nodes {
            self.anchors.insert(
                node.id,
                NodeAnchor {
                    role: node.role.clone(),
                    name: node.name.clone(),
                    bounds: node.bounds,
                },
            );
        }
    }

    pub fn get(&self, id: u32) -> Option<&NodeAnchor> {
        self.anchors.get(&id)
    }
}

fn has_valid_bounds(r: Rect) -> bool {
    r.w > 0 && r.h > 0
}

fn center_distance(a: Rect, b: Rect) -> i64 {
    let (ax, ay) = a.center();
    let (bx, by) = b.center();
    ((ax as i64 - bx as i64).abs()) + ((ay as i64 - by as i64).abs())
}

fn compatible_role(a: &UiRole, b: &UiRole) -> bool {
    a == b
        || matches!(
            (a, b),
            (UiRole::Input, UiRole::Edit)
                | (UiRole::Edit, UiRole::Input)
                | (UiRole::Btn, UiRole::Link)
                | (UiRole::Link, UiRole::Btn)
        )
}

/// Tente de retrouver l'élément correspondant à `anchor` dans une capture fraîche.
/// Priorité : `(même rôle, même nom)` → `(rôle compatible, même nom)` → `(même rôle sans nom proche)`.
/// En cas d'homonymes, préfère un élément actif (`enabled`) puis le plus proche de l'ancienne position.
pub fn reanchor_node(anchor: &NodeAnchor, fresh_nodes: &[UiNode]) -> Option<UiNode> {
    let target_name = anchor.name.trim();
    let pick_best = |candidates: Vec<&UiNode>| -> Option<UiNode> {
        candidates
            .into_iter()
            .min_by_key(|n| (!n.enabled, center_distance(n.bounds, anchor.bounds)))
            .cloned()
    };

    if !target_name.is_empty() {
        let exact_role: Vec<&UiNode> = fresh_nodes
            .iter()
            .filter(|n| {
                has_valid_bounds(n.bounds)
                    && n.role == anchor.role
                    && n.name.trim().eq_ignore_ascii_case(target_name)
            })
            .collect();
        if let Some(best) = pick_best(exact_role) {
            return Some(best);
        }

        let compat_role: Vec<&UiNode> = fresh_nodes
            .iter()
            .filter(|n| {
                has_valid_bounds(n.bounds)
                    && compatible_role(&n.role, &anchor.role)
                    && n.name.trim().eq_ignore_ascii_case(target_name)
            })
            .collect();
        return pick_best(compat_role);
    }

    let nearby_unnamed: Vec<&UiNode> = fresh_nodes
        .iter()
        .filter(|n| {
            has_valid_bounds(n.bounds)
                && n.role == anchor.role
                && center_distance(n.bounds, anchor.bounds) <= MAX_UNNAMED_REANCHOR_DISTANCE
        })
        .collect();
    pick_best(nearby_unnamed)
}

/// Construit une erreur structurée + mini-delta compact pour guider le LLM sans boucler.
pub fn format_recovery_error(
    action: &str,
    id: u32,
    anchor: Option<&NodeAnchor>,
    detail: &str,
    prev: Option<&UiSnapshot>,
    fresh: &UiSnapshot,
) -> String {
    let header = match anchor {
        Some(a) => {
            let safe_name = sanitize_header_text(&a.name, MAX_RECOVERY_ANCHOR_NAME_CHARS);
            format!(
                "RECOVERY_FAILED [action={action}, id={id}, expected={} \"{safe_name}\"]: {detail}",
                a.role.as_short(),
            )
        }
        None => format!("RECOVERY_FAILED [action={action}, id={id}]: {detail}"),
    };

    let raw = match prev {
        Some(p) => format_delta(p, fresh),
        None => format_compact(fresh),
    };
    let lines: Vec<&str> = raw.lines().collect();
    let mini_delta = if lines.len() > MAX_RECOVERY_DELTA_LINES {
        let mut clipped = lines[..MAX_RECOVERY_DELTA_LINES].join("\n");
        clipped.push_str("\n... (tronqué)");
        clipped
    } else {
        raw
    };

    format!(
        "{header}\nRé-ancrage impossible : utilise un nouvel ID valide du mini-delta ci-dessous sans répéter l'ancien appel.\n{mini_delta}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u32, role: UiRole, name: &str, bounds: Rect, enabled: bool) -> UiNode {
        UiNode {
            id,
            role,
            name: name.into(),
            value: None,
            enabled,
            focused: false,
            bounds,
        }
    }

    #[test]
    fn reanchor_finds_moved_node_with_new_id() {
        let anchor = NodeAnchor {
            role: UiRole::Btn,
            name: "Enregistrer".into(),
            bounds: Rect {
                x: 660,
                y: 30,
                w: 100,
                h: 32,
            },
        };
        let fresh = vec![
            node(
                1,
                UiRole::Btn,
                "Annuler",
                Rect {
                    x: 10,
                    y: 10,
                    w: 80,
                    h: 30,
                },
                true,
            ),
            node(
                5,
                UiRole::Btn,
                "enregistrer",
                Rect {
                    x: 900,
                    y: 200,
                    w: 100,
                    h: 32,
                },
                true,
            ),
        ];
        let found = reanchor_node(&anchor, &fresh).expect("should reanchor");
        assert_eq!(found.id, 5);
        assert_eq!(found.bounds.x, 900);
    }

    #[test]
    fn reanchor_disambiguates_duplicate_names_by_enabled_and_proximity() {
        let anchor = NodeAnchor {
            role: UiRole::Btn,
            name: "OK".into(),
            bounds: Rect {
                x: 200,
                y: 200,
                w: 60,
                h: 28,
            },
        };
        let fresh = vec![
            // Le plus proche mais désactivé : doit être écarté au profit d'un bouton actif
            node(
                1,
                UiRole::Btn,
                "OK",
                Rect {
                    x: 205,
                    y: 200,
                    w: 60,
                    h: 28,
                },
                false,
            ),
            node(
                2,
                UiRole::Btn,
                "OK",
                Rect {
                    x: 800,
                    y: 600,
                    w: 60,
                    h: 28,
                },
                true,
            ),
            node(
                3,
                UiRole::Btn,
                "OK",
                Rect {
                    x: 250,
                    y: 210,
                    w: 60,
                    h: 28,
                },
                true,
            ),
        ];
        let found = reanchor_node(&anchor, &fresh).expect("should pick enabled & closest");
        assert_eq!(found.id, 3);
    }

    #[test]
    fn reanchor_supports_compatible_input_edit_role_shift() {
        let anchor = NodeAnchor {
            role: UiRole::Input,
            name: "Recherche".into(),
            bounds: Rect {
                x: 100,
                y: 40,
                w: 300,
                h: 32,
            },
        };
        let fresh = vec![node(
            7,
            UiRole::Edit,
            "Recherche",
            Rect {
                x: 120,
                y: 50,
                w: 320,
                h: 36,
            },
            true,
        )];
        let found = reanchor_node(&anchor, &fresh).expect("compatible role match");
        assert_eq!(found.id, 7);
    }

    #[test]
    fn reanchor_returns_none_when_element_disappeared() {
        let anchor = NodeAnchor {
            role: UiRole::Btn,
            name: "Enregistrer".into(),
            bounds: Rect {
                x: 660,
                y: 30,
                w: 100,
                h: 32,
            },
        };
        let fresh = vec![node(
            1,
            UiRole::Btn,
            "Fermer",
            Rect {
                x: 10,
                y: 10,
                w: 80,
                h: 30,
            },
            true,
        )];
        assert!(reanchor_node(&anchor, &fresh).is_none());
    }

    #[test]
    fn format_recovery_error_includes_structured_header_and_capped_mini_delta() {
        let anchor = NodeAnchor {
            role: UiRole::Btn,
            name: "Enregistrer".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 80,
                h: 30,
            },
        };
        let mut nodes = Vec::new();
        for i in 1..=40 {
            nodes.push(node(
                i,
                UiRole::Btn,
                &format!("Action {i}"),
                Rect {
                    x: 10,
                    y: i as i32 * 30,
                    w: 80,
                    h: 24,
                },
                true,
            ));
        }
        let fresh = UiSnapshot {
            window_id: "w1".into(),
            window_title: "Test".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
            nodes,
        };
        let err = format_recovery_error(
            "click_element",
            2,
            Some(&anchor),
            "Élément disparu",
            None,
            &fresh,
        );
        assert!(err.starts_with(
            "RECOVERY_FAILED [action=click_element, id=2, expected=btn \"Enregistrer\"]: Élément disparu"
        ));
        assert!(err.contains("... (tronqué)"));
    }

    #[test]
    fn anchor_history_bounds_memory_across_long_sessions() {
        let mut history = AnchorHistory::default();
        for batch in 0..10u32 {
            let nodes = (0..200u32)
                .map(|i| {
                    node(
                        batch * 200 + i,
                        UiRole::Btn,
                        &format!("B{batch}-{i}"),
                        Rect {
                            x: 0,
                            y: 0,
                            w: 40,
                            h: 20,
                        },
                        true,
                    )
                })
                .collect();
            let snap = UiSnapshot {
                window_id: "w".into(),
                window_title: "Long".into(),
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 800,
                    h: 600,
                },
                nodes,
            };
            history.record_snapshot(&snap);
            assert!(
                history.anchors.len() <= MAX_ANCHOR_HISTORY,
                "anchors exceeded bound: {}",
                history.anchors.len()
            );
        }
        assert!(history.get(1999).is_some());
    }

    #[test]
    fn format_recovery_error_keeps_header_single_line_for_multiline_anchor_name() {
        let anchor = NodeAnchor {
            role: UiRole::Btn,
            name: "Line1\r\nLine2 \"quoted\"".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 80,
                h: 30,
            },
        };
        let fresh = UiSnapshot {
            window_id: "w1".into(),
            window_title: "Test".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
            nodes: vec![],
        };
        let err = format_recovery_error("click_element", 4, Some(&anchor), "Missing", None, &fresh);
        let first_line = err.lines().next().unwrap_or("");
        assert_eq!(
            first_line,
            "RECOVERY_FAILED [action=click_element, id=4, expected=btn \"Line1 Line2 'quoted'\"]: Missing"
        );
    }
}
