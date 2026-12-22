use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn center(&self) -> (i32, i32) {
        (self.x + (self.w as i32) / 2, self.y + (self.h as i32) / 2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiRole {
    Btn,
    Input,
    Edit,
    Link,
    Menu,
    Tab,
    Chk,
    Radio,
    List,
    Item,
    Dialog,
    Text,
    Other,
}

impl UiRole {
    pub fn as_short(&self) -> &'static str {
        match self {
            UiRole::Btn => "btn",
            UiRole::Input => "input",
            UiRole::Edit => "edit",
            UiRole::Link => "link",
            UiRole::Menu => "menu",
            UiRole::Tab => "tab",
            UiRole::Chk => "chk",
            UiRole::Radio => "radio",
            UiRole::List => "list",
            UiRole::Item => "item",
            UiRole::Dialog => "dialog",
            UiRole::Text => "text",
            UiRole::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNode {
    pub id: u32,
    pub role: UiRole,
    pub name: String,
    pub value: Option<String>,
    pub enabled: bool,
    pub focused: bool,
    pub bounds: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiSnapshot {
    pub window_id: String,
    pub window_title: String,
    pub bounds: Rect,
    pub nodes: Vec<UiNode>,
}

fn format_node_line(node: &UiNode) -> String {
    let mut line = format!("[{}] {} \"{}\"", node.id, node.role.as_short(), node.name);
    if let Some(val) = &node.value {
        let _ = write!(line, " val=\"{}\"", val);
    }
    if node.focused {
        line.push_str(" *");
    }
    if !node.enabled {
        line.push_str(" (disabled)");
    }
    line
}

/// Sérialise un snapshot UI complet dans un format texte ultra-compact pour économiser les tokens.
pub fn format_compact(snapshot: &UiSnapshot) -> String {
    let mut out = format!(
        "WIN \"{}\" [{}x{}]\n",
        snapshot.window_title, snapshot.bounds.w, snapshot.bounds.h
    );
    for node in &snapshot.nodes {
        out.push_str(&format_node_line(node));
        out.push('\n');
    }
    out
}

/// Calcule un diff (delta) minimal entre deux snapshots afin d'envoyer uniquement ce qui a changé.
pub fn format_delta(prev: &UiSnapshot, curr: &UiSnapshot) -> String {
    if prev.window_id != curr.window_id {
        return format_compact(curr);
    }

    let prev_map: HashMap<u32, &UiNode> = prev.nodes.iter().map(|n| (n.id, n)).collect();
    let curr_map: HashMap<u32, &UiNode> = curr.nodes.iter().map(|n| (n.id, n)).collect();

    let mut changes = Vec::new();
    for node in &curr.nodes {
        match prev_map.get(&node.id) {
            None => changes.push(format!("+ {}", format_node_line(node))),
            Some(old) if *old != node => changes.push(format!("~ {}", format_node_line(node))),
            _ => {}
        }
    }
    for old in &prev.nodes {
        if !curr_map.contains_key(&old.id) {
            changes.push(format!(
                "- [{}] {} \"{}\"",
                old.id,
                old.role.as_short(),
                old.name
            ));
        }
    }

    if changes.is_empty() {
        return format!("DELTA WIN \"{}\" (no changes)\n", curr.window_title);
    }

    let mut out = format!("DELTA WIN \"{}\"\n", curr.window_title);
    for line in changes {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Coût moyen estimé d'une capture d'écran envoyée à un modèle vision (base de calcul d'économie).
pub const SCREENSHOT_BASELINE_TOKENS: usize = 1500;

/// Estimation rapide du coût en tokens (~4 caractères par token).
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// Nombre de tokens économisés par rapport à un screenshot complet.
pub fn estimate_tokens_saved(tokens: usize) -> usize {
    SCREENSHOT_BASELINE_TOKENS.saturating_sub(tokens)
}

/// Stabilise les IDs de `curr` par rapport à `prev` (même fenêtre) afin d'éviter que l'ajout ou la
/// suppression d'un seul élément ne décale tous les IDs suivants et ne gonfle `format_delta`.
pub fn stabilize_ids(prev: &UiSnapshot, curr: &mut UiSnapshot) {
    if prev.window_id != curr.window_id {
        return;
    }

    let mut used_prev = vec![false; prev.nodes.len()];
    let mut assigned = vec![None; curr.nodes.len()];

    // Passe 1 : correspondance exacte (rôle, nom, rectangle).
    for (ci, cnode) in curr.nodes.iter().enumerate() {
        if let Some((pi, pnode)) = prev.nodes.iter().enumerate().find(|(i, p)| {
            !used_prev[*i]
                && p.role == cnode.role
                && p.name == cnode.name
                && p.bounds == cnode.bounds
        }) {
            used_prev[pi] = true;
            assigned[ci] = Some(pnode.id);
        }
    }

    // Passe 2 : correspondance (rôle, nom non vide) si la géométrie a légèrement bougé.
    for (ci, cnode) in curr.nodes.iter().enumerate() {
        if assigned[ci].is_some() || cnode.name.is_empty() {
            continue;
        }
        if let Some((pi, pnode)) = prev
            .nodes
            .iter()
            .enumerate()
            .find(|(i, p)| !used_prev[*i] && p.role == cnode.role && p.name == cnode.name)
        {
            used_prev[pi] = true;
            assigned[ci] = Some(pnode.id);
        }
    }

    // Passe 3 : nouveaux IDs monotonically croissants pour les nœuds apparus.
    let mut next_id = prev.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    for (ci, cnode) in curr.nodes.iter_mut().enumerate() {
        cnode.id = match assigned[ci] {
            Some(id) => id,
            None => {
                let id = next_id;
                next_id += 1;
                id
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot(val: &str, include_dialog: bool) -> UiSnapshot {
        let mut nodes = vec![
            UiNode {
                id: 1,
                role: UiRole::Edit,
                name: "Éditeur".into(),
                value: Some(val.into()),
                enabled: true,
                focused: true,
                bounds: Rect {
                    x: 10,
                    y: 50,
                    w: 600,
                    h: 400,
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
                    x: 520,
                    y: 10,
                    w: 90,
                    h: 28,
                },
            },
        ];
        if include_dialog {
            nodes.push(UiNode {
                id: 3,
                role: UiRole::Dialog,
                name: "Confirmer".into(),
                value: None,
                enabled: true,
                focused: false,
                bounds: Rect {
                    x: 200,
                    y: 150,
                    w: 300,
                    h: 120,
                },
            });
        }
        UiSnapshot {
            window_id: "win-1".into(),
            window_title: "Notepad".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 1280,
                h: 720,
            },
            nodes,
        }
    }

    #[test]
    fn compact_format_is_short() {
        let snap = sample_snapshot("", false);
        let text = format_compact(&snap);
        assert!(text.contains("WIN \"Notepad\" [1280x720]"));
        assert!(text.contains("[2] btn \"Enregistrer\""));
        assert!(estimate_tokens(&text) < 40);
    }

    #[test]
    fn delta_format_only_emits_changes() {
        let prev = sample_snapshot("", false);
        let curr = sample_snapshot("Salut", true);
        let diff = format_delta(&prev, &curr);
        assert!(diff.contains("~ [1] edit \"Éditeur\" val=\"Salut\" *"));
        assert!(diff.contains("+ [3] dialog \"Confirmer\""));
        assert!(!diff.contains("Enregistrer"));
    }

    #[test]
    fn stabilize_ids_keeps_delta_tiny_when_middle_node_disappears() {
        let make = |id: u32, role: UiRole, name: &str, y: i32| UiNode {
            id,
            role,
            name: name.into(),
            value: None,
            enabled: true,
            focused: false,
            bounds: Rect {
                x: 10,
                y,
                w: 80,
                h: 24,
            },
        };
        let prev = UiSnapshot {
            window_id: "win-1".into(),
            window_title: "Bloc-notes".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
            nodes: vec![
                make(1, UiRole::Edit, "Éditeur", 60),
                make(2, UiRole::Btn, "Fermer l'onglet", 10),
                make(3, UiRole::Menu, "Fichier", 35),
                make(4, UiRole::Menu, "Modifier", 35),
                make(5, UiRole::Menu, "Affichage", 35),
            ],
        };
        let mut curr = UiSnapshot {
            window_id: "win-1".into(),
            window_title: "Bloc-notes".into(),
            bounds: Rect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
            nodes: vec![
                make(1, UiRole::Edit, "Éditeur", 60),
                make(2, UiRole::Menu, "Fichier", 35),
                make(3, UiRole::Menu, "Modifier", 35),
                make(4, UiRole::Menu, "Affichage", 35),
            ],
        };

        stabilize_ids(&prev, &mut curr);
        let diff = format_delta(&prev, &curr);
        assert!(diff.contains("- [2] btn \"Fermer l'onglet\""));
        assert!(!diff.contains("Fichier"));
        assert!(!diff.contains("Modifier"));
        assert!(!diff.contains("Affichage"));
    }

    #[test]
    fn estimate_tokens_saved_uses_screenshot_baseline() {
        assert_eq!(estimate_tokens_saved(120), 1380);
        assert_eq!(estimate_tokens_saved(2000), 0);
    }
}
