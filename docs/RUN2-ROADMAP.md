# Run 2 — Roadmap Complète en 2 Files Parallèles (V0.2 → Release V1.0 Open Source)

> **Statut des Runs :**
> - ✅ **Run 1 (`docs/ROADMAP-V1.md`) — TERMINÉ** (A1→A6 Windows Core + B1→B6 App Tauri/Overlay/Multi-API + IPC `47890` + Extension `browser-bridge` `47891` + CI 5/5 verte).
> - 🚀 **Run 2 (ce document) — EN COURS** (5 Cycles · 20 tâches · 4 points de SYNC · Objectif : **V1.0 Open Source production-ready Windows + macOS**).

---

## Règle d'or anti-conflits (Zéro interférence Git)

| File | Propriétaire | Dossiers réservés | Ne PAS modifier seul |
| :--- | :--- | :--- | :--- |
| **File A — Core, OS & Benchmarks** | **Elies (Dev 1 · Windows)** | `core/`, `benchmarks/` | `app/`, `extensions/` |
| **File B — App, Multi-IA, Extension & Packaging** | **Drissa (Dev 2 · macOS)** | `app/`, `extensions/` | `core/`, `benchmarks/` |
| **Zone commune** | **Ensemble (aux SYNC)** | `protocol/`, `docs/`, `.github/`, `CONTEXT.md`, `README.md` | Toujours valider par PR ou lors d'un **SYNC** |

> **Convention de branches :** `feat/r2-a7-...` (File A) et `feat/r2-b7-...` (File B).  
> **Convention IA :** À la fin de chaque tâche, cocher `[x]` dans ce fichier et ajouter 3–5 lignes en haut de `CONTEXT.md` pour que l'autre dev et son IA aient le contexte exact dès leur `git pull`.

---

## Vue d'ensemble du Run 2 (5 Cycles · 4 SYNC)

```mermaid
flowchart TD
    R1["Run 1 termine (main vert Windows + Mac)"] --> A7
    R1 --> B7

    subgraph C1["Cycle 1 : Securite Complete & Multi-IA (Tours 1 & 2)"]
        A7["A7 : Durcissement Securite Core"] --> A8["A8 : Multi-Fenetres & Multi-Ecrans DPI"]
        B7["B7 : Multi-IA Tool Calling Universel"] --> B8["B8 : Vrai Mode Supervise dans Prompt"]
    end

    A8 --> S1["SYNC R2-1 : Test Supervise + Multi-IA sur Windows & Mac"]
    B8 --> S1

    S1 --> A9
    S1 --> B9

    subgraph C2["Cycle 2 : Pilotes Adaptatifs & Web Ultra-Rapide (Tours 3 & 4)"]
        A9["A9 : Pilotes Adaptatifs Natifs Windows"] --> A10["A10 : Reprise Auto & Self-Healing"]
        B9["B9 : Browser Bridge v2 (DOM JSON & Onglets)"] --> B10["B10 : Recettes / Skills par Site & App"]
    end

    A10 --> S2["SYNC R2-2 : 5 Scenarios Web + Apps < 5s & < 500 tok"]
    B10 --> S2

    S2 --> A11
    S2 --> B11

    subgraph C3["Cycle 3 : Parite macOS Core & Bureau IA Live (Tours 5 & 6)"]
        A11["A11 : core/os-adapter macOS Natif"] --> A12["A12 : Bureau Isole & Suivi Fenetres IA"]
        B11["B11 : Panneau Bureau IA Live & Mini-Barre"] --> B12["B12 : Templates Prompts & Export Workflows"]
    end

    A12 --> S3["SYNC R2-3 : Demo Bureau IA + Parite Windows/Mac"]
    B12 --> S3

    S3 --> A13
    S3 --> B13

    subgraph C4["Cycle 4 : Benchmarks, Sidecar & Installateurs (Tours 7 & 8)"]
        A13["A13 : Suite Benchmarks Automatises"] --> A14["A14 : Binaire Release & --doctor"]
        B13["B13 : Sidecar MCP Auto dans Tauri"] --> B14["B14 : GitHub Releases .msi / .exe / .dmg"]
    end

    A14 --> S4["SYNC R2-4 : Test PC Propre Windows & Mac (Release Candidate)"]
    B14 --> S4

    S4 --> A15
    S4 --> B15

    subgraph C5["Cycle 5 : Identite & Lancement Open Source V1.0 (Tours 9 & 10)"]
        A15["A15 : Audit Clippy, SECURITY.md & Docs Core"] --> A16["A16 : Rebranding Final core/"]
        B15["B15 : Rebranding Final app/ & Icones"] --> B16["B16 : README Vitrine, GIF & Release v1.0.0"]
    end

    A16 --> LAUNCH["RELEASE V1.0 OPEN SOURCE (Passage en Public)"]
    B16 --> LAUNCH
```

---

## Cycle 1 — Sécurité Complète & Multi-IA (Tours 1 & 2)

### File A — Elies (`core/`)

- [x] **A7 — Durcissement Sécurité & Garde-fous Core** (`feat/r2-a7-security-hardening`)
  - Ajouter côté `core/mcp-server` un filtre de sécurité défensif : refuser automatiquement les saisies dans les champs mot de passe/CB non autorisés, bloquer les clics critiques (paiement/validation commande/suppression définitive) sans confirmation explicite, et ajouter un coupe-circuit anti-boucle (ex. > 3 appels identiques consécutifs → erreur explicite guidant le LLM).
  - Vérifier qu'aucun secret/texte tapé n'apparaît dans les logs IPC ou stderr.
  - **Critère de fin :** tests unitaires dédiés qui valident chaque blocage + `cargo test --workspace` vert.

- [x] **A8 — Multi-Fenêtres & Multi-Écrans DPI Hétérogènes** (`feat/r2-a8-multi-window-monitor`)
  - Implémenter le ciblage par `window_id` dans `get_ui_tree` (déjà déclaré dans `protocol/mcp-tools.json`) + méthode `list_windows()` sur `OsAdapter` (pour lister les fenêtres visibles sans changer de fenêtre active).
  - Vérifier/corriger `SendInput` et `capture_region` sur configurations **multi-écrans** (coordonnées négatives écran de gauche + zoom DPI différent par écran).
  - **Critère de fin :** tests multi-écrans & `window_id` verts sur Windows + compilation macOS intacte.

### File B — Drissa (`app/` + `extensions/`)

- [x] **B7 — Multi-IA Tool Calling Universel** (`feat/r2-b7-multi-ai-tools`)
  - Étendre la boucle d'exécution bureau de `app/src-tauri/src/ai.rs` (aujourd'hui uniquement Gemini) à **Anthropic Claude** (`tool_use`), **OpenAI / Codex / DeepSeek / Mistral / OpenRouter** (`tools` / `tool_calls`), et **Ollama local** (modèles supportant le tool calling).
  - Partager le même moteur de traces, comptage réel des tokens/appels API, pruning des anciens arbres UI et coupe-circuit anti-boucle pour tous les providers.
  - **Critère de fin :** le même prompt bureau fonctionne avec au moins 2 providers différents (ex. Gemini + OpenAI/Claude/Ollama).

- [x] **B8 — Vrai Mode Supervisé dans le Prompt Intégré** (`feat/r2-b8-supervised-prompt`)
  - Relier le switch **`Supervisé / Autonome`** et les politiques de l'onglet **Paramètres → Permissions** directement à `DesktopExecutor` (`app/src-tauri/src/macos_exec.rs`).
  - En mode **Supervisé**, chaque action sensible (`launch_app`, `click_element`, `type_text`, `press_hotkey`, `manage_desktop`) ouvre la modale de consentement (*Autoriser 1× / Session / Refuser*) et bloque proprement jusqu'à la réponse de l'utilisateur (ou débloque immédiatement sur `Ctrl+Alt+Esc`).
  - **Critère de fin :** en Supervisé, impossible que le Prompt clique sans ton accord ; en Autonome, exécution fluide sous garde-fous.

### 🤝 SYNC R2-1 — Merge & Validation Cycle 1
1. Merge des PR **A7, A8, B7, B8** sur `main`.
2. Valider ensemble sur **Windows (Elies)** et **macOS (Drissa)** : test du mode Supervisé dans le Prompt intégré + test `core/mcp-server` avec `window_id`.
3. Décider si on expose un nouvel outil `list_windows` dans `protocol/mcp-tools.json`.
4. Mettre à jour `CONTEXT.md`.

---

## Cycle 2 — Pilotes Adaptatifs & Navigation Web Ultra-Rapide (Tours 3 & 4)

### File A — Elies (`core/`)

- [x] **A9 — Pilotes Adaptatifs Natifs Windows** (`feat/r2-a9-adaptive-drivers`)
  - Implémenter la détection d'application active (Navigateurs, Explorateur Windows, VS Code / Electron, Terminal, Bloc-notes/Office) dans `core/os-adapter/src/windows.rs` avec profils de filtrage adaptés (ex. prioriser barre d'adresse + onglets + zone contenu dans un navigateur, liste fichiers + chemin dans Explorer).
  - Mesurer la réduction moyenne de tokens sur 3 apps courantes.
  - **Critère de fin :** réduction mesurée des tokens sur Explorer/Chrome/VS Code + tests unitaires verts.

- [x] **A10 — Moteur de Reprise & Self-Healing** (`feat/r2-a10-self-healing`)
  - Si `click_element(id)` ou `type_text(id=...)` échoue parce que la fenêtre a bougé ou que le DOM/UIA a rafraîchi, tenter 1 ré-ancrage rapide par `(role, name)` avant d'échouer, et retourner un message d'erreur structuré + mini-delta pour que le LLM corrige au tour suivant sans boucler.
  - **Critère de fin :** tests unitaires de ré-ancrage réussis + zéro crash sur éléments disparus.

### File B — Drissa (`app/` + `extensions/`)

- [x] **B9 — Browser Bridge v2 (DOM JSON Ultra-Compact & Onglets)** (`feat/r2-b9-browser-bridge-v2`)
  - Améliorer `extensions/browser-bridge/` (`background.js` + `content.js`) :
    - Extraction structurée légère des résultats (titres + liens + prix/extraits en ~80 tokens) pour Wikipédia, Amazon, YouTube, GitHub, Google.
    - Commandes `list_tabs`, `switch_tab` et `back`/`forward` sans ouvrir d'onglets en double.
    - Détection non destructive des bandeaux cookies courants (lecture propre du contenu derrière).
  - Tester sur Comet/Chrome (Mac) et documenter la compatibilité Edge/Chrome (Windows).
  - **Critère de fin :** recherche + ouverture du bon article Wikipédia/produit Amazon en **2 tours max** (< 400 tokens).

- [x] **B10 — Recettes / Skills par Site & App** (`feat/r2-b10-app-skills`)
  - Créer un dossier `app/src-tauri/skills/` (ou profils intégrés) contenant des micro-guides compacts (< 60 tokens chacun) injectés uniquement quand l'utilisateur mentionne ou ouvre une app connue (Wikipédia, YouTube, GitHub, Amazon recherche sûre, Finder/Explorer, Notes/Bloc-notes).
  - **Critère de fin :** l'IA ne tâtonne plus sur les apps courantes et réussit du 1er coup.

### 🤝 SYNC R2-2 — Merge & Validation Cycle 2
1. Merge des PR **A9, A10, B9, B10** sur `main`.
2. **Test comparatif 5 scénarios** sur Windows et macOS (Wikipédia, YouTube, GitHub, Explorateur/Finder, Bloc-notes/TextEdit) : objectif **< 5 s** et **< 500 tokens** par scénario.
3. Mettre à jour `CONTEXT.md`.

---

## Cycle 3 — Parité macOS Core & Bureau IA Live (Tours 5 & 6)

### File A — Elies (`core/`)

- [x] **A11 — Implémentation macOS dans `core/os-adapter/src/macos.rs`** (`feat/r2-a11-core-macos-adapter`)
  - Porter le cœur d'exécution macOS dans `core/os-adapter/src/macos.rs` (réutilisation des appels Accessibility / CoreGraphics éprouvés dans `app/src-tauri/src/macos_exec.rs`) pour que `core/mcp-server` pilote nativement macOS en plus de Windows.
  - **Critère de fin :** `cargo test --workspace` vert sur macOS & Windows, et `core/mcp-server` fonctionne sans `--mock` sur Mac (validé par Drissa au SYNC R2-3).

- [x] **A12 — Bureau Isolé & Suivi des Fenêtres IA** (`feat/r2-a12-isolated-desktop`)
  - Améliorer `manage_desktop` sous Windows : suivi des fenêtres/PIDs ouverts pendant une session IA, retour automatique sur le bureau de l'utilisateur lors d'un `emergency_stop`, et nettoyage propre à la fermeture de session.
  - **Critère de fin :** l'IA peut ouvrir ses apps sur son bureau virtuel, et `Ctrl+Alt+Esc` ramène proprement l'utilisateur sur son bureau principal.

### File B — Drissa (`app/`)

- [x] **B11 — Panneau Bureau IA Live & Mini-Barre Flottante** (`feat/r2-b11-live-desktop-ui`)
  - Brancher les vrais boutons **Créer / Basculer / Fermer** du panneau **Bureau IA** sur `manage_desktop` (Windows) avec statut temps réel des fenêtres actives.
  - Ajouter une **mini-barre flottante discrète** (dans l'overlay ou petite pilule *always-on-top*) affichant l'action en cours + bouton **Pause / Stop** cliquable pendant que l'IA travaille en arrière-plan.
  - **Critère de fin :** on garde le contrôle visuel et 1 clic d'arrêt même quand la fenêtre principale est réduite.

- [x] **B12 — Templates de Prompts, Recherche Historique & Export Réglages** (`feat/r2-b12-workflows-templates`)
  - Permettre d'épingler/enregistrer un prompt réussi en **Template 1-clic** (ex. *« Résumer un article Wikipédia »*, *« Ouvrir mon espace de travail »*).
  - Ajouter une barre de recherche dans l'historique des conversations + export/import JSON des préférences/thème/templates (en excluant toujours les clés API).
  - **Critère de fin :** l'app devient agréable au quotidien sans retaper les mêmes prompts.

### 🤝 SYNC R2-3 — Merge & Validation Cycle 3
1. Merge des PR **A11, A12, B11, B12** sur `main`.
2. Validation croisée : Drissa teste `core/mcp-server` natif sur macOS (A11), Elies teste le panneau Bureau IA Live + mini-barre flottante sur Windows (B11 + A12).
3. Mettre à jour `CONTEXT.md`.

---

## Cycle 4 — Benchmarks, Sidecar & Installateurs (Tours 7 & 8)

### File A — Elies (`core/` + `benchmarks/`)

- [x] **A13 — Suite de Benchmarks Reproductibles** (`feat/r2-a13-benchmarks`)
  - Créer `benchmarks/` (script + rapport Markdown auto-généré) comparant sur 5 scénarios standards :
    - Latence (ms) : Arbre UI + Delta vs capture d'écran.
    - Tokens consommés : Arbre UI + Delta + Browser Bridge vs vision plein écran (~1 500 tok/frame).
    - Empreinte RAM du binaire `noname-mcp-server`.
  - **Critère de fin :** chiffres réels, reproductibles et prêts à publier dans le `README.md`.

- [x] **A14 — Binaire Release `noname-mcp-server` & `--doctor`** (`feat/r2-a14-release-binary`)
  - Ajouter un profil Cargo `[profile.release]` optimisé (`lto = true`, `codegen-units = 1`, `strip = true`) pour un binaire léger (< 5 Mo).
  - Ajouter les sous-commandes/flags `--version` et `--doctor` (vérifie UIA/Accessibilité, port IPC `47890`, permissions OS et imprime un diagnostic clair).
  - **Critère de fin :** `cargo build --release -p noname-mcp-server` rapide, léger, `--doctor` passe sur Windows et macOS.

### File B — Drissa (`app/` + `.github/`)

- [x] **B13 — Sidecar MCP Automatique & Configuration CLI 1-Clic** (`feat/r2-b13-mcp-sidecar`)
  - Configurer `noname-mcp-server` en **sidecar Tauri** (`externalBin` dans `tauri.conf.json`) pour que l'installateur embarque le serveur MCP sans demander à l'utilisateur d'installer Rust.
  - Améliorer l'onglet **Paramètres → CLI** pour pointer automatiquement vers le vrai chemin installé du sidecar (et tester la connexion en 1 clic).
  - **Critère de fin :** l'utilisateur final n'a plus jamais à compiler `core/` manuellement.

- [x] **B14 — Pipeline GitHub Releases (`.msi` / `.exe` / `.dmg` + Extension `.zip`)** (`feat/r2-b14-release-installers`)
  - Créer `.github/workflows/release.yml` déclenché sur tag `v*.*.*` : compile le sidecar + l'app Tauri sur `windows-latest` et `macos-latest`, pack l'extension `browser-bridge.zip` et publie un brouillon GitHub Release avec tous les artefacts prêts à télécharger.
  - **Critère de fin :** un tag test `v0.2.0-rc1` génère automatiquement les installateurs Windows et macOS en CI.

### 🤝 SYNC R2-4 — Merge & Test « PC Propre » (Release Candidate)
1. Merge des PR **A13, A14, B13, B14** sur `main`.
2. Installer le `.msi`/`.exe` sur Windows et le `.dmg` sur macOS **sans terminal dev** : vérifier le parcours complet en < 2 minutes (Onboarding → Clé API ou CLI MCP → 1re action avec curseur visible → `Ctrl+Alt+Esc`).
3. Lister et corriger ensemble les derniers bugs bloquants.

---

## Cycle 5 — Identité, Polissage & Sortie Open Source V1.0 (Tours 9 & 10)

### File A — Elies (`core/` + `docs/`)

- [x] **A15 — Audit Qualité, `SECURITY.md` & Guide Contributeur Core** (`feat/r2-a15-oss-core-docs`)
  - Zéro warning `cargo clippy --workspace --all-targets -- -D warnings`.
  - Rédiger `SECURITY.md` (modèle de menace, politique fail-closed, stockage local des clés, procédure de signalement) et `docs/ADAPTER-GUIDE.md` (comment contribuer un adaptateur Linux AT-SPI2).
  - **Critère de fin :** codebase `core/` irréprochable pour des contributeurs externes.

- [x] **A16 — Rebranding Final `core/`** (`feat/r2-a16-cluser-core-rebrand`)
  - Appliquer le **nom officiel** choisi ensemble dans `core/` (noms de binaire, logs, `--help`, `Cargo.toml`) en vérifiant toute la suite de tests.
  - **Critère de fin :** aucune trace résiduelle de `NoNameProject` côté `core/`.

### File B — Drissa (`app/` + `README.md`)

- [ ] **B15 — Rebranding Final `app/`, Icônes & Finitions UI/i18n** (`feat/r2-b15-rebrand-app`)
  - Appliquer le **nom officiel** dans `app/` (`tauri.conf.json`, titres, `extensions/browser-bridge/manifest.json`), générer le jeu complet d'icônes (`.ico`, `.icns`, `.png`), vérifier 100 % des traductions **FR / EN / 中文** et les thèmes Clair/Sombre.
  - **Critère de fin :** app visuellement irréprochable, aucun texte brut non traduit.

- [ ] **B16 — README Vitrine, Démo GIF & Lancement `v1.0.0`** (`feat/r2-b16-launch-v1`)
  - Finaliser `README.md` (présentation claire, GIF démo 30s du curseur IA + 5 ms DOM, tableau benchmark A13, liens de téléchargement `.exe`/`.dmg`, architecture MCP), ajouter `CONTRIBUTING.md` et templates d'Issues GitHub.
  - Publier le tag **`v1.0.0`** et passer le dépôt GitHub de **Privé → Public** !

---

## Comment démarrer chaque tâche (Rappel express pour les 2 devs & leurs IA)

```bash
git checkout main
git pull origin main
git checkout -b feat/r2-a7-security-hardening   # (ou feat/r2-b7-multi-ai-tools)
```

À la fin de la tâche :
1. Cocher `[x]` sur la tâche dans `docs/RUN2-ROADMAP.md`.
2. Ajouter une courte entrée en haut de `CONTEXT.md`.
3. Lancer les vérifications (`cargo test --workspace` pour File A ; `npm run build && cargo check` pour File B).
4. Pousser la branche et ouvrir une **Pull Request** vers `main`.
