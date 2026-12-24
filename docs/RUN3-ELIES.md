# Run 3 — Feuille de route File A (Elies · Windows 11)

> **À lire par Elies et son IA après `git pull` sur `main`.**
> - ✅ **Run 1 (`A1→A6`) & Run 2 (`A7→A15`)** : terminés.
> - ✅ **Côté macOS (`B17`)** : Drissa a implémenté la perception **3 étages** (`Browser Bridge DOM 5 ms` → `AXUIElement natif 50 ms` → `OCR local Apple Vision ~300 ms, 0 token image`).
> - 🎯 **Objectif Run 3 pour toi (`A17 → A19`)** : apporter la même fiabilité terrain **3 étages + clics fluides** sur **Windows 11** (apps Electron/Discord/Spotify/jeux + menus clic droit), en touchant **uniquement `core/`** (zéro conflit avec `app/`).

---

## Règle anti-conflits
- **Tes dossiers :** `core/` (et `benchmarks/` si besoin).
- **Ne pas modifier :** `app/`, `extensions/`, `scripts/`.
- **À chaque tâche terminée :** cocher `[x]` ici + dans `docs/RUN3-ROADMAP.md` et ajouter une entrée courte en haut de `CONTEXT.md`.

---

## Tâche 1 — `A17` : OCR Local Windows (`Windows.Media.Ocr`, 0 token image) ✅
- **Branche :** `feat/r3-a17-windows-local-ocr`
- **Fichiers :** `core/os-adapter/Cargo.toml`, `core/os-adapter/src/windows.rs`
- **Pourquoi :** Les apps Electron/Canvas fermées (Discord, Spotify, certains jeux) renvoient souvent `< 3` nœuds exploitables en UI Automation (`IUIAutomation`). Au lieu d'envoyer une image (1 500 tokens) au LLM, on exécute l'OCR **localement sur le PC** et on renvoie uniquement des `UiNode` texte + coordonnées écran exactes (~70 tokens, **0 screenshot envoyé au LLM**).
- **À implémenter :**
  1. Ajouter les features WinRT de la crate `windows` déjà présente (`Media_Ocr`, `Graphics_Imaging`, `Storage_Streams` / `Foundation`) — aucune dépendance externe lourde.
  2. Dans `snapshot_active_window` (et `snapshot_window`), si UIA renvoie **`< 3` nœuds interactifs**, capturer uniquement la fenêtre active en mémoire (réutiliser la capture GDI `BitBlt` d'A6, jamais d'écriture disque), lancer `OcrEngine::TryCreateFromUserProfileLanguages()`, et convertir chaque ligne/bloc reconnu en `UiNode` avec ses **coordonnées écran physiques DPI-aware `(wx + rx, wy + ry, rw, rh)`** (`role: UiRole::Text` ou `UiRole::Other`, max 55 nœuds).
  3. Dégradation gracieuse si aucun pack de langue OCR Windows n'est disponible (retourne le snapshot UIA sans crash).
- **Critère de fin :**
  - Sur Discord Windows, `get_ui_tree(filter="<ami>")` trouve le pseudo avec son vrai rectangle cliquable en **< 350 ms**.
  - `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` : **100 % verts**.

---

## Tâche 2 — `A18` : Menus Contextuels Clic Droit & Glissement Souris Fluide ✅
- **Branche :** `feat/r3-a18-windows-context-glide`
- **Fichiers :** `core/os-adapter/src/windows.rs`
- **À implémenter :**
  1. **Glissement fluide en arc (`click_point`)** : avant le clic gauche/droit `SendInput`, interpoler le mouvement souris sur un léger arc de Bézier (10–18 étapes de ~8–10 ms) depuis la dernière position connue (désactivable avec `NONAME_INSTANT_MOUSE=1` pour garder les benchmarks instantanés).
  2. **Menus contextuels (clic droit)** : vérifier que `snapshot_active_window` détecte en priorité les popups contextuels Win32/UIA (`#32768`, `ControlType_Menu`, `MenuItem` comme *« Actualiser »*, *« Copier »*, *« Nouveau dossier »*) juste après un clic droit (`MouseButton::Right`).
- **Critère de fin :**
  - Test réel Windows : clic droit sur le Bureau ou Chrome → `get_ui_tree(filter="Actualiser")` → clic sur `Actualiser` avec mouvement fluide visible.
  - Tous les tests + `clippy -D warnings` verts.

---

## Tâche 3 — `A19` : Validation E2E Windows complète (`SYNC R3`) ✅
- **Branche :** `feat/r3-a19-windows-e2e`
- **Commandes :** `.\scripts\dev.ps1` (nouveau script 1-commande !)
- **4 scénarios à valider sur ton PC Windows 11 :**
  1. **Calculatrice Windows** : clics explicites sur les boutons (`100 + 100 = 200`).
  2. **Discord / app Electron** : lecture & clic via ton OCR local (**A17**).
  3. **Clic droit + menu contextuel** (**A18**).
  4. **Chrome/Edge + Extension `browser-bridge`** : tester le nouveau bouton **Ouvrir le dossier** dans *Bureau IA* → glisser-déposer dans `chrome://extensions`.
- **Critère de fin :** noter les résultats dans `CONTEXT.md` → on pourra ensuite taguer la release `.msi`/`.exe`/`.dmg` ensemble !

---

## Rappel commandes express (Windows PowerShell)
```powershell
git checkout main
git pull origin main
git checkout -b feat/r3-a17-windows-local-ocr

# Vérifications avant PR :
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
