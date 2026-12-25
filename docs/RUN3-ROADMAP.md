# Run 3 — Perception 3 Étages (0 Token Image sur 100 % des Apps) & Fiabilité Terrain

> **Contexte (pour Elies, Drissa et leurs IA) :**
> - ✅ **Run 1** (`docs/ROADMAP-V1.md`) : terminé.
> - ✅ **Run 2** (`docs/RUN2-ROADMAP.md`) : Cycles 1→4 + A15 + Onboarding OSS terminés (`NoNameProject` conservé comme nom pour la V1.0).
> - ✅ **Run 3 (ce document — TERMINÉ 100 % !)** : perception 3 étages (DOM 5 ms + AX/UIA natif + OCR Local On-Device 0 token image), clics précis + restauration curseur, `close_app` natif et validation terrain complète **Windows 11 (`A17→A19 ✅`) + macOS (`B17→B19 ✅`)**.

---

## Pourquoi Run 3 ? (Constat terrain mesuré)

Lors des tests réels sur macOS :
1. `osascript` / System Events mettait **4 768 ms** et ne voyait que **1 seul nœud** sur la Calculatrice SwiftUI → remplacé par la vraie API C native **`AXUIElement`** (`app/src-tauri/native/macos_perception.swift`) : **24/24 boutons exacts en `50 ms` (95× plus rapide)** !
2. Les apps Electron/Canvas comme **Discord** renvoient **`0 nœud`** en accessibilité → résolu par **Étage 3 : OCR Local On-Device (`Apple Vision` sur Mac / `Windows.Media.Ocr` sur Windows)** qui lit la fenêtre **en local sur le PC** et renvoie uniquement du texte compact + coordonnées exactes `(x, y, w, h)` (~70 tokens, **0 token image envoyé au LLM**).

### Architecture 3 Étages (cible commune Windows & macOS)

| Étage | Canal | Apps couvertes | Latence | Coût tokens LLM |
| :--- | :--- | :--- | :---: | :---: |
| **Étage 1** | Extension DOM (`extensions/browser-bridge`) | Chrome, Edge, Comet, Brave, Arc | ~15 ms | ~60–80 tok |
| **Étage 2** | Accessibilité native OS (`IUIAutomation` Win / `AXUIElement` Mac) | Apps natives, Office, Explorer/Finder, Calculator, menus contextuels | ~25–60 ms | ~60–150 tok |
| **Étage 3** | **OCR Local On-Device** (`Windows.Media.Ocr` Win / `Apple Vision` Mac) | **Discord, Spotify, apps Electron, jeux, canvas** (auto si Étage 2 < 3 nœuds) | ~80–300 ms | ~70 tok (**0 image**) |

---

## File A — Ticket Elies (`core/` · Windows)

- [x] **A17 — Fallback OCR Local Windows (`Windows.Media.Ocr`)** (`feat/r3-a17-windows-local-ocr`)
  - **Dossier :** `core/os-adapter/src/windows.rs` + `core/os-adapter/Cargo.toml` (ajouter les features WinRT `Media_Ocr`, `Graphics_Imaging`, `Storage_Streams` de la crate `windows` déjà présente — 0 dépendance externe lourde !).
  - **Déclenchement automatique :** dans `snapshot_active_window` (et `snapshot_window`), si `IUIAutomation` retourne **`< 3` nœuds interactifs** (ex. Discord, Spotify, Electron fermé, jeu/canvas), capturer uniquement le rectangle de la fenêtre active en mémoire (GDI `BitBlt` déjà codé dans A6 !), exécuter `OcrEngine::TryCreateFromUserProfileLanguages()` localement en mémoire (jamais d'image envoyée au LLM), et convertir chaque ligne/mot reconnu en `UiNode` avec ses **coordonnées écran exactes DPI-aware `(wx + rx, wy + ry, rw, rh)`** (`role: UiRole::Text` ou `Other`, plafonné à 55 nœuds).
  - **Garde-fous :** ne jamais capturer en dehors de la fenêtre active ; ne jamais écrire d'image sur disque ; dégradation propre si aucun pack de langue OCR Windows n'est installé.
  - **Critère de fin :** sur Discord Windows, `get_ui_tree(filter="<ami>")` trouve le pseudo avec son vrai rectangle cliquable en **< 350 ms**, et `cargo test --workspace` + `clippy -D warnings` restent 100 % verts.

- [x] **A18 — Menus Contextuels Clic Droit & Glissement Fluide `SendInput` Windows** (`feat/r3-a18-windows-context-glide`)
  - **Glissement fluide :** dans `click_point` (`core/os-adapter/src/windows.rs`), interpoler le mouvement souris sur un léger arc de Bézier (10–18 étapes de 8–10 ms) avant le clic gauche/droit pour correspondre au glissement fluide macOS (désactivable via variable d'env `NONAME_INSTANT_MOUSE=1` pour les benchmarks).
  - **Menus contextuels (clic droit) :** s'assurer qu'après un `click_point(..., MouseButton::Right, false)`, `snapshot_active_window` détecte en priorité le popup menu ouvert (`#32768` / `ControlType_Menu` / `MenuItem` comme *« Actualiser »*, *« Copier »*, *« Nouveau dossier »*) pour que l'IA puisse cliquer dessus immédiatement.
  - **Critère de fin :** test réel Windows : clic droit sur le Bureau ou Chrome → `get_ui_tree(filter="Actualiser")` → clic sur `Actualiser` avec mouvement fluide.

- [x] **A19 — Validation E2E Windows complète (SYNC R3)** (`feat/r3-a19-windows-e2e`)
  - Tester l'app complète sur Windows (`.\scripts\dev.ps1`) sur 4 scénarios réels :
    1. Calculatrice Windows (`100 + 100 = 200` en cliquant les boutons).
    2. Discord / app Electron via OCR local A17.
    3. Clic droit + menu contextuel (A18).
    4. Navigateur Chrome/Edge avec `extensions/browser-bridge` (bouton *Ouvrir le dossier* dans *Bureau IA*).
  - Mettre à jour `CONTEXT.md` avec les résultats mesurés.

---

## File B — Drissa (`app/` · macOS)

- [x] **B17 — Moteur Natif macOS `AXUIElement` (50 ms) + OCR Local Apple Vision (300 ms) + Correctifs Focus/Alias** (`main`)
  - Helper natif compilé `app/src-tauri/native/macos_perception.swift` (compilé auto par `build.rs` via `swiftc -O` sur macOS uniquement, 0 impact Windows).
  - Remplace `osascript` (4 768 ms / 1 nœud) par `AXUIElement` natif (24/24 boutons Calculator + `AXValue` en 50 ms) + menus contextuels `AXMenu` prioritaires + fallback automatique **Apple Vision OCR (`VNRecognizeTextRequest`)** sur Discord/Electron (`LA Kunz` repéré en 300 ms, 0 token image).
  - Ajout des alias FR (`calculatrice`, `réglages`, `fichiers`…), activation explicite `activate` au `launch_app`, timeout HTTP réduit à 50 s, et `Gemini 3.5 Flash-Lite` par défaut.

- [x] **B18 — Embarquer le helper macOS `noname-macos-perception` dans le bundle `.dmg`** (`main`)
  - `.github/workflows/release.yml` compile et copie `noname-macos-perception` dans `app/src-tauri/resources/` sur `macos-latest`, et `DesktopExecutor::resolve_macos_perception_helper` (`app/src-tauri/src/macos_exec.rs`) cherche d'abord dans `resource_dir()` / `Contents/Resources/` avant le chemin `OUT_DIR` de dev.

- [x] **B19 — Vérification finale macOS & clôture Run 3** (`main`)
  - 5/5 scénarios terrain validés en live sur macOS Apple M5 : YouTube + saut `2:30` (`browser_media`) ✅, Amazon DualSense noire + panier sans paiement ✅, Calculatrice clics réels ✅, Microsoft Word rédaction ✅, Apple Music *24K Magic* & Spotify ✅.
  - Ajout outil natif `close_app` (fermeture propre en 1 étape macOS/Windows) + restauration automatique de la souris physique utilisateur après clic natif macOS (`CGWarpMouseCursorPosition`). Prêt pour tag Release `v0.1.0` / `v1.0.0` avec Elies !

---

## Rappel Anti-Conflits
- **Elies (File A)** : uniquement `core/` (et `benchmarks/`).
- **Drissa (File B)** : uniquement `app/`, `extensions/`, `scripts/`.
- **Zone commune** : `protocol/`, `CONTEXT.md`, `docs/RUN3-ROADMAP.md` (cocher `[x]` à chaque PR).
