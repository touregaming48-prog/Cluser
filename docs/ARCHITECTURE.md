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

---

## 4. Routage Adaptatif par Application (Adaptive App Drivers)

Au lieu d'utiliser une seule méthode pour toutes les applications, le moteur sélectionne automatiquement **le canal le moins coûteux en tokens et le plus rapide** selon l'application active :

| Priorité | Canal | Exemples d'applications | Coût estimé |
| :---: | :--- | :--- | :--- |
| **1. Optimal** | **API locale / JSON / CLI / DOM (CDP)** | Navigateurs (Chrome/Edge CDP, Safari JS DOM), Explorateur/Finder (lecture fichiers directe), VS Code, Git, Terminal, apps avec API/MCP | **~10–40 tokens · < 15 ms** |
| **2. Standard** | **Arbre d'accessibilité OS** | Apps desktop natives (Bloc-notes, Office, Réglages) via Windows `IUIAutomation` / macOS `AXUIElement` | **~50–180 tokens · ~30 ms** |
| **3. Fallback** | **Capture ciblée (zone)** | Apps opaques sans accessibilité (canvas, jeux, PDF scannés) | **Dernier recours uniquement** |

Cette architecture par **drivers d'applications** permet aussi aux futurs contributeurs Open Source d'ajouter facilement des adaptateurs dédiés (ex. `drivers/chrome`, `drivers/vscode`, `drivers/excel`).
