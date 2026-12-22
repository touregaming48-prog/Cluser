# CONTEXT.md — Mémoire & Historique commun du projet

> **Pour les développeurs et leurs IA :** lisez ce fichier en début de session pour avoir tout le contexte à jour, puis ajoutez une entrée courte dans **Historique des sessions** à la fin de chaque fonctionnalité / PR.

---

## 1. Résumé du projet (Source de vérité)

- **Nom temporaire :** `NoNameProject` (Open Source, licence **MIT**)
- **Équipe :** 2 développeurs (travail en parallèle via GitHub + PR)
- **But :** Créer une application desktop qui donne à **n'importe quel CLI d'IA** (Claude Code, Gemini CLI, Codex, `agy`, etc.) un **bureau dédié**, un **curseur visible en direct** et un **clavier virtuel** pour piloter le PC **sans captures d'écran en boucle** (vitesse maximale + coût en tokens minimal).
- **Plateformes :** **Windows en priorité**, puis **macOS**.
- **Sécurité :** L'IA demande toujours les accès/permissions avant d'agir + bouton/raccourci d'arrêt d'urgence (`Ctrl+Alt+Esc`).

---

## 2. Décisions techniques actées (ADR)

| Date | Décision | Raison |
| :--- | :--- | :--- |
| 2026-12-22 | **Protocole MCP** (`protocol/mcp-tools.json`) | Standard ouvert compatible avec tous les CLI d'IA du terminal. |
| 2026-12-22 | **Zéro screenshot en boucle** (Arbre d'accessibilité + texte compact + diff delta) | Divise les tokens par 10–30× (`~50–150` tokens au snapshot, `~10–30` au delta) et réduit la latence à ~5–20 ms. |
| 2026-12-22 | **Stack `Rust` (`core/`) + `Tauri v2 / TypeScript` (`app/`)** | Performance maximale, faible RAM (< 20 Mo pour le core), 1 seul binaire léger pour l'open source, appels natifs directs Windows (`IUIAutomation`, `SendInput`) et macOS (`AXUIElement`, `CGEvent`). |
| 2026-12-22 | **Contrat partagé dans `protocol/`** | Permet aux 2 devs (et à leurs IA) de coder `core/` et `app/` en parallèle sans conflits Git. |
| 2026-12-22 | **Bureau dédié progressif (Windows)** | MVP avec overlay curseur visible + contrôle Windows direct ; V2 avec écran virtuel (Virtual Display Driver / IDD) affiché dans l'app pour isoler totalement le bureau de l'IA. |

---

## 3. État actuel des modules

| Module | Pôle | Statut | Prochaine étape concrète |
| :--- | :--- | :--- | :--- |
| `protocol/` | Commun | ✅ Base v0.1 posée | Valider les 8 outils MCP et types IPC avec le collaborateur |
| `core/protocol` | Dev 1 | ✅ Compilable + tests | Étendre si besoin (batching, filtre de rôles) |
| `core/os-adapter` | Dev 1 | 🟡 **A1 terminé** (`MockAdapter` + Windows UIA `snapshot_active_window`) | **A2** : implémenter `SendInput` (`click_point`, `type_text`, `press_hotkey`, `scroll`) dans `windows.rs` |
| `core/mcp-server` | Dev 1 | 🟡 Serveur stdio MCP fonctionnel en `--mock` | Connecter le bridge IPC vers `app/` (curseur + permissions) |
| `app/` | Dev 2 | 🟡 **B1 terminé** (Tauri v2 + Prompt + Activité) | **B2** : fenêtre overlay transparente + curseur IA visible |
| CI GitHub Actions | Commun | ✅ Configurée (`windows-latest` + `macos-latest`) | Vérifier le premier run vert sur GitHub Actions |

---

## 4. Historique des sessions (Journal chronologique)

> **Format d'une nouvelle entrée (copier-coller en haut de la liste) :**
> ```markdown
> ### YYYY-MM-DD — [Prénom / Dev 1 ou 2] (`branche` ou `commit`)
> - **Fait :** ...
> - **Décisions / Changements de contrat :** ...
> - **Blocages / Points d'attention :** ...
> - **Prochaine étape :** ...
> ```

### 2026-12-22 — Elies / Dev 1 (`feat/a1-windows-uia`)
- **Fait :**
  - Ajout de la crate `windows` (`0.101`, ciblée `cfg(windows)`) dans `core/os-adapter/Cargo.toml`.
  - Implémentation de `snapshot_active_window` dans `core/os-adapter/src/windows.rs` (`GetForegroundWindow` + `IUIAutomation` avec `IUIAutomationCacheRequest` en mode `TreeScope_Subtree` + `AutomationElementMode_None`, filtrage offscreen/conteneurs, masquage des champs mots de passe, troncature/normalisation mono-ligne).
  - Ajout des tests unitaires et du test d'intégration Windows (`snapshot_foreground_window`) validé sur Windows 11 Bloc-notes (27 nœuds, ≈184 tokens — `debug`: cold 101 ms / warm 30,7 ms ; `release`: cold 96,7 ms / warm 51,2 ms ; descendu depuis 288,7 ms sans cache de sous-arbre).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/` ni `app/` (compilation macOS préservée).
- **Prochaine étape :** Relecture et merge de la PR A1 par Drissa, puis démarrage de **A2** (`feat/a2-windows-input` : `SendInput` clics & clavier).

### 2026-12-22 — Drissa (`main`, merge B1)
- **Fait :**
  - Initialisation complète de l'app desktop **Tauri v2 + Vite + TypeScript** dans `app/` (compilée et testée sur macOS).
  - Design UI/UX épuré style Apple × ChatGPT × Cursor × Bevel × Uber (thème Clair / Sombre mémorisé, sidebar épurée).
  - Ajout de la page **Prompt** avec sélecteur de CLI & Modèle (Claude Code, Gemini CLI, Codex CLI, Local Ollama), switch Supervisé/Autonome, suggestions et traces d'outils MCP synchronisées avec l'onglet **Activité**.
  - Invitation collaborateur envoyée à `vfvvegegegeebeb` (`ets`).
- **Prochaine étape :** **B2** (`feat/b2-cursor-overlay` : fenêtre transparente *click-through* + curseur IA animé visible sur l'écran) en parallèle de **A1** (`feat/a1-windows-uia` côté collaborateur).

### 2026-12-22 — Drissa (`main`, roadmap V1 + Rust)
- **Fait :**
  - Ajout de la feuille de route complète en 2 files parallèles sans conflits (`docs/ROADMAP-V1.md`) : File A (`core/`, A1→A6) et File B (`app/`, B1→B6) rythmées par 3 points de synchronisation (`SYNC 1`, `SYNC 2`, `SYNC 3`) jusqu'à la `RELEASE V1`.
  - Installation locale de Rust sur le Mac de Drissa et vérification de `cargo test --workspace`.
- **Prochaine étape :** Répartir File A / File B avec le collaborateur puis démarrer en parallèle **A1** (`feat/a1-windows-uia`) et **B1** (`feat/b1-tauri-init`).

### 2026-12-22 — Drissa (`main`, init)
- **Fait :**
  - Cadrage complet de la vision projet et génération du cahier des charges PDF (`docs/cahier-des-charges.pdf`).
  - Création du dépôt GitHub `touregaming48-prog/NoNameProject` (Privé au démarrage, passage en Public pour la release Open Source).
  - Mise en place du monorepo initial : `protocol/` (8 outils MCP, schéma arbre UI, événements IPC), workspace Rust `core/` (`protocol`, `os-adapter` avec `MockAdapter` + stubs Windows/macOS, `mcp-server` stdio), base `app/` Tauri v2 et CI GitHub Actions (Windows + macOS).
  - Ajout du système de mémoire partagée (`CONTEXT.md`, `AGENTS.md`, `CLAUDE.md`) pour synchroniser les IA des deux développeurs.
- **Décisions / Changements de contrat :** Stack retenue : `Rust + Tauri v2 + TypeScript`, protocole `MCP`, Windows prioritaire.
- **Blocages / Points d'attention :** `rustc`/`cargo` pas encore installé sur le Mac de Drissa (tests Rust vérifiés par la CI GitHub Actions en attendant).
- **Prochaine étape :**
  1. Inviter le collaborateur sur GitHub et choisir ensemble la répartition Dev 1 (`core/`) / Dev 2 (`app/`).
  2. Lancer en parallèle : implémentation Windows UI Automation (`core/os-adapter/src/windows.rs`) et init Tauri v2 + overlay curseur (`app/`).
