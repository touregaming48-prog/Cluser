# Guide Contributeur `core/` — Ajouter un adaptateur OS (ex. Linux AT-SPI2)

Ce guide explique l'architecture exacte du cœur Rust (`core/`) et la marche à suivre pour contribuer un nouvel adaptateur OS — notamment **Linux (`AT-SPI2`)** — sans casser Windows ni macOS.

---

## 1. Architecture de `core/`

| Crate | Chemin | Rôle |
| :--- | :--- | :--- |
| `noname-protocol` | `core/protocol/` | Types partagés (`Rect`, `UiNode`, `UiRole`, `UiSnapshot`), formatage compact/delta, `stabilize_ids`, estimation tokens. |
| `noname-os-adapter` | `core/os-adapter/` | Trait unique `OsAdapter` + implémentations `mock.rs`, `windows.rs` (`IUIAutomation` + `SendInput`), `macos.rs` (AX/JXA + `CoreGraphics` + Spaces). |
| `noname-mcp-server` | `core/mcp-server/` | Serveur stdio JSON-RPC MCP, client IPC `47890` (`ipc.rs`), garde-fous (`security.rs`), ré-ancrage self-healing (`recovery.rs`), diagnostic (`doctor.rs`). |

---

## 2. Contrat exact du trait `OsAdapter`

Défini dans [`core/os-adapter/src/lib.rs`](../core/os-adapter/src/lib.rs) :

### Méthodes obligatoires (6)

| Méthode | Rôle |
| :--- | :--- |
| `snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String>` | Lit l'arbre d'accessibilité de la fenêtre active. |
| `click_point(&mut self, x: i32, y: i32, button: MouseButton, double_click: bool) -> Result<(), String>` | Déplace le pointeur et clique aux coordonnées écran physiques. |
| `type_text(&mut self, text: &str, submit: bool) -> Result<(), String>` | Saisit du texte Unicode (indépendant de la disposition clavier) + `Entrée` si `submit`. |
| `press_hotkey(&mut self, keys: &[String]) -> Result<(), String>` | Envoie un raccourci clavier (ex. `["Ctrl", "S"]`, `["Alt", "Tab"]`). |
| `scroll(&mut self, target: Option<Rect>, direction: ScrollDirection, amount: u32) -> Result<(), String>` | Défilement vertical/horizontal optionnellement centré sur `target`. |
| `launch_app(&mut self, name: &str, args: &[String]) -> Result<(), String>` | Lance une application directement (sans shell). |

### Méthodes optionnelles avec implémentation par défaut (7)

| Méthode | Comportement par défaut | Usage |
| :--- | :--- | :--- |
| `manage_desktop(&mut self, action: DesktopAction, desktop_id: Option<&str>)` | `Err("not supported")` | Bureaux virtuels (`create`/`list`/`switch`/`close`). |
| `capture_region(&mut self, region: Rect)` | `Err("not supported")` | Fallback vision ciblé borné à `MAX_REGION_CAPTURE_DIM = 640`. |
| `list_windows(&mut self)` | `Err("not supported")` | Liste les fenêtres visibles sans changer le focus. |
| `snapshot_window(&mut self, window_id: &str, max_depth: usize)` | `Err("not supported")` | Lit une fenêtre précise en arrière-plan. |
| `desktop_session_state(&self)` | `DesktopSessionState::default()` | Suivi du bureau IA, du bureau utilisateur et des PIDs lancés. |
| `return_to_user_desktop(&mut self)` | `Ok(None)` | Retour automatique sur le bureau utilisateur lors d'un `emergency_stop`. |
| `cleanup_desktop_session(&mut self, close_ai_desktop: bool)` | `Ok("Session bureau déjà propre")` | Nettoyage propre à la fermeture de la session. |

### Structures associées

- `WindowInfo { id, title, bounds: Rect, is_foreground }`
- `DesktopAction { Create, List, Switch, Close }`
- `DesktopInfo { id, index, name, is_current }`
- `TrackedApp { pid, name, desktop_id }`
- `DesktopSessionState { user_desktop_id, ai_desktop_id, tracked_apps }`
- `RegionCapture { mime_type, width, height, base64_data }`
- Constante globale : **`MAX_REGION_CAPTURE_DIM: u32 = 640`**

---

## 3. Invariants obligatoires de sécurité & performance

1. **Champs mots de passe :** toujours retourner `value: None` (ne jamais lire un champ `PasswordText` / `AXSecureTextField` / `CachedIsPassword`).
2. **Zéro shell :** `launch_app` doit utiliser `std::process::Command::new(bin).args(args)` (jamais `sh -c` ni `cmd /C`).
3. **Anti-screenshot plein écran :** `capture_region` doit rejeter toute dimension `== 0` ou `> MAX_REGION_CAPTURE_DIM` (`640`).
4. **Budget tokens :** plafonner à ~`300` nœuds (`MAX_NODES`), `80` caractères pour `name`, `200` pour `value`, filtrer les éléments hors écran / taille nulle / doublons.
5. **Latence :** viser **`< 50 ms`** en warm snapshot.
6. **Multi-écrans & DPI :** utiliser des coordonnées physiques cohérentes entre l'arbre UI et l'injection souris (support des coordonnées négatives).
7. **Isolation Cargo :** déclarer les dépendances spécifiques OS uniquement sous `[target.'cfg(target_os = "linux")'.dependencies]` dans `core/os-adapter/Cargo.toml`.

---

## 4. Pas-à-pas : Contribuer un adaptateur Linux (`AT-SPI2`)

### Étape 1 — Dépendances ciblées Linux

Dans `core/os-adapter/Cargo.toml` :

```toml
[target.'cfg(target_os = "linux")'.dependencies]
# Arbre d'accessibilité D-Bus AT-SPI2 (choisir selon le besoin async/sync)
# atspi = "..."
# zbus = "..."
```

Pour l'injection d'entrée et la capture bornée :
- **X11 :** `XTest` / `x11rb` (très fiable pour clics, clavier, scroll et capture de zone).
- **Wayland :** `uinput` / `ydotool` / portails XDG (`org.freedesktop.portal.RemoteDesktop`, `Screenshot`) selon l'environnement (GNOME/KDE/Sway).

### Étape 2 — Déclaration & branchement

1. Créer `core/os-adapter/src/linux.rs` exposant `#[derive(Default)] pub struct LinuxAdapter;`.
2. Ajouter dans `core/os-adapter/src/lib.rs` :
   ```rust
   #[cfg(target_os = "linux")]
   pub mod linux;
   ```
3. Brancher `LinuxAdapter` dans `core/mcp-server/src/main.rs` (`create_adapter` et `ServerState::new`, sous `#[cfg(target_os = "linux")]`).

### Étape 3 — Table de correspondance AT-SPI2 → `UiRole`

| Rôle AT-SPI2 | `UiRole` | Notes |
| :--- | :--- | :--- |
| `PushButton` / `ToggleButton` | `UiRole::Btn` | Feuille |
| `Entry` / `ComboBox` | `UiRole::Input` | Lire la valeur si non sensible |
| `PasswordText` | `UiRole::Input` | **Toujours `value: None`** |
| `Text` / `DocumentFrame` / `DocumentWeb` | `UiRole::Edit` | Tronquer à 200 car. |
| `Link` | `UiRole::Link` | — |
| `MenuItem` / `CheckMenuItem` | `UiRole::Menu` | — |
| `PageTab` | `UiRole::Tab` | — |
| `CheckBox` | `UiRole::Chk` | — |
| `RadioButton` | `UiRole::Radio` | — |
| `List` / `Tree` / `Table` | `UiRole::List` | Ignorer si sans nom |
| `ListItem` / `TreeItem` / `TableCell` | `UiRole::Item` | — |
| `Dialog` / `Alert` | `UiRole::Dialog` | — |
| `Label` / `Static` | `UiRole::Text` | Ignorer si vide |

### Étape 4 — Multi-fenêtres & bureaux virtuels

- **`list_windows` / `snapshot_window` :** parcourir les applications exposées par `org.a11y.atspi.Registry` (`GetChildren` sur le nœud Desktop). Identifier chaque fenêtre de façon stable (ex. `atspi-<app>-<idx>`).
- **`manage_desktop` :** sous X11 via propriétés EWMH (`_NET_NUMBER_OF_DESKTOPS`, `_NET_CURRENT_DESKTOP`, `_NET_CLIENT_LIST`) ; sous Wayland selon l'IPC du compositeur (Sway/Hyprland/GNOME).

### Étape 5 — Tests CI & tests manuels

- **Tests unitaires purs** (mapping de rôles, validation de capture, parsing d'IDs, normalisation d'alias d'apps) exécutables en CI headless **sans serveur X11/Wayland**.
- **Tests d'intégration bureau réel** marqués `#[ignore = "nécessite une session Linux interactive"]`.
- **Diagnostic :** vérifier `cargo run -p noname-mcp-server -- --doctor`.

---

## 5. Checklist avant d'ouvrir une PR `core/`

- [ ] `cargo fmt --all -- --check` passe sans écart.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passe avec **0 warning**.
- [ ] `cargo test --workspace` passe à 100 %.
- [ ] `cargo run -p noname-mcp-server -- --doctor --mock` retourne `exit=0`.
- [ ] Aucun fichier `windows.rs` ou `macos.rs` cassé, et `protocol/` / `app/` intacts sans validation préalable.
- [ ] Mise à jour de `CONTEXT.md` en fin de PR.
