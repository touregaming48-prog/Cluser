# Run 1 — Roadmap V1 Initiale (TERMINÉ ✅)

> **Statut : Run 1 terminé le 2026-12-22/23** (A1→A6 + B1→B6 base + SYNC 1 + CI 5/5 verte).  
> ➡️ **Plan actif pour la suite : [docs/RUN2-ROADMAP.md](RUN2-ROADMAP.md) (Run 2 — 5 Cycles, A7→A16 & B7→B16).**

Ce document archive le **Run 1** en 2 files parallèles.

---

## Règle d'or anti-conflits (Zéro interférence)

| File | Dossier réservé | Ce que tu ne touches PAS tout seul |
| :--- | :--- | :--- |
| **File A — Dev 1 (Moteur OS & MCP)** | Uniquement `core/` | `app/` |
| **File B — Dev 2 (App, Curseur & Sécu)** | Uniquement `app/` | `core/` |
| **Zone commune** | `protocol/` et `CONTEXT.md` | Modifiés ensemble lors des **SYNC** (ou via petite PR validée à 2) |

---

## Vue d'ensemble des 2 files et des points de Merge

```mermaid
flowchart TD
    START["Depart : main pret"] --> A1
    START --> B1

    subgraph C1["Cycle 1 : Fondations (Tours 1 & 2)"]
        A1["File A1 : Windows UI Automation"] --> A2["File A2 : Clics & Clavier SendInput"]
        B1["File B1 : Init Tauri v2 + Dashboard"] --> B2["File B2 : Overlay Curseur IA visible"]
    end

    A2 --> S1["SYNC 1 : Merge + Liaison IPC (L'IA clique et on voit son curseur)"]
    B2 --> S1

    S1 --> A3
    S1 --> B3

    subgraph C2["Cycle 2 : Securite & Tokens Max (Tours 3 & 4)"]
        A3["File A3 : Gardien Permissions & Stop"] --> A4["File A4 : Batch actions + Delta opti"]
        B3["File B3 : Popup Consentement + Ctrl+Alt+Esc"] --> B4["File B4 : Config CLI 1-clic + Stats tokens"]
    end

    A4 --> S2["SYNC 2 : Merge + Test Alpha securisee bout-en-bout"]
    B4 --> S2

    S2 --> A5
    S2 --> B5

    subgraph C3["Cycle 3 : Bureau dedie & Packaging (Tours 5 & 6)"]
        A5["File A5 : Bureau dedie Windows"] --> A6["File A6 : Opti Navigateur + Fallback zone"]
        B5["File B5 : UI Gestion Bureau IA"] --> B6["File B6 : Onboarding + Installateur Windows"]
    end

    A6 --> S3["SYNC 3 : Merge + Test sur PC propre (Release Candidate)"]
    B6 --> S3

    S3 --> REL["RELEASE V1 : Benchmark, GIF demo, GitHub Release & Passage en Public"]
```

---

## Cycle 1 — Fondations & Premiers Signes de Vie (Tours 1 & 2)

### File A (Dev 1 — `core/`)

- [x] **A1 — Lecture Windows UI Automation** (`feat/a1-windows-uia`)
  - Ajouter la crate `windows` dans `core/os-adapter/Cargo.toml` (`Win32_UI_Accessibility`, `Win32_UI_WindowsAndMessaging`, `Win32_UI_Input_KeyboardAndMouse`).
  - Implémenter `snapshot_active_window` dans `core/os-adapter/src/windows.rs` : lire la fenêtre active (`GetForegroundWindow` + `IUIAutomation`), filtrer les éléments invisibles/décoratifs et extraire rôle, nom, valeur et rectangle `(x, y, w, h)`.
  - **Critère de fin :** `cargo test` passe et un test imprime l'arbre compact de Notepad ou Chrome en **< 50 ms**.

- [x] **A2 — Clics & Clavier natifs Windows** (`feat/a2-windows-input`)
  - Implémenter `click_point`, `type_text` (Unicode), `press_hotkey` et `scroll` via `SendInput` dans `core/os-adapter/src/windows.rs`.
  - Tester `core/mcp-server` (sans `--mock`) directement branché à un CLI d'IA.
  - **Critère de fin :** un CLI d'IA peut lire Notepad, y taper du texte et cliquer un bouton **sans aucun screenshot**.

### File B (Dev 2 — `app/`)

- [x] **B1 — Init Tauri v2 + Dashboard + Page Prompt** (`feat/b1-tauri-init`)
  - Initialiser le projet Tauri v2 + Vite + TypeScript dans `app/` (`src-tauri/` + `src/`).
  - Construire le Dashboard de base : statut MCP, flux des actions en direct, bouton Pause / Stop (testé avec de fausses données basées sur `protocol/ipc-events.ts`).
  - **Critère de fin :** `npm run tauri dev` lance l'app proprement sans erreur.

- [x] **B2 — Fenêtre Overlay Curseur IA visible** (`feat/b2-cursor-overlay`)
  - Créer une 2e fenêtre Tauri transparente, sans bordure, plein écran, **toujours au premier plan et *click-through*** (ne bloque jamais les clics de l'utilisateur).
  - Animer un **curseur IA** qui glisse vers `(x, y)`, affiche un halo au clic, surligne `target_bounds` et affiche un petit label d'action (ex. *« Clic : Enregistrer »*).
  - Ajouter un bouton « Simuler clic IA » dans le Dashboard pour tester tout seul.
  - **Critère de fin :** le curseur IA se déplace fluidement au-dessus de tes autres applis sans gêner ta souris.

### 🤝 SYNC 1 — Mise en commun & Merge #1
1. ~~Relecture croisée + merge des PR **A1, A2, B1, B2** dans `main`.~~ ✅
2. ~~**Branchement ensemble (1–2h)** : connecter `core/mcp-server` et `app/` via un **WebSocket local** (`ws://127.0.0.1:47890`) pour envoyer `cursor_move`, `cursor_click`, `keyboard_activity` et `action_log`.~~ ✅ (`feat/sync1-ipc-bridge`)
3. **Validation SYNC 1 :** un CLI d'IA pilote Notepad → tu vois le curseur IA bouger et cliquer en direct + logs dans le Dashboard.
4. ~~Mettre à jour `CONTEXT.md`.~~ ✅

---

## Cycle 2 — Sécurité, Permissions & Vitesse Max (Tours 3 & 4)

### File A (Dev 1 — `core/`)

- [x] **A3 — Gardien de Permissions & Arrêt d'urgence** (`feat/a3-permission-gate`)
  - Avant chaque action sensible (`mouse_keyboard`, `launch_app`, `manage_desktop`), envoyer `permission_request` sur le WebSocket IPC et **bloquer** tant que `permission_response (granted: true)` n'est pas reçu.
  - Gérer `emergency_stop` et `set_paused` pour couper immédiatement l'exécution.
  - **Critère de fin :** impossible d'agir sans accord utilisateur, et `emergency_stop` stoppe tout en < 50 ms.

- [x] **A4 — Optimisation Tokens : Batching + Delta + `launch_app`** (`feat/a4-batch-and-delta`)
  - Implémenter `batch_actions` (enchaîner plusieurs actions en 1 seul appel LLM), `scroll_element` et `launch_app`.
  - Affiner le filtre UIA (tronquer les textes trop longs, dédupliquer, calculer `estimated_tokens` et `estimated_tokens_saved`).
  - **Critère de fin :** un scénario de 5 actions consomme **< 400 tokens au total** (contre ~7 500+ en screenshots).

### File B (Dev 2 — `app/`)

- [x] **B3 — Modale de Permissions & Raccourci d'urgence** (`feat/b3-permissions-ui` — intégré dans `main`)
  - Afficher une popup claire à chaque `permission_request` : action demandée + boutons **Autoriser 1 fois / Autoriser pour la session / Refuser**.
  - Enregistrer le raccourci global **`Ctrl+Alt+Esc`** (Tauri global shortcut) qui déclenche `emergency_stop` même en arrière-plan.
  - **Critère de fin :** chaque demande est claire, réactive, et `Ctrl+Alt+Esc` fige tout immédiatement.

- [x] **B4 — Connecteur CLI en 1 clic & Compteur Tokens** (`feat/b4-cli-connector-stats` — intégré dans `main`)
  - Écran « Connecter mon CLI » générant automatiquement le bloc de config MCP pour **Claude Code**, **Gemini CLI** et **Codex CLI**.
  - Widgets en direct dans le Dashboard : **tokens consommés**, **tokens économisés (%)**, temps moyen par action.
  - **Critère de fin :** connecter un CLI d'IA prend moins de 30 secondes.

### 🤝 SYNC 2 — Mise en commun & Merge #2
1. Relecture croisée + merge des PR **A3, A4, B3, B4** dans `main`.
2. **Validation SYNC 2 (Alpha sécurisée) :** lancer une app via le CLI, valider la popup de permission, exécuter un `batch_actions`, vérifier les stats de tokens et couper en plein vol avec `Ctrl+Alt+Esc`.
3. Mettre à jour `CONTEXT.md`.

---

## Cycle 3 — Bureau Dédié, Web & Packaging (Tours 5 & 6)

### File A (Dev 1 — `core/`)

- [x] **A5 — Bureau dédié Windows** (`feat/a5-windows-desktop`)
  - Implémenter `manage_desktop` (`create`, `list`, `switch`, `close`) sous Windows (bureaux virtuels Windows + préparation écran virtuel IDD pour l'isolation complète en V1.1/V2).
  - **Critère de fin :** l'IA peut créer son propre espace et y ouvrir ses fenêtres.

- [x] **A6 — Opti Navigateur Web + Fallback Vision ciblé** (`feat/a6-browser-and-fallback`)
  - Améliorer la lecture des pages web dans Chrome/Edge (accessibilité web UIA ou bridge CDP léger).
  - Ajouter un outil optionnel `get_region_screenshot` réservé uniquement aux éléments opaques (canvas, images) sur zone réduite.
  - **Critère de fin :** l'IA remplit un formulaire web ou navigue sur GitHub de façon rapide et fiable.

### File B (Dev 2 — `app/`)

- [x] **B5 — Contrôle du Bureau IA dans l'interface** (`feat/b5-desktop-view-ui` — UI + export JSON intégrés dans `main`)
  - Ajouter dans le Dashboard un panneau « Bureau IA » : créer/fermer le bureau, basculer dessus, voir les apps ouvertes, exporter le journal de session.
  - **Critère de fin :** tout le cycle de vie du bureau de l'IA se pilote depuis l'app.

- [ ] **B6 — Onboarding & Installateur Windows** (`feat/b6-polish-installer` — onboarding 3 étapes fait, reste packaging `.msi`/`.exe` en SYNC 3)
  - Ajouter un court écran de bienvenue (3 étapes : permissions, test curseur, copie config CLI).
  - Configurer `noname-mcp-server` en **sidecar Tauri** et générer l'installateur Windows (`.msi` / `.exe`).
  - **Critère de fin :** un double-clic installe l'app + le serveur MCP prêts à l'emploi.

### 🤝 SYNC 3 — Mise en commun & Merge #3 (Release Candidate)
1. Relecture croisée + merge des PR **A5, A6, B5, B6** dans `main`.
2. **Test « PC propre » :** installer le `.msi`/`.exe` sur une machine Windows, tester 3 scénarios complets (Notepad, Fichiers, Navigateur).
3. Corriger ensemble les derniers bugs bloquants.

---

## Cycle 4 — Release V1 Open Source (Tour 7 — Ensemble)

- [ ] **V1.0 — Publication GitHub** (`feat/v1-release`)
  1. Choisir et appliquer le **nom final** du projet (remplacer `NoNameProject` si besoin).
  2. Mesurer un **vrai benchmark** (vitesse + tokens vs captures d'écran) et enregistrer un **GIF / vidéo démo de 45s**.
  3. Finaliser `README.md`, créer le tag **`v0.1.0`** avec l'installateur Windows en pièce jointe (GitHub Releases).
  4. Passer le dépôt de **Privé → Public** !

> **Après la V1 (V1.1 — Portage macOS) :** toute la base (`protocol/`, `mcp-server`, `app/`) est déjà prête — il suffira d'implémenter `core/os-adapter/src/macos.rs` (`AXUIElement` + `CGEvent`) et de compiler le `.dmg`.

---

## Antisèche Git (pour ne jamais perdre de code)

### Avant de commencer une nouvelle tâche (ex. A1 ou B1)
```bash
git checkout main
git pull origin main
git checkout -b feat/a1-windows-uia
```

### Quand ta tâche est finie
```bash
cargo test --workspace          # (si tu es sur File A)
git add .
git commit -m "feat(core): implement Windows UI Automation tree reader"
git push -u origin feat/a1-windows-uia
```
→ Ensuite, ouvre une **Pull Request** sur GitHub et envoie le lien à ton collabo.

### Après un SYNC (quand les PR sont mergées dans `main`)
```bash
git checkout main
git pull origin main
```
→ Puis repars sur une nouvelle branche propre pour le tour suivant !
