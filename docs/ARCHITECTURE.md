# Architecture technique — NoNameProject

## 1. Objectif de performance

| Métrique | Computer Use classique (Screenshots) | Cible NoNameProject |
| :--- | :--- | :--- |
| **Tokens par observation** | ~1 500 à 2 500 tokens | **~50 à 150 tokens** (snapshot) / **~10 à 30** (delta) |
| **Temps de lecture UI** | 200 à 800 ms (capture + encodage + upload vision) | **5 à 20 ms** (COM natif Windows `IUIAutomation`) |
| **Empreinte mémoire core** | 150–400 Mo (Electron + Python) | **< 20 Mo** (Rust natif) |
| **Précision du clic** | Approximative (pixels devinés par vision) | **100 % exacte** (bounding box de l'arbre d'accessibilité) |

---

## 2. Pipeline d'une action

1. Le CLI d'IA appelle `get_ui_tree(diff_only=true)` via **MCP (stdio)**.
2. `core/os-adapter` lit l'arbre d'accessibilité natif (`IUIAutomation` sur Windows, `AXUIElement` sur macOS), filtre les nœuds décoratifs/invisibles et assigne des IDs courts (`1..N`).
3. `core/protocol` calcule le **delta** par rapport au snapshot précédent et sérialise au format texte ultra-compact.
4. Le CLI d'IA répond `click_element(id=12)` ou `batch_actions([...])`.
5. Le **Gardien de Permissions** vérifie si l'utilisateur a autorisé ce scope (sinon, envoie `permission_request` à `app/` et attend la validation).
6. Le moteur envoie `cursor_move(x, y, target_bounds)` à l'overlay Tauri (`app/`) → le curseur IA visible glisse jusqu'au bouton.
7. `core/os-adapter` exécute le vrai clic/frappe (`SendInput` sur Windows, `CGEvent` sur macOS) et retourne le résultat + delta minimal au CLI.

---

## 3. Stratégie « Bureau dédié » (Windows prioritaire)

- **V1 (MVP rapide)** : Overlay curseur IA transparent (*click-through*, `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST`) + contrôle Windows direct + arrêt d'urgence global (`Ctrl+Alt+Esc`).
- **V2 (Vrai bureau isolé parallèle)** : Création d'un écran virtuel léger (Virtual Display Driver / IDD sur Windows) streamé dans une fenêtre de `app/` pour que l'IA travaille sur son propre bureau avec son curseur visible sans prendre le focus de l'utilisateur.
- **V3 (Portage macOS)** : Implémentation de `core/os-adapter/src/macos.rs` via `AXUIElement` + `CGEvent` + overlay `NSWindow`.
