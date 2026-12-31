use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Extension de compatibilité applicative (intégrée par famille ou fichier `skills/*.md`).
/// Coût = 0 token tant que les mots-clés ne matchent pas le prompt (max 2 injectées par prompt).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppExtension {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub recipe: String,
    pub source: String, // "builtin" | "community" | "user"
    pub file_path: Option<String>,
}

struct BuiltinExtension {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    description: &'static str,
    keywords: &'static [&'static str],
    recipe: &'static str,
}

const BUILTIN_EXTENSIONS: &[BuiltinExtension] = &[
    BuiltinExtension {
        id: "media",
        name: "Vidéo & Streaming",
        category: "Web & Média",
        description: "YouTube, Twitch, Vimeo & lecteurs HTML5 : minutage exact (2:34), play/pause, vitesse, volume via browser_media.",
        keywords: &["youtube", "vidéo", "video", "yt", "twitch", "vimeo", "avance", "recule", "pause", "minutage", "vitesse"],
        recipe: "[EXT VIDÉO / STREAMING] - Si une vidéo est DÉJÀ ouverte et qu'on demande d'avancer/reculer/aller à un minutage (ex: 2:34 = 154 s), pause, play, vitesse ou son : NE RAPPELLE PAS `open_search` ! Appelle directement `browser_media(action=\"seek\", seconds=154)` (ou `delta_seconds`, `pause`, `play`, `speed`, `volume`). - Pour chercher une NOUVELLE vidéo : `open_search(site=\"youtube\", query=\"...\")` → `wait_ms(1200)` → `browser_extract()` → `click_element(id)`.",
    },
    BuiltinExtension {
        id: "ecommerce",
        name: "E-commerce Sûr",
        category: "Web & Shopping",
        description: "Amazon & boutiques : sélection couleur/variante, ajout panier, accès panier direct et blocage strict des paiements.",
        keywords: &["amazon", "panier", "dualsense", "produit", "boutique", "acheter"],
        recipe: "[EXT E-COMMERCE SÛR] - Chercher un produit : `open_search(site=\"amazon\", query=\"<NOM DU PRODUIT>\")` → `wait_ms(1200)` → `browser_extract()` → `click_element(id)` sur le produit → `wait_ms(1200)` → `browser_extract()`. Avant de cliquer sur Ajouter au panier, vérifie `Couleur sélectionnée` et clique d'abord sur la bonne pastille `couleur/variante` si une couleur est demandée. - Voir le panier : `open_url(\"https://www.amazon.fr/gp/cart/view.html\")`. - INTERDIT : paiement, acheter maintenant, validation commande.",
    },
    BuiltinExtension {
        id: "messaging",
        name: "Messagerie & Chat",
        category: "Communication",
        description: "Discord, Slack, WhatsApp, Teams : recherche d'amis via OCR local / AX et raccourci Quick Switcher (Cmd/Ctrl+K).",
        keywords: &["discord", "slack", "whatsapp", "teams", "message à", "message a", "envoie un message"],
        recipe: "[EXT MESSAGERIE] 1) `launch_app(name=\"<App>\")` (ex: Discord, Slack, WhatsApp) → `wait_ms(600)`. 2) Appelle `get_ui_tree(filter=\"<nom>\")` (l'OCR local/AX repère le contact avec ses coordonnées exactes) → `click_element(id)` — ou sur Discord/Slack utilise `press_hotkey(keys=[\"command\", \"k\"])` (Ctrl+K sur Windows) → `type_text(\"<nom>\", submit=true)`. 3) Attends 500 ms puis `type_text(text=\"<message>\", submit=true)`.",
    },
    BuiltinExtension {
        id: "office",
        name: "Bureautique & Rédaction",
        category: "Productivité",
        description: "Microsoft Word, TextEdit, Notes, Bloc-notes : respecte l'app exacte, document vierge auto et sauts de ligne.",
        keywords: &["word", "docx", "notepad", "bloc-notes", "textedit", "notes", "poème", "poeme"],
        recipe: "[EXT BUREAUTIQUE] Respecte TOUJOURS l'application exacte demandée (si Word => `launch_app(name=\"Microsoft Word\")`, JAMAIS TextEdit à la place !). Un document vierge est créé automatiquement ; attends `wait_ms(800)` puis appelle `type_text(text=\"...\")` avec `\\n` pour les sauts de ligne.",
    },
    BuiltinExtension {
        id: "research",
        name: "Recherche & Code",
        category: "Web & Dev",
        description: "Wikipédia, GitHub & Google : recherche vérifiée sans 404 et extraction structurée ultra-compacte (~80 tok).",
        keywords: &["wikipedia", "wikipédia", "wiki", "github", "repo", "dépôt", "depot", "pull request"],
        recipe: "[EXT RECHERCHE & CODE] Utilise `open_search(site=\"wikipedia\"|\"github\"|\"google\", query=\"...\")` → `wait_ms(1000)` → `browser_extract()` pour lire directement le résumé ou les résultats cliquables en ~80 tokens.",
    },
    BuiltinExtension {
        id: "system",
        name: "Système & Utilitaires",
        category: "OS Natif",
        description: "Calculatrice (clics explicites sur boutons), Finder / Explorateur et Bureaux virtuels / Spaces.",
        keywords: &["calculator", "calculatrice", "calcule", "calcul", "finder", "explorateur", "explorer", "fichier", "dossier", "bureau virtuel", "nouveau bureau", "desktop", "space"],
        recipe: "[EXT SYSTÈME] - Calculatrice : N'UTILISE NI `type_text` NI `press_hotkey` ; appelle `launch_app(name=\"Calculator\")` → `get_ui_tree()` et clique les vrais boutons (`Tout effacer`, chiffres, `Ajouter`, `Égale`) via `batch_actions`. - Fichiers : `launch_app` Finder/explorer + `get_ui_tree(filter=\"...\")`. - Bureau IA : `manage_desktop(action=\"list\"|\"create\"|\"switch\"|\"close\")`.",
    },
];

pub fn resolve_repo_skills_dir() -> Option<PathBuf> {
    // 1) Dossier embarqué dans l'installateur (.app / .dmg macOS ou .msi / .exe Windows)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in [
                "resources/skills",
                "skills",
                "../Resources/resources/skills",
                "../Resources/skills",
            ] {
                let cand = dir.join(rel);
                if cand.is_dir() {
                    return Some(cand);
                }
            }
        }
    }

    // 2) Workspace dev local (skills/ à la racine du dépôt)
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(repo_root) = manifest_dir.parent().and_then(|p| p.parent()) {
        let dir = repo_root.join("skills");
        if dir.is_dir() {
            return Some(dir);
        }
    }
    None
}

pub fn resolve_user_skills_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        return PathBuf::from(home).join(".nonameproject").join("skills");
    }
    std::env::temp_dir().join("nonameproject-skills")
}

/// Parse un fichier Markdown d'extension (`skills/*.md`) avec frontmatter léger `--- ... ---`.
pub fn parse_extension_markdown(content: &str, fallback_id: &str, source: &str, path: Option<String>) -> Option<AppExtension> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut id = fallback_id.to_string();
    let mut name = fallback_id.to_string();
    let mut category = "Communauté".to_string();
    let mut description = String::new();
    let mut keywords: Vec<String> = Vec::new();
    let body: String;

    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = rest.find("\n---") {
            let header = &rest[..end_idx];
            body = rest[end_idx + 4..].trim().to_string();
            for line in header.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_lowercase();
                    let val = v.trim().trim_matches('"').to_string();
                    match key.as_str() {
                        "id" if !val.is_empty() => id = val,
                        "name" if !val.is_empty() => name = val,
                        "category" if !val.is_empty() => category = val,
                        "description" => description = val,
                        "keywords" => {
                            keywords = val
                                .split(',')
                                .map(|s| s.trim().to_lowercase())
                                .filter(|s| !s.is_empty())
                                .collect();
                        }
                        _ => {}
                    }
                }
            }
        } else {
            body = trimmed.to_string();
        }
    } else {
        body = trimmed.to_string();
    }

    if body.is_empty() {
        return None;
    }
    if keywords.is_empty() {
        keywords.push(name.to_lowercase());
    }
    if description.is_empty() {
        description = body.lines().next().unwrap_or("").chars().take(110).collect();
    }

    let recipe = format!(
        "[EXT {}] {}",
        name.to_uppercase(),
        body.replace('\n', " ").chars().take(420).collect::<String>()
    );

    Some(AppExtension {
        id,
        name,
        category,
        description,
        keywords,
        recipe,
        source: source.to_string(),
        file_path: path,
    })
}

fn load_extensions_from_dir(dir: &Path, source: &str) -> Vec<AppExtension> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().and_then(|e| e.to_str()) == Some("md")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| !n.eq_ignore_ascii_case("README.md"))
                    .unwrap_or(false)
        })
        .collect();
    paths.sort();

    for path in paths {
        let fallback_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom")
            .to_lowercase();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Some(ext) = parse_extension_markdown(
                &raw,
                &fallback_id,
                source,
                Some(path.to_string_lossy().to_string()),
            ) {
                out.push(ext);
            }
        }
    }
    out
}

/// Liste toutes les extensions disponibles : intégrées + `skills/*.md` du repo + `~/.nonameproject/skills/*.md`.
pub fn list_all_extensions() -> Vec<AppExtension> {
    let mut all: Vec<AppExtension> = BUILTIN_EXTENSIONS
        .iter()
        .map(|b| AppExtension {
            id: b.id.to_string(),
            name: b.name.to_string(),
            category: b.category.to_string(),
            description: b.description.to_string(),
            keywords: b.keywords.iter().map(|s| s.to_string()).collect(),
            recipe: b.recipe.to_string(),
            source: "builtin".to_string(),
            file_path: None,
        })
        .collect();

    let mut seen_ids: HashSet<String> = all.iter().map(|e| e.id.clone()).collect();

    if let Some(repo_dir) = resolve_repo_skills_dir() {
        for ext in load_extensions_from_dir(&repo_dir, "community") {
            if seen_ids.insert(ext.id.clone()) {
                all.push(ext);
            }
        }
    }

    let user_dir = resolve_user_skills_dir();
    for ext in load_extensions_from_dir(&user_dir, "user") {
        if seen_ids.insert(ext.id.clone()) {
            all.push(ext);
        }
    }

    all
}

fn sanitize_frontmatter_value(raw: &str) -> String {
    raw.chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn slugify_extension_id(clean_name: &str) -> String {
    let mut slug = String::with_capacity(clean_name.len());
    let mut last_dash = true;
    for ch in clean_name.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    let capped: String = trimmed.chars().take(48).collect();
    capped.trim_end_matches('-').to_string()
}

/// Crée et sauvegarde une nouvelle extension personnalisée en `.md` dans `~/.nonameproject/skills/`.
pub fn create_user_extension(
    name: &str,
    category: &str,
    keywords_csv: &str,
    instructions: &str,
) -> Result<AppExtension, String> {
    let clean_name = sanitize_frontmatter_value(name);
    let clean_instr = instructions.trim();
    if clean_name.is_empty() || clean_instr.is_empty() {
        return Err("Le nom et les instructions sont obligatoires.".into());
    }

    let slug = slugify_extension_id(&clean_name);
    let id = if slug.is_empty() {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1);
        format!("ext-{secs}")
    } else {
        slug
    };

    let dir = resolve_user_skills_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Impossible de créer le dossier skills : {e}"))?;
    let file_path = dir.join(format!("{id}.md"));

    let clean_cat = sanitize_frontmatter_value(category);
    let clean_cat = if clean_cat.is_empty() {
        "Personnalisée".to_string()
    } else {
        clean_cat
    };
    let clean_kw = sanitize_frontmatter_value(keywords_csv);
    let clean_kw = if clean_kw.is_empty() {
        clean_name.to_lowercase()
    } else {
        clean_kw
    };

    let md = format!(
        "---\nid: {id}\nname: {clean_name}\ncategory: {clean_cat}\ndescription: Compatibilité {clean_name} ({clean_kw})\nkeywords: {clean_kw}\n---\n{clean_instr}\n"
    );

    fs::write(&file_path, &md).map_err(|e| format!("Erreur d'écriture : {e}"))?;
    parse_extension_markdown(&md, &id, "user", Some(file_path.to_string_lossy().to_string()))
        .ok_or_else(|| "Extension créée invalide.".into())
}

/// Supprime une extension personnalisée créée par l'utilisateur (`~/.nonameproject/skills/<id>.md`).
pub fn delete_user_extension(id: &str) -> Result<(), String> {
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe_id.is_empty() {
        return Err("ID d'extension invalide.".into());
    }
    let path = resolve_user_skills_dir().join(format!("{safe_id}.md"));
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("Impossible de supprimer : {e}"))?;
        Ok(())
    } else {
        Err("Seules les extensions personnalisées utilisateur peuvent être supprimées.".into())
    }
}

/// Retourne au plus 2 extensions actives qui matchent le prompt (0 token si aucun match).
pub fn match_skills_for_prompt(prompt: &str, disabled_ids: &[String]) -> String {
    let lower = prompt.to_lowercase();
    let disabled: HashSet<&str> = disabled_ids.iter().map(String::as_str).collect();
    let mut matched: Vec<String> = Vec::new();

    for ext in list_all_extensions() {
        if disabled.contains(ext.id.as_str()) {
            continue;
        }
        if ext.keywords.iter().any(|kw| !kw.is_empty() && lower.contains(kw)) {
            matched.push(ext.recipe);
            if matched.len() >= 2 {
                break;
            }
        }
    }

    if matched.is_empty() {
        return String::new();
    }

    format!("\n\nEXTENSIONS APPLICATIVES ACTIVES :\n{}", matched.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_relevant_skills_and_respects_disabled_list() {
        let wiki = match_skills_for_prompt("Va sur wikipedia et cherche Alan Turing", &[]);
        assert!(wiki.contains("RECHERCHE & CODE"));
        assert!(!wiki.contains("E-COMMERCE"));

        let disabled = vec!["research".to_string()];
        let muted = match_skills_for_prompt("Va sur wikipedia et cherche Alan Turing", &disabled);
        assert!(muted.is_empty());

        let multi = match_skills_for_prompt("Cherche sur amazon, youtube et wikipedia", &[]);
        assert_eq!(multi.matches("[EXT ").count(), 2);

        let none = match_skills_for_prompt("Quelle heure est-il ?", &[]);
        assert!(none.is_empty());
    }

    #[test]
    fn parses_markdown_extension_frontmatter() {
        let md = "---\nid: spotify\nname: Spotify\ncategory: Musique\nkeywords: spotify, musique\n---\nOuvre Spotify et utilise Espace pour play/pause.";
        let ext = parse_extension_markdown(md, "spotify", "community", None).expect("parsed");
        assert_eq!(ext.id, "spotify");
        assert_eq!(ext.name, "Spotify");
        assert_eq!(ext.keywords, vec!["spotify", "musique"]);
        assert!(ext.recipe.contains("[EXT SPOTIFY]"));
    }

    #[test]
    fn sanitize_frontmatter_value_strips_newlines_and_collapses_whitespace() {
        assert_eq!(
            sanitize_frontmatter_value("  My App\r\n---\nid: evil  "),
            "My App --- id: evil"
        );
        assert_eq!(sanitize_frontmatter_value("\n\t  \r\n"), "");
    }

    #[test]
    fn all_bundled_repo_skills_parse_cleanly() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
        let mut count = 0usize;
        for entry in fs::read_dir(&dir).expect("read skills dir").flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if stem.eq_ignore_ascii_case("README") {
                continue;
            }
            let raw = fs::read_to_string(&path).expect("read skill markdown");
            let ext = parse_extension_markdown(&raw, stem, "official", None)
                .unwrap_or_else(|| panic!("skill '{}' failed to parse", path.display()));
            assert!(!ext.id.trim().is_empty(), "empty id in {}", path.display());
            assert!(
                !ext.name.trim().is_empty(),
                "empty name in {}",
                path.display()
            );
            assert!(
                !ext.keywords.is_empty(),
                "empty keywords in {}",
                path.display()
            );
            assert!(
                !ext.recipe.trim().is_empty(),
                "empty recipe in {}",
                path.display()
            );
            count += 1;
        }
        assert!(count >= 12, "expected at least 12 bundled skills, found {count}");
    }

    #[test]
    fn parses_crlf_markdown_frontmatter_without_carriage_returns() {
        let md = "---\r\nid: notion-win\r\nname: Notion Win\r\ncategory: Docs\r\ndescription: Manage notes\r\nkeywords: notion, notes\r\n---\r\nLine one.\r\nLine two.\r\n";
        let ext = parse_extension_markdown(md, "fallback", "user", None).expect("CRLF parsed");
        assert_eq!(ext.id, "notion-win");
        assert_eq!(ext.name, "Notion Win");
        assert_eq!(ext.keywords, vec!["notion", "notes"]);
        assert!(!ext.description.contains('\r'));
        assert!(!ext.recipe.contains('\r'));
    }

    #[test]
    fn slugify_extension_id_collapses_hyphens_and_caps_length() {
        assert_eq!(slugify_extension_id("My  Cool!! App"), "my-cool-app");
        assert_eq!(slugify_extension_id("!!!"), "");
        let long_name = "a".repeat(30) + "   " + &"b".repeat(50);
        let slug = slugify_extension_id(&long_name);
        assert!(slug.len() <= 48);
        assert!(!slug.ends_with('-'));
        assert!(!slug.starts_with('-'));
    }
}
