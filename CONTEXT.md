# CONTEXT.md — Mémoire & Historique commun du projet

> **Pour les développeurs et leurs IA :** lisez ce fichier et le **plan actif Run 2 ([docs/RUN2-ROADMAP.md](docs/RUN2-ROADMAP.md))** en début de session, puis ajoutez une entrée courte dans **Historique des sessions** (et cochez `[x]` dans `docs/RUN2-ROADMAP.md`) à la fin de chaque fonctionnalité / PR.
>
> - ✅ **Run 1** (`docs/ROADMAP-V1.md`) & **Run 2** (`docs/RUN2-ROADMAP.md`) : terminés (`A1→A15 ✅`, `B1→B14 ✅`, Onboarding OSS livré, nom `NoNameProject` conservé).
> - ✅ **Run 3** (`docs/RUN3-ROADMAP.md` · fiche dédiée Elies : **`docs/RUN3-ELIES.md`**) : **Perception 3 Étages (DOM 5 ms + AX/UIA natif + OCR Local On-Device 0 token image)** — **100 % TERMINÉ (`A17→A19 ✅`, `B17→B19 ✅`) !** Prêt pour le tag Release `v0.1.0` / `v1.0.0` + passage en dépôt Public.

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
| 2026-12-22 | **Routage adaptatif par app (Adaptive Drivers)** | Choisit automatiquement le canal le plus léger selon l'app : 1) API/JSON/CLI/CDP natif (~10–40 tok), 2) Arbre d'accessibilité OS (~50–180 tok), 3) Capture ciblée en dernier recours. |
| 2026-12-22 | **Bureau dédié progressif (Windows)** | MVP avec overlay curseur visible + contrôle Windows direct ; V2 avec écran virtuel (Virtual Display Driver / IDD) affiché dans l'app pour isoler totalement le bureau de l'IA. |

---

## 3. État actuel des modules

| Module | Pôle | Statut | Prochaine étape concrète |
| :--- | :--- | :--- | :--- |
| `protocol/` | Commun | ✅ v0.2 validée (`filter` + `get_region_screenshot`) | Contrat synchronisé entre `core/`, `app/` et CLIs externes |
| `core/protocol` | Dev 1 | ✅ Compilable + tests (`stabilize_ids`, `estimate_tokens_saved`) | Prêt pour V1 |
| `core/os-adapter` | Dev 1 | ✅ **Run 3 complet — 3 étages Windows + macOS natifs (A11, A12, A17, A18, A19 ✅)** (UIA/AX-JXA, **`Windows.Media.Ocr` local**, **glissement Bézier & menus clic droit**, E2E Windows 11 validée) | Prêt pour **Release V1** (`v0.1.0` / `v1.0.0`) |
| `core/mcp-server` | Dev 1 | ✅ **Run 1→3 complets (A7→A15, A19 ✅)** (9 outils MCP, sécurité, self-healing, bureau isolé, **release `0,89 Mo` LTO/strip (`936 448` o) + `--doctor` 4/4 OK**, **Clippy `-D warnings` 0 warning**) | Prêt pour **Release V1** (`v0.1.0` / `v1.0.0`) |
| `app/` | Dev 2 | ✅ **Cycles 1→4 terminés (B7→B14 ✅)** (Multi-IA 7 providers, Mode Supervisé, Bureau IA live + HUD flottant, Templates/Recherche/Export, Sidecar + `--doctor`, curseur Bézier) | **Cycle 5** : Rebranding final **B15** & **README/Release v1.0.0** (**B16**) |
| `benchmarks/` | Dev 1 | ✅ **Suite reproductible A13** (`bench.mjs`, `REPORT.md`, `results.json`, `run.ps1`) | Chiffres réels prêts à intégrer dans `README.md` |
| CI GitHub Actions | Commun | ✅ `ci.yml` (`core-rust` + `app-tauri`) + **`release.yml`** (`.msi`/`.exe`/`.dmg` + extension `.zip`) | Tag `v0.2.0-rc1` ou `v1.0.0` prêt à publier |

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

### 2026-12-26 — Elies / Dev 1 (`fix/v1-prelaunch-core-polish`, **Polissage pré-lancement V1 : filtre Overlay/HUD + note Clippy macOS + installateurs Windows `d09a6c1` ✅**)
- **Fait :**
  - **Filtre `Cluser Overlay` / `Cluser HUD` (`core/os-adapter/src/windows.rs`)** : exclut les fenêtres transparentes internes de `list_windows()` (`is_internal_overlay_window_title` + test unitaire — le commit `5e87a68` avait été poussé juste après le merge de la PR #23).
  - **Note Clippy macOS de Drissa (`core/mcp-server/src/main.rs:44` & `:951`)** : `MacosAdapter::default()` → `MacosAdapter` (0 warning `clippy -D warnings` sur macOS et Windows).
  - **Validation & rebuild Windows 11 complet sur `d09a6c1` (23 commits matin de Drissa inclus)** : `core/` (`fmt` OK, `clippy -D warnings` **0 warning**, **86/86 tests**), `app/` build (**`845 ms`**), `app/src-tauri` (**16/16 tests**).
  - **Nouveaux installateurs Windows finaux (avec `browser-bridge v0.3.0` + `skills/` + multi-écrans + sécurité native) :** `Cluser_0.1.0_x64_en-US.msi` (**`5,10 Mio`**) & `Cluser_0.1.0_x64-setup.exe` (**`3,63 Mio`**).
- **Prochaine étape :** Merge PR #24, passage **Public** + tag Release **`v1.0.0`** à 15h avec Idrissa !

### 2026-12-26 — Drissa / Dev 2 (`main`, **Audit qualité V1 « Silicon Valley » : sécurité native, Accessibilité macOS, Ollama dynamique, UX 1re ouverture & 0 warning Clippy ✅**)
- **Fait :**
  - **Défense en profondeur (`app/src-tauri/src/macos_exec.rs`, `extensions/browser-bridge/content.js`)** : garde-fous Rust natifs bloquant les clics irréversibles (paiement / achat 1-clic / suppression compte FR+EN) et la saisie dans les champs sensibles (mot de passe / CB / CVV / OTP) jusque dans le Prompt intégré (+ test unitaire dédié).
  - **Accessibilité macOS 1-clic (`app/src-tauri/src/lib.rs`, `app/src/main.ts`)** : détection native `AXIsProcessTrusted()` + bouton direct vers *Réglages Système → Accessibilité* + *Revérifier* pour éviter l'échec silencieux des clics sur macOS.
  - **Ollama auto-détecté (`ai.rs`, `lib.rs`, `main.ts`)** : `num_ctx: 16384`, `temperature: 0.2`, découverte auto des modèles locaux (`GET /api/tags`) pour éviter tout `404 model not found` + messages d'erreurs humains FR/EN sur tous les providers (401/429/timeout/Ollama offline) + bouton **`↻ Réessayer`** sur les bulles d'erreur + sauvegarde instantanée des clés API sur `input`.
  - **Onboarding 4 étapes + Extensions `Installées / Disponibles` + Browser Bridge `v0.3.0`** : popup sombre Cluser avec logo/badge, test DOM 5 ms, pause/reprise, proposition intelligente à la 1re requête Web, bilinguisme FR/EN, kit Chrome Web Store (`docs/CHROME-WEB-STORE.md`, `docs/PRIVACY-EXTENSION.md`, promo `440×280`), et bundling complet macOS `.dmg` (`8,57 Mio` avec sidecar MCP + helper Swift + `browser-bridge` + `skills/*.md` + `RunEvent::Reopen` Dock).
  - **Qualité stricte (`app/`) :** `npm run build` (`93 ms`) ✅, `cargo clippy --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test` (**13/13 passés**) ✅.
- **Mini note macOS pour Elies (`core/mcp-server/src/main.rs:44` & `:951`) :** sous Rust macOS récent, `clippy -D warnings` signale 2 fois `MacosAdapter::default()` → `MacosAdapter` (invisible sur Windows car sous `#[cfg(target_os = "macos")]`).

### 2026-12-26 — Elies / Dev 1 (`fix/v1-windows-installer-polish`, **Finitions installateur Windows V1 validées avec Idrissa ✅**)
- **Fait (suite au test réel de `Cluser_0.1.0_x64-setup.exe` sur Windows 11, autorisé par Idrissa) :**
  - **Extension `browser-bridge/` embarquée récursivement (`app/src-tauri/tauri.conf.json`, `lib.rs`)** : `"resources": ["resources/**/*"]` + fallback `res_dir.join("resources")` dans `resolve_mcp_binary_info` et `resolve_extension_dir`. Vérifié dans `main.wxs` (`manifest.json`, `background.js`, `content.js`, `icons/icon16|48|128.png` inclus !).
  - **Binaire `Cluser.exe` & icône setup NSIS (`app/src-tauri/Cargo.toml`, `tauri.conf.json`)** : `[[bin]] name = "Cluser"`, `mainBinaryName: "Cluser"`, titres overlay/HUD `Cluser Overlay`/`Cluser HUD`, `bundle.windows.nsis.installerIcon: "icons/icon.ico"` + fallback `noname-desktop-app` ajouté dans `core/mcp-server/src/ipc.rs`.
  - **Détection OS & UI (`app/src/main.ts`, `styles.css`, `README.md`)** : détection Windows initiale + `render()` immédiat après `get_app_status`, suppression de `text-transform: capitalize` sur `.os-label` (`macOS · FR` / `Windows · FR`), modèle onboarding dynamique (`getSelectedModel().name`), note **Windows SmartScreen** + taille release **`0,91 Mo`** dans `README.md`.
  - **Installateurs reconstruits & vérifiés :** `Cluser_0.1.0_x64_en-US.msi` (**`4,99 Mio`**) & `Cluser_0.1.0_x64-setup.exe` (**`3,57 Mio`**), binaire `Cluser.exe` confirmé.
  - **Tests :** `cargo fmt --all -- --check` ✅, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test --workspace` (**85/85 passés**) ✅, `app/` build (**`301 ms`**) ✅, `app/src-tauri` (**10/10 passés**) ✅.
- **Prochaine étape :** Merge PR #23, test final `.exe` (Elies) & `.dmg` (Idrissa) demain matin, passage **Public** + tag Release **`v1.0.0`**.

### 2026-12-26 — Elies / Dev 1 (`feat/r2-a16-cluser-core-rebrand`, **A16 Cluser Core + auto-wake `--background` + fix Windows `E0596` + installateurs `.msi`/`.exe` vérifiés ✅**)
- **Fait :**
  - **Fix compil Windows (`app/src-tauri/src/macos_exec.rs:202`)** : les 8 commits Cluser d'Idrissa (`2dfc89f`) cassaient la compil Windows (`E0596: cannot borrow self.win_adapter as mutable` dans `active_window_anchor(&self, ...)`). Corrigé avec un `WindowsAdapter::default()` local (strictement Windows-only, 0 impact macOS).
  - **A16 — Rebranding `Cluser` (`core/` + `benchmarks/` + `docs/RUN2-ROADMAP.md`)** : bannières/messages `--doctor`, `--help`, fail-closed IPC et rapports `benchmarks/` passés à **Cluser** (noms Cargo/binaire `noname-mcp-server` conservés pour compatibilité) + support des variables `CLUSER_IPC_URL`, `CLUSER_INSTANT_MOUSE`, `CLUSER_KEEP_CURSOR` (fallback `NONAME_*`).
  - **Réveil automatique `Cluser --background` (`core/mcp-server/src/ipc.rs`)** : si `127.0.0.1:47890` est fermé au démarrage de `IpcClient::start`, tente un lancement silencieux du binaire `Cluser` en `--background` (désactivable via `CLUSER_NO_AUTO_WAKE=1`, chemin surchargeable via `CLUSER_APP_BIN`).
  - **Installateurs Windows réels générés et vérifiés (`npx tauri build`)** :
    - **`Cluser_0.1.0_x64_en-US.msi`** : **`4,94 Mio` (`5 181 440` o)**
    - **`Cluser_0.1.0_x64-setup.exe`** : **`3,40 Mio` (`3 564 521` o)**
    - Sidecar embarqué `noname-mcp-server.exe` : **`0,91 Mo` (`951 296` o)** + `resources/browser-bridge/` inclus.
  - **Tests :** `cargo fmt --all -- --check` ✅, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test --workspace` (**85/85 passés** : `44` mcp-server, `37` os-adapter + 6 ignorés, `4` protocol) ✅, `app/src-tauri` `cargo test` (**10/10 passés**) ✅, `app/` build (**285 ms**) ✅.
- **Décisions / Changements de contrat :** Un seul correctif minimal Windows-only dans `app/src-tauri/src/macos_exec.rs` (2 lignes) pour débloquer la release Windows 11.
- **Prochaine étape :** Merge PR #22, test rapide de `Cluser_0.1.0_x64-setup.exe` / `.msi` avec Idrissa demain à 10h, puis passage en **Public** + tag Release **`v1.0.0`** !

### 2026-12-25 — Drissa / Dev 2 (`main`, **Identité officielle Cluser + Logo OS + Mode Arrière-Plan Tray transparent ✅**)
- **Fait :**
  - **Identité Cluser & Logos natifs** : logo obsidienne `#05060A` détouré en variantes dédiées macOS (`icon.icns` squircle + `icon.png`), Windows (`icon.ico` multi-résolutions `16→256 px`), glyphe vectoriel minimaliste dans la sidebar, icônes extension `browser-bridge`, hero logo `README.md` et assets GitHub (`docs/assets/cluser-avatar-github.png`, `cluser-social-preview.png`).
  - **UX & fluidité** : transition GPU 240 ms de la barre latérale sans re-render DOM, scrollbars fines cross-OS, pied de barre compact.
  - **Mode Arrière-Plan transparent & System Tray (`app/src-tauri/src/lib.rs`, `ipc.rs`, `Cargo.toml`)** : icône permanente dans la barre de menu macOS / System Tray Windows (*Ouvrir Cluser / Arrêt d'urgence Ctrl+Alt+Esc / Quitter*), flag `--background` / `--tray` (zéro fenêtre principale encombrante mais curseur IA + HUD Pause/Stop + affichage auto de la fenêtre en cas de demande de permission MCP).
  - **Audit pré-Public** : 0 secret, 0 `.env` dans l'historique Git, 0 chemin personnel, `66/66` tests verts sur macOS.
- **Note pour Elies (optionnel v0.2) :** `Cluser --background` est désormais prêt dans `app/` si tu veux que `core/mcp-server` puisse réveiller Cluser en arrière-plan automatiquement quand `127.0.0.1:47890` ne répond pas.

### 2026-12-25 — Elies / Dev 1 (`feat/r3-windows-cursor-restore`, **Validation Windows B18/B19 + parité restauration curseur ✅**)
- **Fait :**
  - **Validation Windows 11 des commits `B18` + `B19` d'Idrissa** : `app/` `npm.cmd run build` ✅ (`568 ms`), `app/src-tauri` `cargo test` (**9/9 passés** ✅, `close_app` Windows compile et passe), `core/` **83/83 passés**, **0 warning `clippy`**.
  - **Parité restauration du curseur physique Windows (`core/os-adapter/src/windows.rs`)** : dans `click_point`, mémorise `GetCursorPos` avant le glissement Bézier puis restaure la souris matérielle (`SetCursorPos`) après le clic dès que la distance dépasse `6 px` (comme `CGWarpMouseCursorPosition` sur macOS `B19`), désactivable via `NONAME_KEEP_CURSOR=1`.
  - **Tests :** `cargo fmt --all -- --check` ✅, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test --workspace` (**84/84 passés**, 6 ignorés) ✅.
- **Décisions / Changements de contrat :** Aucun fichier modifié dans `app/`, `extensions/`, `scripts/`, `protocol/` ni `macos.rs`.
- **Prochaine étape :** Merge PR #21, choix final du nom/logo avec Idrissa, passage Public et tag Release (`v0.1.0` / `v1.0.0`).

### 2026-12-25 — Drissa / Dev 2 (`main`, **B19 terminé ✅ — Run 3 100 % bouclé + `close_app` & restauration curseur**)
- **Fait :**
  - **Validation terrain macOS (5/5 OK)** : YouTube + minutage `2:30` (`browser_media`) ✅, Amazon DualSense noire + panier sans paiement ✅, Calculatrice clics réels sur boutons ✅, Microsoft Word rédaction ✅, Apple Music (*24K Magic*) & Spotify ✅.
  - **Outil natif `close_app(name)`** (`ai.rs`, `permissions.rs`, `macos_exec.rs`) : ferme proprement n'importe quelle application en 1 seule étape (~12 tokens) via `tell application "<App>" to quit` (macOS) ou `taskkill /IM` (Windows).
  - **Restauration instantanée de la souris utilisateur (`macos_cg::click_at`)** : le curseur IA virtuel glisse en courbe de Bézier sur l'overlay pendant que la vraie souris matérielle est mémorisée (`CGEventGetLocation`) puis rendue immédiatement à sa place (`CGWarpMouseCursorPosition`) après le clic natif — zéro détournement du curseur utilisateur.
  - **Clôture Run 3 (`docs/RUN3-ROADMAP.md`, `CONTEXT.md`)** : `A17→A19 ✅` (Elies) et `B17→B19 ✅` (Drissa) terminés des deux côtés.
- **Décisions / Changements de contrat :** Aucun fichier `core/` ou `protocol/` modifié.
- **Prochaine étape :** Coordonner avec Elies pour passer le dépôt en **Public** et pousser le premier tag Release (`v0.1.0` ou `v1.0.0`) générant les installateurs `.msi`/`.exe`/`.dmg`.

### 2026-12-24 — Drissa / Dev 2 (`main`, **B18 terminé ✅ + Catalogue Extensions 2 colonnes**)
- **Fait :**
  - **B18 (`.github/workflows/release.yml` + `app/src-tauri/src/macos_exec.rs`)** : le workflow release compile désormais `noname-macos-perception` via `swiftc -O` dans `app/src-tauri/resources/` pour le bundle `.dmg`, et `resolve_macos_perception_helper` résout en priorité `resource_dir()` / `Contents/Resources/` avant le chemin dev `OUT_DIR` (+ test unitaire macOS vérifiant la présence du binaire compilé).
  - **Refonte Catalogue Extensions (`app/src/main.ts`, `styles.css`, `i18n.ts`, `skills/*.md`)** : nouvel écran **Extensions** 2 colonnes (accessible dans la barre latérale ET dans *Paramètres → Extensions*) avec recherche instantanée, filtres (`Extensions`, `Compétences (.md)`, `Actives`), icônes applicatives, fiches détaillées modales, création `.md` en modale, et 4 packs communautaires ajoutés (`discord.md`, `figma.md`, `vscode.md`, `obsidian.md` en plus de `spotify.md` & `notion.md`).
- **Décisions / Changements de contrat :** Aucun changement dans `core/` ou `protocol/`.
- **Prochaine étape :** Validation terrain macOS (`B19`) puis tag Release `.msi`/`.exe`/`.dmg` + passage Public avec Elies.

### 2026-12-24 — Elies / Dev 1 (`fix/r3-windows-ocr-printwindow`, **Durcissement OCR Windows : `PrintWindow(PW_RENDERFULLCONTENT)` ✅**)
- **Fait :**
  - **Capture directe fenêtre (`core/os-adapter/Cargo.toml` + `windows.rs`)** : ajout de la feature Windows-only `Win32_Storage_Xps`, helper `is_bgra_buffer_non_blank` (évite les frames noires/aplat uniforme), et `try_print_window_bgra` (`PrintWindow(PW_RENDERFULLCONTENT)`) avec fallback automatique vers `BitBlt` écran.
  - **Preuve live Windows 11 (Discord recouvert par une autre fenêtre) :** au lieu de lire GitHub/Antigravity posé devant Discord comme avec `BitBlt`, `Windows.Media.Ocr` lit désormais **le vrai contenu de `'@MEE6 - Discord'`** (**22 nœuds en `127,13 ms`**, 0 écriture disque, 0 image envoyée au LLM).
  - **Tests :** `cargo fmt --all -- --check` ✅, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test --workspace` (**83/83 passés** : `43` mcp-server, `36` os-adapter + 6 ignorés, `4` protocol) ✅.
- **Décisions / Changements de contrat :** Aucun changement dans `app/`, `extensions/`, `scripts/`, `protocol/` ni `macos.rs`.
- **Prochaine étape :** Merge PR #20, puis attente des updates Extensions d'Idrissa (`B18`/`B19`) pour la Release V1.

### 2026-12-24 — Elies / Dev 1 (`feat/r3-a19-windows-e2e`, **A19 terminée ✅ — Validation E2E Windows 11 complète, File A Run 3 100 % terminée !**)
- **Fait :**
  - **Suite E2E live Windows 11 (`core/os-adapter/src/windows.rs`, test ignoré `live_windows_e2e_run3_scenarios`)** :
    1. **Calculatrice Windows (`100 + 100 = 200`) ✅** : attente UWP `ApplicationFrameWindow` jusqu'à `≥ 10` nœuds interactifs, 9 clics Bézier explicites (`Effacer`, `1`, `0`, `0`, `+`, `1`, `0`, `0`, `Est égal à`) en **`2,20 s`** → **`L’affichage est 200`**.
    2. **Discord / Electron OCR local (`A17`) ✅** : fenêtre `'Amis - Discord'` → `snapshot=75 nœuds (97,15 ms)`, **`OCR direct=33 nœuds (82,61 ms)`** (< `350 ms`, 0 écriture disque, 0 image LLM, tous les centres dans les bounds). *(Note : fenêtre couverte par Antigravity pendant le test.)*
    3. **Clic droit + Bézier (`A18`) ✅** : clic droit Bézier en **`159,88 ms`** + lecture de la fenêtre active (`72 nœuds`) + `Escape` et restauration curseur.
    4. **App desktop + `scripts/dev.ps1` + extension `browser-bridge` ✅** : `app/src-tauri` `cargo test` (**9/9 passés**), frontend `tsc && vite build` (**220 ms**, 3 bundles `main` / `hud` / `overlay`), lancement via `powershell -ExecutionPolicy Bypass -File .\scripts\dev.ps1` (ExecutionPolicy bloque `npm.ps1` sinon), ports **`127.0.0.1:47890` (IPC Desktop) = OK** et **`127.0.0.1:47891` (Browser Bridge) = OK**, fenêtre active **`"NoNameProject — Bureau IA"`**, `--doctor --json` **`4/4 ok` (`healthy: true`)**.
  - **Binaire release (`target/release/noname-mcp-server.exe`)** : **`936 448` octets (`0,89 Mo`)** avec `A17` + `A18` inclus (objectif `< 5 Mo` ✅).
  - **Tests & lint :** `cargo fmt --all -- --check` ✅, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test --workspace` (**82/82 passés**, 6 ignorés) ✅.
- **Décisions / Changements de contrat :** Aucun fichier modifié dans `app/`, `extensions/`, `scripts/`, `protocol/` ni `macos.rs`.
- **Prochaine étape :** Merge PR A19 → **File A Run 3 bouclée (`A17 → A19 ✅`)** ! Prêt à coordonner **B18 / B19** avec Drissa puis le tag Release (`v0.1.0` / `v1.0.0`).

### 2026-12-24 — Elies / Dev 1 (`feat/r3-a18-windows-context-glide`, **A18 terminée ✅ — Glissement Bézier & Menus contextuels clic droit Windows**)
- **Fait :**
  - **Glissement souris fluide (`core/os-adapter/src/windows.rs`)** : trajectoire en arc de Bézier quadratique + ease-in-out cubique (`10..=18` étapes, `8 ms`/étape, arrivée exacte sur la cible) avant chaque `click_point`, désactivable via `NONAME_INSTANT_MOUSE=1` pour les benchmarks ; attente `60 ms` après clic droit pour laisser le popup s'ouvrir.
  - **Détection prioritaire des menus contextuels clic droit (`windows.rs`)** : `find_visible_context_menu_hwnd()` scanne les popups visibles (`#32768`, `Xaml_WindowedPopupClass`, `PopupHost`, `Chrome_WidgetWin_2`, `MozillaDropShadowWindowClass`, `MenuSite`) avant de retomber sur `GetForegroundWindow()` ; profondeur min `12`, titre par défaut `"Menu contextuel"`, et `clean_context_menu_nodes` (supprime ponctuation seule et doublons `Text`, renumérote `1..=N`).
  - **Validation live Windows 11 :** `live_windows_glide_and_context_menu` OK — glissement + clic droit en **`173,85 ms`**, menu contextuel lu en **4 nœuds `Menu` exacts** (`Back`, `Forward`, `Reload`, `Open in External Browser`).
  - **Tests :** `cargo fmt --all -- --check` ✅, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test --workspace` (**82/82 passés** : `43` mcp-server, `35` os-adapter + 5 ignorés, `4` protocol) ✅.
- **Décisions / Changements de contrat :** Aucun changement dans `app/`, `extensions/`, `scripts/`, `protocol/` ni `macos.rs`.
- **Prochaine étape :** Merge PR A18, puis **A19** (`feat/r3-a19-windows-e2e` : validation E2E Windows 11 complète via `.\scripts\dev.ps1`).

### 2026-12-24 — Elies / Dev 1 (`feat/r3-a17-windows-local-ocr`, **A17 terminée ✅ — Étage 3 OCR Local Windows**)
- **Fait :**
  - **Features WinRT (`core/os-adapter/Cargo.toml`)** : `Foundation`, `Foundation_Collections`, `Graphics_Imaging`, `Media_Ocr`, `Security_Cryptography`, `Storage_Streams` (Windows-only, 0 dépendance externe lourde, 0 impact macOS).
  - **OCR Local en mémoire (`core/os-adapter/src/windows.rs`)** : déclenchement auto dans `snapshot_hwnd` (couvre `snapshot_active_window` et `snapshot_window`) si UIA renvoie `< 3` nœuds interactifs. Capture GDI BGRA8 strictement bornée à la fenêtre (0 écriture disque), exécution `OcrEngine::TryCreateFromUserProfileLanguages()` + `RecognizeAsync`, regroupement des mots en colonnes cliquables distinctes décalées en coordonnées écran physiques `(wx + rx, wy + ry, rw, rh)` (max 55 nœuds, 0 token image), et dégradation silencieuse si aucun pack de langue OCR Windows.
  - **Validation live Discord Windows 11 :** **`43 nœuds` reconnus en `160 ms`** (objectif `< 350 ms` ✅, ex. `"Recherche ou lance une conversation"`, `"Amis"`, `"Nitro"`, `"Boutique"`, `"Quêtes"`, `"Messages privés"` avec rectangles exacts).
  - **Tests :** `cargo fmt --all -- --check` ✅, `cargo clippy --workspace --all-targets -- -D warnings` (**0 warning**) ✅, `cargo test --workspace` (**79/79 passés**, 4 ignorés) ✅.
- **Décisions / Changements de contrat :** Aucun changement dans `app/`, `extensions/`, `scripts/`, `protocol/` ni `macos.rs`.
- **Prochaine étape :** Merge PR A17, puis **A18** (`feat/r3-a18-windows-context-glide` : glissement souris fluide Bézier + menus contextuels clic droit Windows).

### 2026-12-23 — Drissa / Dev 2 (`main`, **Lancement Run 3 + B17 macOS Natif `AXUIElement` 50 ms & OCR Local Apple Vision ✅**)
- **Fait :**
  - **Moteur natif macOS compilé (`app/src-tauri/native/macos_perception.swift` + `build.rs`)** :
    - Remplace `osascript` (4 768 ms / 1 nœud sur Calculator) par la vraie API C Apple **`AXUIElement`** : **24/24 boutons exacts + `AXValue` en ~50 ms (95× plus rapide)** + lecture prioritaire des menus contextuels `AXMenu` après clic droit + masquage auto des champs mot de passe (`AXSecureTextField`).
    - **Étage 3 — OCR Local Apple Vision (`VNRecognizeTextRequest`)** déclenché automatiquement quand une app Electron/Canvas (ex. Discord, Spotify) renvoie `< 3` nœuds AX : lit la fenêtre localement sur Apple Silicon (~300 ms, **0 token d'image envoyé au LLM**) et renvoie des coordonnées écran exactes `(x, y, w, h)` cliquables (`[id] ocr "LA Kunz"`).
  - **Fiabilité terrain (`macos_exec.rs`, `skills.rs`, `ai.rs`, `main.ts`)** : alias FR complets (`calculatrice`, `réglages`, `fichiers`…), activation focus `activate` explicite dans `launch_app`, skills Calculator (clics explicites sur boutons) & Discord (OCR local + `Cmd+K`), timeout HTTP ramené à 50 s, et `Gemini 3.5 Flash-Lite` par défaut.
  - **Création du Run 3 (`docs/RUN3-ROADMAP.md`)** lié dans `AGENTS.md`, `CLAUDE.md` et `CONTEXT.md` avec le ticket **A17→A19** prêt pour Elies (OCR local Windows `Windows.Media.Ocr` + glissement fluide & menus clic droit).
- **Décisions / Changements de contrat :** Aucun fichier `core/` ou `protocol/` modifié (`build.rs` compile `swiftc` uniquement sous `#[cfg(target_os = "macos")]`, 0 impact Windows).
- **Prochaine étape :** Test live macOS (Calculator 100+100 + Discord OCR + Clic droit), puis **A17→A19** côté Elies (Windows) et **B18** (bundling helper macOS dans `.dmg`).

### 2026-12-23 — Drissa / Dev 2 (`main`, **Onboarding Open Source, Scripts 1-Commande & Bouton Extension 1-Clic ✅**)
- **Fait :**
  - **Installation extension facilitée dans `Bureau IA`** (`app/src-tauri/src/lib.rs`, `app/src/main.ts`, `.github/workflows/release.yml`) : commandes `locate_extension_dir` + `open_extension_folder` (ouvre Finder / Explorateur Windows directement sur `browser-bridge` + copie chemin 1-clic pour glisser-déposer dans `chrome://extensions`, y compris depuis les installateurs Release qui embarquent désormais `resources/browser-bridge/`).
  - **Scripts contributeurs 1-commande** : `scripts/dev.sh` (macOS) et `scripts/dev.ps1` (Windows) vérifient Rust/Node, compilent `noname-mcp-server`, lancent `--doctor`, installent `app/node_modules` et démarrent `npm run tauri dev`.
  - **Documentation vitrine Open Source** : refonte complète de `README.md` (benchmarks réels `-97,5 %` tokens / `0,84 Mo` / `17,1 Mo` RAM, 3 parcours d'installation utilisateur / extension / dev + Ollama local), `CONTRIBUTING.md` (prérequis Win/Mac, commandes tests & PR) et `extensions/browser-bridge/README.md`.
- **Décisions / Changements de contrat :** Décision prise de conserver le nom **`NoNameProject`** pour la V1.0 (pas de rebranding bloquant avant publication).
- **Prochaine étape :** Tester le tag Release (`v0.2.0-rc1` ou `v1.0.0`) pour générer les installateurs `.msi`/`.exe`/`.dmg`, puis passer le dépôt en **Public** !

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a15-oss-core-docs`, **A15 terminée ✅ — toutes les tâches autonomes File A bouclées !**)
- **Fait :**
  - **`SECURITY.md`** (racine) : modèle de menace complet, politique **fail-closed**, redaction native des mots de passe, confirmations critiques hors cache *session*, arrêt d'urgence `Ctrl+Alt+Esc` avec retour bureau auto, stockage local des clés, ports `127.0.0.1` (`47890` / `47891`) et procédure **GitHub Private Security Advisories**.
  - **`docs/ADAPTER-GUIDE.md`** : architecture exacte de `core/`, contrat complet du trait `OsAdapter` (6 obligatoires + 7 optionnelles), invariants de sécurité/latence/DPI, et guide pas-à-pas pour contribuer un adaptateur **Linux AT-SPI2** (`core/os-adapter/src/linux.rs` + table AT-SPI2 → `UiRole`).
  - **Audit qualité strict :** `cargo fmt --all -- --check` ✅, **`cargo clippy --workspace --all-targets -- -D warnings` (0 warning)** ✅, `cargo test --workspace` (**76/76 passés**, 3 ignorés) ✅.
- **Décisions / Changements de contrat :** Aucun changement dans `core/` (code déjà propre), `app/`, `extensions/` ni `protocol/`.
- **Prochaine étape :** Merge PR A15, puis choix du **nom officiel** avec Drissa pour lancer **A16** (`feat/r2-a16-rebrand-core`) + **B15 / B16** et **SYNC R2-4** (`v1.0.0` Public).

### 2026-12-23 — Drissa / Dev 2 (`main`, **B11 + B12 + B13 + B14 terminées ✅ — Cycles 1→4 File B complets !**)
- **Fait :**
  - **B11 — Panneau Bureau IA Live & Mini-Barre Flottante (`hud`)** :
    - Nouvelle fenêtre Tauri `hud` (`app/hud.html`, `src/hud.ts`, `src/hud.css`) toujours au premier plan en haut de l'écran avec statut temps réel + boutons cliquables **Pause/Reprendre** et **Stop**, affichée automatiquement pendant l'exécution d'un prompt.
    - Commandes Rust `desktop_manage` et `list_open_windows` branchées sur `noname-os-adapter` (Windows + macOS A11 d'Elies !) → boutons **Créer / Basculer / Lister / Fermer** et liste des fenêtres détectées en live dans **Bureau IA**.
  - **B12 — Templates 1-Clic, Recherche Historique & Export Réglages** (`app/src/main.ts`, `styles.css`) :
    - Modèles de prompts 1-clic (`noname_templates_v1`) avec bouton **`+ Modèle`** sur les messages + suppression individuelle.
    - Barre de recherche temps réel dans l'historique des conversations + **Export / Import JSON** des réglages (thème, permissions, templates — **clés API jamais exportées**).
  - **B13 — Sidecar MCP Automatique & Diagnostic `--doctor`** (`app/src-tauri/src/lib.rs`, `tauri.conf.json`, `main.ts`) :
    - Détection automatique du binaire `noname-mcp-server(.exe)` (ressources du bundle, sidecar, `target/release`, `target/debug`), injection dynamique du vrai chemin dans les configs **Gemini CLI / Claude Code / Codex CLI / MCP JSON**, et bouton 1-clic **`Diagnostic --doctor`** dans *Paramètres → CLI*.
  - **B14 — Pipeline GitHub Releases (`.github/workflows/release.yml`)** :
    - Sur tag `v*.*.*` (ou `workflow_dispatch`), compile `noname-mcp-server --release`, l'embarque dans `app/src-tauri/resources/`, génère les installateurs **Windows (`.msi`/`.exe`)** et **macOS (`.dmg`)** + **`noname-browser-bridge.zip`** et crée une **Draft GitHub Release**.
  - **Tests & Vérifications :** `64/64` tests Rust verts (`8` app + `43` mcp-server + `9` os-adapter + `4` protocol), `tsc && vite build` en 84 ms (3 bundles `main` / `overlay` / `hud`), `noname-mcp-server --doctor` validé en réel sur macOS (`Statut global : PRÊT`), 0 warning.
- **Décisions / Changements de contrat :** Aucun fichier `core/` ou `protocol/` modifié (zéro conflit avec Elies).
- **Prochaine étape :** **SYNC R2-4 (Test Release Candidate)** puis **Cycle 5 final** (**A15→A16** + **B15→B16**) : choisir le **nom officiel**, finaliser `SECURITY.md` / `README.md` / GIF démo et publier **`v1.0.0` Public** !

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a14-release-binary`, **A14 terminée ✅ — Cycles 1→4 File A complets !**)
- **Fait :**
  - **Profil release optimisé (`Cargo.toml`)** : `lto = true`, `codegen-units = 1`, `strip = true` → **`noname-mcp-server.exe` passe à `0,84 Mo` (`884 224` octets)** (contre `0,93 Mo` avant LTO/strip, objectif `< 5 Mo` largement dépassé ✅).
  - **Diagnostic autonome (`core/mcp-server/src/doctor.rs` + `main.rs`)** : ajout de **`--version` / `-V`**, **`--help` / `-h`** et **`--doctor [--json]`** (vérifie contrat MCP 9 outils, UIA/Accessibilité, port IPC `47890` et garde-fous de sécurité + `/usr/bin/osascript` sur macOS).
  - **Tests :** **76/76 passés** (`43/43` `noname-mcp-server`, `29/29` `noname-os-adapter`, `4/4` `noname-protocol`, 3 ignorés), **0 warning `clippy`**.
  - **Test réel Windows 11 :** `--version`, `--help`, `--doctor` et `--doctor --json` validés (`exit=0`, `8 fenêtre(s) visible(s)`).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/`, `app/`, `extensions/` ni `macos.rs`.
- **Prochaine étape :** Merge PR A14 (**Cycles 1→4 File A bouclés : A7→A14 ✅**), puis **Cycle 5** : **A15** (`feat/r2-a15-oss-core-docs` : audit `clippy -D warnings`, `SECURITY.md`, `docs/ADAPTER-GUIDE.md`) et **A16** (rebranding final une fois le nom officiel choisi avec Drissa).

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a13-benchmarks`, **A13 terminée ✅**)
- **Fait :**
  - Création de la suite de benchmarks reproductibles sans dépendance externe dans `benchmarks/` (`bench.mjs`, `run.ps1`, `README.md`) + rapport auto-généré **`benchmarks/REPORT.md`** et données brutes **`benchmarks/results.json`**.
  - **Chiffres réels mesurés sur Windows 11 (binaire release `0.93 Mo`) :**
    - **5 scénarios standards :** **`593 tok`** vs `24 000 tok` screenshots (**−97,5 %**, **40,5× moins de tokens**), latence totale médiane **`12,97 ms`**.
    - **Mesures natives live (sans `--mock`) :** `list_windows` **`0,68 ms`** (`91 tok`), `get_ui_tree` cold **`98,98 ms`** / warm **`59,47 ms`** / delta **`56,14 ms`** (`14 tok`), `get_region_screenshot` 64×64 **`7,75 ms`** (`16,1 Ko`).
    - **Empreinte RAM :** **`7,6 Mo`** (`--mock`) · **`17,11 Mo`** (natif live, objectif `< 20 Mo` ✅).
- **Décisions / Changements de contrat :** Aucun changement dans `core/`, `app/`, `extensions/` ni `protocol/`.
- **Prochaine étape :** Merge PR A13, puis **A14** (`feat/r2-a14-release-binary` : profil `[profile.release]` LTO/strip + `--version` + `--doctor` pour clôturer le **Cycle 4**).

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a12-isolated-desktop`, **A12 terminée ✅ — Cycle 3 File A complet !**)
- **Fait :**
  - **Cycle de vie de session bureau isolé (`core/os-adapter/src/lib.rs`, `mock.rs`, `windows.rs`)** : ajout de `TrackedApp`, `DesktopSessionState`, `format_desktop_session_summary`, et des 3 méthodes par défaut `desktop_session_state`, `return_to_user_desktop` et `cleanup_desktop_session` (`macos.rs` intact).
  - **Windows natif (`core/os-adapter/src/windows.rs`)** : suivi automatique des PIDs lancés par `launch_app` (avec élagage des processus terminés via `GetExitCodeProcess`), mémorisation du bureau principal de l'utilisateur et du bureau IA créé, retour au chemin le plus court, et fermeture sûre du bureau IA uniquement s'il n'a plus d'apps actives et n'est pas le bureau utilisateur.
  - **Retour automatique sur `emergency_stop` & nettoyage de session (`core/mcp-server/src/ipc.rs`, `main.rs`)** : drapeau `emergency_return_pending` déclenché sur `emergency_stop` (ramène l'utilisateur sur son bureau principal avec notification `action_log`, y compris pendant `wait_ms` et `batch_actions`) + `Drop for ServerState` appelant `cleanup_desktop_session(true)`.
  - **Tests :** **71/71 passés** (`38/38` `noname-mcp-server`, `29/29` `noname-os-adapter`, `4/4` `noname-protocol`, 3 ignorés), **0 warning `clippy`**.
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/`, `app/`, `extensions/` ni `macos.rs`.
- **Prochaine étape :** Merge PR A12 (**Cycles 1, 2 & 3 File A bouclés : A7→A12 ✅**), puis **Cycle 4** : **A13** (`feat/r2-a13-benchmarks` : suite de benchmarks dans `benchmarks/`) et **A14** (`feat/r2-a14-release-binary` : binaire Release + `--doctor`).

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a11-core-macos-adapter`, **A11 terminée ✅**)
- **Fait :**
  - Implémentation complète de `MacosAdapter` dans `core/os-adapter/src/macos.rs` (parité des 10 méthodes `OsAdapter` avec Windows, portée depuis `app/src-tauri/src/macos_exec.rs`) :
    - `snapshot_active_window`, `snapshot_window(id)` et `list_windows` via JXA / System Events Accessibility (jamais de lecture des champs `AXSecureTextField`).
    - `click_point` (Left/Right/Middle, double-clic, mouvement Bézier fluide), `type_text` Unicode (indépendant AZERTY/QWERTY) et `scroll` via `CoreGraphics` (`CGEventCreateScrollWheelEvent2` non-variadique).
    - `press_hotkey` (AppleScript `System Events`, modificateurs + F1..F12 + touches spéciales), `launch_app` (alias FR/EN, Finder, Word/TextEdit), `manage_desktop` (macOS Spaces / Mission Control), et `capture_region` (`screencapture -x -t png -R`, plafonnée à `640×640`).
  - Ajout de `serde_json.workspace = true` sous `[target.'cfg(target_os = "macos")'.dependencies]` dans `core/os-adapter/Cargo.toml`.
  - 6 tests unitaires macOS ajoutés (`map_ax_role`, `normalize_macos_app_name`, `build_applescript_hotkey`, `parse_jxa_snapshot_json`, `parse_jxa_windows_json`, `validate_capture_region`).
- **Vérifications :** `rustfmt` + `cargo test --workspace` (**65/65** sur Windows) + `cargo clippy --workspace --all-targets` (**0 warning**). Compilation & tests macOS natifs validés par `CI / Rust core (macos-latest)` sur la PR #12.
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/`, `app/` ni `extensions/`.
- **Prochaine étape :** Merge PR A11 (après CI macOS verte), puis **A12** (`feat/r2-a12-isolated-desktop` : bureau isolé & suivi des fenêtres IA pour clôturer le **Cycle 3**). Test live sans `--mock` sur Mac prévu avec Drissa au **SYNC R2-3**.

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a10-self-healing`, **A10 terminée ✅ — Cycles 1 & 2 File A complets !**)
- **Fait :**
  - Nouveau module `core/mcp-server/src/recovery.rs` : `AnchorHistory` (mémoire des derniers `(role, name, bounds)` par `id`), `reanchor_node` (ré-ancrage par `(même rôle, même nom)` → `(rôle compatible Input/Edit/Btn/Link, même nom)` → proximité spatiale en préférant `enabled == true`), et `format_recovery_error` (`RECOVERY_FAILED` structuré + mini-delta plafonné à 25 lignes sans fuite de texte saisi).
  - Branchement dans `core/mcp-server/src/main.rs` : résolution `resolve_node_with_healing` avant permissions/sécurité, 1 retry automatique sur `click_point` en erreur (y compris sur `type_text(id=...)` et `scroll_element(id=...)`), préservation des garde-fous **A7** (refus si la nouvelle cible ré-ancrée devient critique ou est un champ mot de passe).
  - Tests : **65/65 passés** (`36/36` `noname-mcp-server`, `25/25` `noname-os-adapter`, `4/4` `noname-protocol`, 3 ignorés), **0 warning `clippy`**.
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/`, `app/`, `extensions/` ni `macos.rs`.
- **Prochaine étape :** Merge PR A10 (**Cycle 2 complet : A9 + A10 + B9 + B10 ✅**), puis **SYNC R2-2** ou **A11** (`feat/r2-a11-core-macos-adapter` : parité macOS dans `core/os-adapter/src/macos.rs`).

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a9-adaptive-drivers`, **A9 terminée ✅**)
- **Fait :**
  - **Détection native de profil (`core/os-adapter/Cargo.toml` + `windows.rs`)** : ajout de `Win32_System_Threading` (`OpenProcess` + `QueryFullProcessImageNameW` + `GetClassNameW` + titre) pour classer chaque fenêtre en **`Browser`**, **`Explorer`**, **`ElectronIde`**, **`Terminal`**, **`EditorOffice`** ou **`Generic`**.
  - **Filtrage adaptatif par priorité (`apply_app_profile`)** : suppression des textes bruités (ponctuation, doublons de contrôles interactifs, numéros de ligne IDE), budgets adaptés par app et sélection par paliers préservant l'ordre visuel (`focused`, `Input`, `Edit`, `Tab`, `Dialog` toujours conservés).
  - **Réduction mesurée des tokens :** Explorateur Windows `1479 → 686 tok` (**-53,6 %**), Google Chrome `830 → 423 tok` (**-49,0 %**), VS Code `1103 → 553 tok` (**-49,9 %**).
  - **Tests :** **56/56 passés** (`27/27` `noname-mcp-server`, `25/25` `noname-os-adapter`, `4/4` `noname-protocol`, 3 ignorés), **0 warning `clippy`**, et détection live validée sur Windows 11 (`antigravity.exe` + `discord.exe` → `ElectronIde`, `Program Manager` → `Generic`).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/`, `app/`, `extensions/` ni `macos.rs`.
- **Prochaine étape :** Merge PR A9, puis **A10** (`feat/r2-a10-self-healing` : reprise auto & ré-ancrage par `(role, name)` pour clôturer le **Cycle 2**).

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a8-multi-window-monitor`, **A8 terminée ✅**)
- **Fait :**
  - **Multi-fenêtres sur `OsAdapter` (`core/os-adapter/src/lib.rs`, `mock.rs`, `windows.rs`)** : ajout de `WindowInfo`, `format_window_list`, et des méthodes par défaut `list_windows()` / `snapshot_window(window_id, max_depth)` (macOS intact).
  - **Windows natif (`core/os-adapter/src/windows.rs`)** : énumération `EnumWindows` (visibles, non réduites, avec titre + `bounds` + marqueur `is_foreground`), parsing `parse_hwnd_id` (`hwnd-<hex>` / `0x<hex>`), et ciblage `snapshot_hwnd` sans voler le focus (ID `hwnd-...` ou sous-chaîne de titre).
  - **Durcissement multi-écrans DPI hétérogènes** : fallback `SetCursorPos(x, y)` dans `move_mouse_to` si `SendInput` dérive de > 2 px entre écrans à zoom différent, et `clamp_region_to_virtual_screen` dans `capture_region` (gère les moniteurs à gauche/en haut avec coordonnées négatives).
  - **Branchement MCP (`core/mcp-server/src/main.rs`)** : `get_ui_tree(window_id)` (avec `stabilize_ids` limité au même `window_id`) + handler interne `list_windows` en lecture seule.
  - **Tests :** **53/53 passés** (`27/27` `noname-mcp-server`, `22/22` `noname-os-adapter`, `4/4` `noname-protocol`, **2 ignorés**), **0 warning `clippy`**, et validation live Windows 11 (`list_windows` : 7 fenêtres en ≈91 tok + `get_ui_tree { window_id: "hwnd-55047e" }` OK).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/mcp-tools.json`, `app/`, `extensions/` ni `macos.rs` (à décider ensemble au **SYNC R2-1** si on expose `list_windows` dans le contrat MCP).
- **Prochaine étape :** Merge PR A8 (**Cycle 1 complet : A7 + A8 + B7 + B8 ✅**), puis **SYNC R2-1** ou **A9** (`feat/r2-a9-adaptive-drivers`).

### 2026-12-23 — Elies / Dev 1 (`feat/r2-a7-security-hardening`, **A7 terminée ✅**)
- **Fait :**
  - Nouveau module défensif `core/mcp-server/src/security.rs` :
    - Refus automatique des saisies dans les champs sensibles (mot de passe, OTP/2FA, clé API, carte bancaire, CVV, IBAN, expiration — FR/EN) y compris en cible implicite `focused` et dans `batch_actions`.
    - Détection des clics critiques (paiement, commande, suppression définitive, réinitialisation, révocation — FR/EN) qui contournent toute autorisation *session* via `IpcClient::request_explicit_confirmation` (et sont bloqués en `--no-ipc` et dans `batch_actions`).
    - Coupe-circuit anti-boucle `LoopBreaker` bloquant après 3 appels identiques consécutifs (avec rédaction hashée du champ `text` : zéro secret en clair en mémoire).
  - Audit zéro fuite : vérifié par test WebSocket que le texte tapé n'apparaît jamais dans les trames IPC ni dans les réponses MCP.
  - Tests : **48/48 passés** (`26/26` `noname-mcp-server`, `18/18` `noname-os-adapter`, `4/4` `noname-protocol`), **0 warning `clippy`**.
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/`, `app/` ni `extensions/`.
- **Prochaine étape :** Merge PR A7, puis **A8** (`feat/r2-a8-multi-window-monitor` : `window_id`, `list_windows()` et multi-écrans DPI hétérogènes).

### 2026-12-23 — Drissa / Dev 2 (`main`, **B8 + B9 + B10 + `manage_desktop` macOS + Opti/Bugfix ✅**)
- **Fait :**
  - **`manage_desktop` macOS (Spaces / Mission Control)** dans `app/src-tauri/src/macos_exec.rs` : `list` (compte Spaces + apps visibles), `create` (Mission Control + bouton `+`), `switch` (`Ctrl+Left`/`Right`), `close` (retour sûr sur le Space principal).
  - **B8 — Vrai Mode Supervisé dans le Prompt intégré** (`app/src-tauri/src/permissions.rs` + `lib.rs` + `macos_exec.rs` + `app/src/main.ts`) : `PermissionGate` bloquant avec modale *Autoriser 1× / Session / Refuser*, politique `Bloquer` toujours respectée même en Autonome, déblocage immédiat (< 50 ms) et révocation session sur `Ctrl+Alt+Esc`.
  - **B9 — Browser Bridge v2 (`extensions/browser-bridge/` v0.2.0)** : extraction structurée ultra-compacte (`browser_extract`, ~80 tok pour Wikipédia/Amazon/YouTube/GitHub/Google avec IDs cliquables), gestion multi-onglets (`browser_list_tabs`, `browser_switch_tab`), historique (`browser_history`), détection bandeau cookies, priorisation `<main>` et blocage renforcé champs CB/mot de passe/paiements.
  - **B10 — Micro-recettes contextuelles (`app/src-tauri/src/skills.rs`)** : injection dynamique de 0 à 2 recettes courtes (< 55 tok) uniquement quand le prompt cible une app/site connu.
  - **Optimisations & Bugfixes** : pruning multi-tours de `browser_extract` en plus de `get_ui_tree`, plafond de sortie à 3 500 caractères anti-explosion tokens, support des réponses `content` en tableau de blocs sur OpenAI/Ollama, et **7/7 tests Rust `app/`** + **20/20 tests `core/`** verts (0 warning).
- **Décisions / Changements de contrat :** Aucun fichier `core/` ou `protocol/` modifié (zéro conflit avec File A d'Elies).
- **Prochaine étape :** Attendre **SYNC R2-1 / R2-2** avec Elies (`A7→A10`), ou enchaîner **B11** (`feat/r2-b11-live-desktop-ui` : panneau Bureau IA live + mini-barre flottante).

### 2026-12-23 — Drissa / Dev 2 (`feat/r2-b7-multi-ai-tools` → `main`, **B7 terminée ✅**)
- **Fait :**
  - Refonte de `app/src-tauri/src/ai.rs` avec un registre canonique unique des 11 outils bureau (`launch_app`, `open_search`, `open_url`, `get_ui_tree`, `scroll`, `click_element`, `type_text`, `press_hotkey`, `wait_ms`, `batch_actions`, `manage_desktop`) converti automatiquement pour chaque API.
  - Boucle d'agent multi-tours complète (exécution bureau, traces temps réel, anti-boucle, pruning des anciens `get_ui_tree`, comptage exact tokens + appels API, retry 429/503) désormais active sur **les 7 providers** : **Google Gemini**, **Anthropic Claude** (`tool_use`/`tool_result`), **OpenAI / Codex**, **DeepSeek**, **Mistral**, **OpenRouter** et **Ollama local** (avec bascule automatique en texte seul si un modèle local/OpenRouter ne supporte pas `tools`).
  - Ajout de 3 tests unitaires Rust dans `app/src-tauri/src/ai.rs` (`3/3` passés, 0 warning).
- **Décisions / Changements de contrat :** Aucun fichier `core/` ou `protocol/` touché (zéro conflit avec File A).
- **Prochaine étape :** **B8** (`feat/r2-b8-supervised-prompt` : brancher le vrai mode Supervisé + modale de consentement dans le Prompt intégré).

### 2026-12-23 — Drissa / Dev 2 (`main`, Lancement du Run 2 — `docs/RUN2-ROADMAP.md`)
- **Fait :**
  - Clôture officielle du **Run 1** (`docs/ROADMAP-V1.md` marqué terminé ✅).
  - Création du plan complet **Run 2** (`docs/RUN2-ROADMAP.md`) : **5 Cycles, 20 tâches** en 2 files parallèles sans conflits (`A7→A16` pour Elies sur `core/` + `benchmarks/`, `B7→B16` pour Drissa sur `app/` + `extensions/`) et **4 points de SYNC** jusqu'à la **Release V1.0 Open Source**.
  - Référencement automatique de `docs/RUN2-ROADMAP.md` dans `AGENTS.md`, `CLAUDE.md` et `CONTEXT.md` pour que les IA des deux devs chargent automatiquement le Run 2 dès le `git pull`.
- **Prochaine étape :** **Cycle 1 du Run 2** — Elies démarre **A7** (`feat/r2-a7-security-hardening`) et Drissa démarre **B7** (`feat/r2-b7-multi-ai-tools`).

### 2026-12-23 — Drissa / Dev 2 (`main`, SYNC Windows/macOS V1 + `icon.ico` + `mcp-tools.json` + Browser Bridge)
- **Fait :**
  - **Icône Windows** : génération de `app/src-tauri/icons/icon.ico` (multi-résolution 16→256 px depuis `icon.png`) et déclaration dans `app/src-tauri/tauri.conf.json` pour débloquer la compilation Tauri sur Windows.
  - **Contrat MCP synchronisé (`protocol/mcp-tools.json`)** : ajout officiel du paramètre `filter` dans `get_ui_tree` et de l'outil borné `get_region_screenshot` (max `640×640`, aligné avec `core/mcp-server/src/main.rs`).
  - **Branchement natif Windows dans `app/`** : `app/src-tauri/Cargo.toml` et `app/src-tauri/src/macos_exec.rs` branchent directement `noname_os_adapter::windows::WindowsAdapter` (A1→A6 : UIA + `filter` + `stabilize_ids`, `SendInput` DPI-aware avec conversion physique→logique pour l'overlay curseur, `launch_app`, `scroll`, `press_hotkey`, `manage_desktop`) sous `#[cfg(target_os = "windows")]`.
  - **Browser Bridge cross-platform** (`extensions/browser-bridge/`, `ws://127.0.0.1:47891`) : extension Manifest V3 (Chrome/Edge/Comet) activée en priorité sur macOS **et** Windows pour lire le DOM en ~5 ms + outil `open_search` + garde-fous anti-achat/paiement/suppression.
  - **CI étendue** (`.github/workflows/ci.yml`) : ajout du job `app-tauri` sur `windows-latest` et `macos-latest` (`npm ci && npm run build && cargo check`).
- **Décisions / Changements de contrat :** `protocol/mcp-tools.json` passe à 9 outils (`get_region_screenshot` ajouté, `filter` ajouté à `get_ui_tree`). Port `47890` = IPC `core/mcp-server`, port `47891` = extension `browser-bridge`.
- **Prochaine étape :** `git pull` chez Elies, test réel de l'app desktop complète sur Windows (`npm run tauri dev` + `core/mcp-server`), puis packaging Release V1.

### 2026-12-22 — Elies / Dev 1 (`feat/a6-browser-and-fallback`)
- **Fait — 🎉 File A (`A1 → A6`) 100 % terminée :**
  - **Opti Navigateur Web** (`core/os-adapter/src/windows.rs`) : détection des navigateurs majeurs (Chrome/Edge/Firefox/Brave/Opera/Vivaldi/Arc), profondeur UIA relevée (`max(16)`) pour atteindre les contrôles DOM et plafonnement des textes décoratifs (`30`) afin que les boutons/liens/champs ne soient plus noyés (aligné avec le retour YouTube de Drissa).
  - **`get_ui_tree(filter)`** (`core/mcp-server/src/main.rs`) : filtrage insensible à la casse par nom/valeur/rôle (en gardant le snapshot complet en cache pour que `click_element(id)` reste valide), aligné avec la convention macOS `afb3ce1` de Drissa.
  - **Fallback vision ciblé (`get_region_screenshot`)** : capture Win32 GDI 24-bit BMP + encodeur Base64 RFC 4648 sans dépendance externe (`core/os-adapter/src/lib.rs`, `windows.rs`, `mock.rs`), **plafonnée à `640×640` px** pour interdire toute capture plein écran en boucle.
  - Tests : **37/37 passés** (`15/15` `noname-mcp-server`, `18/18` `noname-os-adapter`, `4/4` `noname-protocol`), **0 warning `clippy`** sur tout le workspace + capture GDI `32×32` validée en réel sur Windows 11 (`1920×1080` bien bloqué).
- **Décisions / Changements de contrat :** Aucun changement unilatéral dans `protocol/` ni `app/` (à valider à deux avec Drissa pour déclarer formellement `filter` et `get_region_screenshot` dans `protocol/mcp-tools.json`).
- **Prochaine étape :** Merge PR A6, puis **SYNC 3** (test bout-en-bout sur PC Windows propre + packaging sidecar `app/` + Release V1).

### 2026-12-22 — Elies / Dev 1 (`feat/a5-windows-desktop`)
- **Fait :**
  - Ajout de `DesktopAction`, `DesktopInfo`, `format_desktop_list` et méthode par défaut `manage_desktop` sur `OsAdapter` (`core/os-adapter/src/lib.rs`, macOS intact).
  - Implémentation complète des bureaux virtuels Windows (`create`, `list`, `switch`, `close` avec protection contre la fermeture du dernier bureau et lecture du registre Explorer `VirtualDesktopIDs` / `CurrentVirtualDesktop`) dans `core/os-adapter/src/windows.rs`, plus point d'extension documenté pour l'écran virtuel IDD (V1.1/V2).
  - Implémentation `manage_desktop` dans `MockAdapter` (`core/os-adapter/src/mock.rs`) et branchement dans `core/mcp-server/src/main.rs` (**les 8 outils MCP du contrat sont désormais branchés !**) avec permission `manage_desktop` exigée pour `create`/`switch`/`close` (`list` en lecture seule).
  - Tests : **30/30 passés** (`13/13` `noname-mcp-server`, `13/13` `noname-os-adapter`, `4/4` `noname-protocol`), **0 warning `clippy`** sur tout le workspace + `manage_desktop(list)` vérifié en réel sur Windows 11 (`10 tokens`).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/` ni `app/` (compilation macOS préservée).
- **Prochaine étape :** Merge PR A5, puis **A6** (`feat/a6-browser-and-fallback` : opti navigateur Web + fallback capture de zone ciblée).

### 2026-12-22 — Elies / Dev 1 (`feat/a4-batch-and-delta`)
- **Fait :**
  - Stabilisation des IDs inter-snapshots (`stabilize_ids`) + `SCREENSHOT_BASELINE_TOKENS` / `estimate_tokens_saved` dans `core/protocol/src/lib.rs` (un élément supprimé ne décale plus tous les IDs du delta ; warning `clippy::manual_div_ceil` corrigé).
  - Déduplication `(role, name, bounds)` et filtrage des listes vides sans nom dans `core/os-adapter/src/windows.rs`, plus implémentation native de **`launch_app`** sans shell (`Command::new` avec alias Windows).
  - Implémentation de **`batch_actions`** (1 à 10 actions en 1 seul appel LLM, 1 seule popup de permission, `wait_ms` interruptible par `emergency_stop`, delta final unique + métriques `tokens≈` / `saved≈`) dans `core/mcp-server/src/main.rs`.
  - Validé : scénario de **5 actions = 92 tokens au total** (23 + 69, ≈7 431 économisés vs ~7 500 en screenshots) et `launch_app("notepad")` testé en réel sur Windows 11.
  - Tests : **25/25 passés** (`11/11` `noname-mcp-server`, `10/10` `noname-os-adapter`, `4/4` `noname-protocol`), 0 warning `clippy` sur les fichiers modifiés.
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/` ni `app/` (compilation macOS préservée).
- **Prochaine étape :** Merge PR A4 (**Cycle 2 terminé**), puis **A5** (bureau dédié Windows `manage_desktop`) ou **SYNC 2** (validation Alpha sécurisée bout-en-bout).

### 2026-12-22 — Elies / Dev 1 (`feat/a3-permission-gate`)
- **Fait :**
  - Gardien de permissions bloquant dans `core/mcp-server/src/ipc.rs` : `permission_request` envoyé avant chaque action sensible (`mouse_keyboard`, `launch_app`), attente bloquante de `permission_response`, cache des autorisations *session*, timeout de sécurité (`60 s`) et comportement **fail-closed** si l'app desktop n'est pas connectée (sauf `--no-ipc`).
  - Arrêt d'urgence et pause effectifs (`emergency_stop` / `set_paused`) dans `core/mcp-server/src/main.rs` : blocage immédiat de tous les outils, révocation des autorisations de session sur `emergency_stop` et déblocage en **< 50 ms** des demandes en attente (plus déconnexion propre qui refuse tout waiter).
  - Factorisation de `execute_click` pour éviter une double popup sur `type_text(id=...)` et re-vérification `check_execution_allowed()` après le délai de glissement curseur.
  - 5 nouveaux tests ajoutés (`8/8` `noname-mcp-server`, `9/9` `noname-os-adapter`, `2/2` `noname-protocol`, 0 warning `clippy` sur `noname-mcp-server`).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/` ni `app/` (conforme à `protocol/ipc-events.ts` et `app/src-tauri/src/lib.rs`).
- **Prochaine étape :** Merge PR A3, puis démarrage de **A4** (`feat/a4-batch-and-delta` : `batch_actions`, `launch_app` Windows et opti tokens/delta).

### 2026-12-22 — Elies / Dev 1 (`feat/sync1-ipc-bridge`)
- **Fait :**
  - Ajout du client WebSocket IPC local dans `core/mcp-server/src/ipc.rs` (`tungstenite = "0.24"`, même version que `app/src-tauri`, URL par défaut `ws://127.0.0.1:47890`) avec reconnexion automatique et dégradation gracieuse si `app/` n'est pas lancée.
  - Branchement dans `core/mcp-server/src/main.rs` : émission en direct de `cursor_move`, `cursor_click`, `keyboard_activity` (sans jamais logger le texte saisi) et `action_log` (avec `estimated_tokens` / `estimated_tokens_saved`), plus flags CLI `--ipc <url>` / `--no-ipc` et env `NONAME_IPC_URL`.
  - Réception et stockage en arrière-plan des commandes `set_paused` et `emergency_stop` (prêts à être appliqués dans **A3**).
  - Tests WebSocket locaux ajoutés (`3/3` `noname-mcp-server`, `9/9` `noname-os-adapter`, `2/2` `noname-protocol`, 0 warning `clippy` sur `noname-mcp-server`).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/` ni `app/` (conforme à `protocol/ipc-events.ts` et `app/src-tauri/src/ipc.rs`).
- **Prochaine étape :** Merge PR SYNC 1, puis démarrage de **A3** (`feat/a3-permission-gate` : modale de permissions bloquante + arrêt d'urgence `Ctrl+Alt+Esc` effectif côté `core/`).

### 2026-12-22 — Elies / Dev 1 (`feat/a2-windows-input`)
- **Fait :**
  - Implémentation de `click_point`, `type_text`, `press_hotkey` et `scroll` dans `core/os-adapter/src/windows.rs` via `SendInput`, avec prise en compte DPI Per-Monitor v2 (`Win32_UI_HiDpi`) et normalisation multi-écrans.
  - Saisie clavier hybride : ASCII cadencé (`5 ms`) via `SendInput` et texte non-ASCII via presse-papiers `CF_UNICODETEXT` + `Ctrl+V` (sauvegarde/restauration automatique) pour contourner la corruption `VK_PACKET` de WinUI 3 (Bloc-notes Win11).
  - Branchement de `scroll_element` et `clear_first` (avec temporisation focus `30 ms` après clic) dans `core/mcp-server/src/main.rs`.
  - Tests unitaires ajoutés (9/9 `noname-os-adapter` + 2/2 `noname-protocol`) et test E2E réel **sans `--mock`** validé sur Windows 11 Bloc-notes : lecture, clic, saisie `"Salut NoNameProject éà!"` relue en delta, effacement `Ctrl+A` + `Backspace` vérifié `val=""`, clic menu `"Affichage"` et `Esc` (zéro screenshot).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/` ni `app/` (compilation macOS préservée).
- **Prochaine étape :** Merge PR A2 (fin du Cycle 1 File A), puis **SYNC 1** (brancher `core/mcp-server` sur le serveur WebSocket IPC `ws://127.0.0.1:47890` de `app/`).

### 2026-12-22 — Drissa (`main`, Exécution réelle macOS + Gemini Function Calling)
- **Fait :**
  - Ajout de `app/src-tauri/src/macos_exec.rs` : exécuteur natif macOS (`launch_app`, `get_ui_tree` via System Events/AX sans screenshot, `click_element` via CoreGraphics `CGEvent` + curseur overlay visible, `type_text` Unicode indépendant AZERTY/QWERTY, `press_hotkey`, `wait_ms`).
  - Boucle d'agent **Gemini Function Calling** multi-tours dans `app/src-tauri/src/ai.rs` (préservation automatique des `thoughtSignature` Gemini 3.x, respect de `max_actions` et arrêt d'urgence `Ctrl+Alt+Esc`).
  - Merge propre de PR #1 d'Elies (`feat/a1-windows-uia`) dans `main` (`dc42434`).
- **Prochaine étape :** Validation live sur macOS (Test 2 : *« ouvre Finder et tape hello world »*) + attente **A2** d'Elies sur Windows (`SendInput`) pour **SYNC 1**.

### 2026-12-22 — Elies / Dev 1 (`feat/a1-windows-uia`)
- **Fait :**
  - Ajout de la crate `windows` (`0.101`, ciblée `cfg(windows)`) dans `core/os-adapter/Cargo.toml`.
  - Implémentation de `snapshot_active_window` dans `core/os-adapter/src/windows.rs` (`GetForegroundWindow` + `IUIAutomation` avec `IUIAutomationCacheRequest` en mode `TreeScope_Subtree` + `AutomationElementMode_None`, filtrage offscreen/conteneurs, masquage des champs mots de passe, troncature/normalisation mono-ligne).
  - Ajout des tests unitaires et du test d'intégration Windows (`snapshot_foreground_window`) validé sur Windows 11 Bloc-notes (27 nœuds, ≈184 tokens — `debug`: cold 101 ms / warm 30,7 ms ; `release`: cold 96,7 ms / warm 51,2 ms ; descendu depuis 288,7 ms sans cache de sous-arbre).
- **Décisions / Changements de contrat :** Aucun changement dans `protocol/` ni `app/` (compilation macOS préservée).
- **Prochaine étape :** Relecture et merge de la PR A1 par Drissa, puis démarrage de **A2** (`feat/a2-windows-input` : `SendInput` clics & clavier).

### 2026-12-22 — Drissa (`main`, B3 + B4 + B5 UI + B6 Onboarding + Pont WebSocket IPC)
- **Fait :**
  - **B3 (Permissions & Sécurité)** : onglet **Permissions** avec politiques par catégorie (`Demander / Session / Bloquer`), journal d'audit, modale de consentement (*Autoriser 1× / Session / Refuser*) et **raccourci global d'arrêt d'urgence `Ctrl+Alt+Esc`** (`tauri-plugin-global-shortcut`).
  - **B4 (Connecteur CLI 1-clic)** : onglet **CLI** générant les configurations MCP prêtes à copier pour **Claude Code**, **Gemini CLI**, **Codex CLI** et **JSON MCP standard**.
  - **Préparation SYNC 1 (`app/src-tauri/src/ipc.rs`)** : serveur **WebSocket IPC local sur `ws://127.0.0.1:47890`** prêt à recevoir `CoreToAppEvent` depuis `core/mcp-server` (curseur, clics, permissions, logs) et renvoyer `AppToCoreCommand` (`permission_response`, `emergency_stop`, `set_paused`).
  - **B5 (UI Session & Export)** : gestion de session Bureau IA + export JSON du journal d'actions et d'audit.
  - **B6 (Onboarding)** : guide de bienvenue en 3 étapes (langue/thème, sécurité `Ctrl+Alt+Esc`, CLI) rejouable depuis **Paramètres**.
  - **Paramètres avancés & Usage** : palette de couleurs d'accentuation (6 préréglages + color picker libre), gestion locale des clés API mainstream (**Google Gemini par défaut (`gemini-3.6-flash` / `gemini-3.5-flash-lite`)**, **Claude**, **OpenAI/Codex**, **DeepSeek**, **Mistral**, **OpenRouter**, **Ollama local**), vrai backend Rust HTTP (`app/src-tauri/src/ai.rs` via `ureq`), et nouvelle page dédiée **Usage & Limites** (suivi tokens, coût estimé vs screenshots, quota journalier, max actions/prompt et blocage auto à 100 %).
  - Traduction complète **Français / English / 中文** sur toutes les pages.
- **Décisions / Changements de contrat :** Port WebSocket IPC local fixé à **`ws://127.0.0.1:47890`** (aucun fichier `core/` Windows modifié — zéro conflit avec Elies).
- **Prochaine étape :** Attendre **A1 + A2** d'Elies sur Windows (`core/os-adapter/src/windows.rs`), puis **SYNC 1** (brancher `core/mcp-server` sur `ws://127.0.0.1:47890`).

### 2026-12-22 — Drissa (`main`, merge B2)
- **Fait :**
  - Implémentation et validation sur macOS de **B2 (`feat/b2-cursor-overlay`)** : fenêtre Tauri transparente plein écran *click-through*, curseur IA monochrome animé avec cadre cible, étiquette d'action et halo de clic (`app/overlay.html`, `app/src/overlay.ts`, `app/src-tauri/src/lib.rs`).
  - Onglet **Bureau IA** activé avec bouton **Tester le curseur**, switch Afficher/Masquer et coordonnées temps réel remontées dans **Activité**.
  - Ajout de la page **Paramètres** (`app/src/i18n.ts` + `app/src/main.ts`) avec support complet **Français / English / 中文** (changement instantané et mémorisé), thème Clair/Sombre et mode par défaut.
- **Prochaine étape :** **B3** (modale de permissions + raccourci `Ctrl+Alt+Esc`) et **SYNC 1** avec Elies dès que `A1+A2` sont prêts.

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
