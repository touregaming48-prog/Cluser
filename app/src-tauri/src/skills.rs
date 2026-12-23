/// B10 — Micro-recettes (Skills) par site et application (< 55 tokens chacune).
/// Injectées dynamiquement UNIQUEMENT quand le prompt de l'utilisateur mentionne l'app ou le site,
/// pour réussir en 1–2 tours sans gaspiller de tokens sur les autres requêtes.

struct SiteSkill {
    keywords: &'static [&'static str],
    recipe: &'static str,
}

const SKILLS: &[SiteSkill] = &[
    SiteSkill {
        keywords: &["wikipedia", "wikipédia", "wiki"],
        recipe: "[SKILL WIKIPÉDIA] 1) Appelle `open_search(site=\"wikipedia\", query=\"...\")`. 2) Attends 1000 ms puis appelle `browser_extract()` (si extension active) ou `get_ui_tree(filter=\"...\")` pour lire le résumé ou cliquer sur le bon article en 1 coup.",
    },
    SiteSkill {
        keywords: &["amazon", "panier", "dualsense"],
        recipe: "[SKILL AMAZON SÛR] - Chercher un produit : `open_search(site=\"amazon\", query=\"<NOM DU PRODUIT>\")` → `wait_ms(1200)` → `browser_extract()` → `click_element(id)` sur le produit → `wait_ms(1200)` → `browser_extract()`. IMPORTANT : avant de cliquer sur Ajouter au panier, vérifie la `Couleur sélectionnée` ; si l'utilisateur a demandé une couleur précise (ex: blanche, noire, violette), clique d'abord sur la bonne pastille `couleur/variante`, attends 900 ms, puis clique `Ajouter au panier`. - Voir le panier : `open_url(\"https://www.amazon.fr/gp/cart/view.html\")`. - INTERDIT : paiement, acheter maintenant, validation commande.",
    },
    SiteSkill {
        keywords: &["youtube", "vidéo", "video", "yt", "avance", "recule", "pause", "minutage"],
        recipe: "[SKILL YOUTUBE / VIDÉO] - Si une vidéo est DÉJÀ ouverte et qu'on demande d'avancer/reculer/aller à un minutage (ex: 2:34 = 154 s), pause, play, vitesse ou son : NE RAPPELLE PAS `open_search` ! Appelle directement `browser_media(action=\"seek\", seconds=154)` (ou `delta_seconds`, `pause`, `play`, `speed`). - Pour chercher une NOUVELLE vidéo : `open_search(site=\"youtube\", query=\"...\")` → `wait_ms(1200)` → `browser_extract()` → `click_element(id)`.",
    },
    SiteSkill {
        keywords: &["github", "repo", "dépôt", "depot", "pull request"],
        recipe: "[SKILL GITHUB] Utilise `open_search(site=\"github\", query=\"...\")` ou `open_url` direct vers `https://github.com/...`, puis `browser_extract()` pour lire les résultats/repos en 1 appel.",
    },
    SiteSkill {
        keywords: &["word", "docx"],
        recipe: "[SKILL MICROSOFT WORD] L'utilisateur demande Microsoft Word : appelle OBLIGATOIREMENT `launch_app(name=\"Microsoft Word\")` (NE JAMAIS ouvrir TextEdit à la place !). Un document vierge s'ouvre automatiquement ; attends `wait_ms(900)` puis appelle `type_text(text=\"...\")` (avec `\\n` pour les sauts de ligne).",
    },
    SiteSkill {
        keywords: &["notepad", "bloc-notes", "textedit", "notes"],
        recipe: "[SKILL ÉDITEUR] Ouvre l'application exactement demandée par l'utilisateur (`TextEdit`, `Notes` sur macOS, `notepad` sur Windows), attends `wait_ms(500)` puis appelle `type_text(text=\"...\")`.",
    },
    SiteSkill {
        keywords: &["calculator", "calculatrice", "calcule", "calcul"],
        recipe: "[SKILL CALCULATRICE] Sur macOS Calculator, N'UTILISE NI `type_text` NI `press_hotkey`. 1) `launch_app(name=\"Calculator\")` → `wait_ms(400)` → `get_ui_tree()` (qui retourne tous les vrais boutons : \"Tout effacer\", \"0\"..\"9\", \"Ajouter\", \"Soustraire\", \"Multiplier\", \"Diviser\", \"Égale\" + la valeur affichée dans val=\"...\"). 2) Clique explicitement sur chaque bouton par son ID exact via `batch_actions` (`click_element(id)`). 3) Relis `get_ui_tree()` pour vérifier la vraie valeur affichée.",
    },
    SiteSkill {
        keywords: &["discord"],
        recipe: "[SKILL DISCORD] 1) `launch_app(name=\"Discord\")` → `wait_ms(600)`. 2) Appelle `get_ui_tree(filter=\"<nom de l'ami>\")` (l'OCR local M5 repère l'ami directement avec ses coordonnées exactes !) → `click_element(id)` sur l'ami (ou sinon `press_hotkey(keys=[\"command\", \"k\"])` → `type_text(\"<nom>\", submit=true)`). 3) Attends 500 ms puis `type_text(text=\"<message>\", submit=true)`.",
    },
    SiteSkill {
        keywords: &["finder", "explorateur", "explorer", "fichier", "dossier"],
        recipe: "[SKILL FICHIERS] Ouvre Finder (macOS) ou explorer (Windows) avec `launch_app`, puis utilise `get_ui_tree(filter=\"...\")` ou les raccourcis (`command+f` / `Ctrl+F`) pour trouver un fichier sans parcourir tout l'arbre.",
    },
    SiteSkill {
        keywords: &["bureau virtuel", "nouveau bureau", "desktop", "space", "espace"],
        recipe: "[SKILL BUREAU IA] Utilise directement `manage_desktop(action=\"list\"|\"create\"|\"switch\"|\"close\")` avant de lancer tes applications.",
    },
];

/// Retourne au plus 2 micro-recettes pertinentes pour le prompt donné (0 token si aucun match).
pub fn match_skills_for_prompt(prompt: &str) -> String {
    let lower = prompt.to_lowercase();
    let mut matched: Vec<&'static str> = Vec::new();

    for skill in SKILLS {
        if skill.keywords.iter().any(|kw| lower.contains(kw)) {
            matched.push(skill.recipe);
            if matched.len() >= 2 {
                break;
            }
        }
    }

    if matched.is_empty() {
        return String::new();
    }

    format!("\n\nRECETTES CONTEXTUELLES :\n{}", matched.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_relevant_skills_and_caps_at_two() {
        let wiki = match_skills_for_prompt("Va sur wikipedia et cherche Alan Turing");
        assert!(wiki.contains("SKILL WIKIPÉDIA"));
        assert!(!wiki.contains("SKILL AMAZON"));

        let multi = match_skills_for_prompt("Cherche sur amazon, youtube et wikipedia");
        assert_eq!(multi.matches("[SKILL ").count(), 2);

        let none = match_skills_for_prompt("Quelle heure est-il ?");
        assert!(none.is_empty());
    }
}
