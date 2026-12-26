# `core/` Contributor Guide — Adding an OS Adapter (e.g., Linux AT-SPI2)

This guide explains the exact architecture of the Rust core (`core/`) and how to contribute a new OS backend — especially **Linux (`AT-SPI2`)** — without breaking Windows or macOS.

---

## 1. `core/` Crate Architecture

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| `noname-protocol` | `core/protocol/` | Shared types (`Rect`, `UiNode`, `UiRole`, `UiSnapshot`), compact/delta serialization, `stabilize_ids`, token estimation. |
| `noname-os-adapter` | `core/os-adapter/` | Unified `OsAdapter` trait + implementations: `mock.rs`, `windows.rs` (`IUIAutomation` + `SendInput` + `Windows.Media.Ocr`), `macos.rs` (`AXUIElement` + `CoreGraphics` + Spaces). |
| `noname-mcp-server` | `core/mcp-server/` | Stdio JSON-RPC MCP server, local IPC client on `47890` (`ipc.rs`), security guards (`security.rs`), self-healing re-anchoring (`recovery.rs`), diagnostics (`doctor.rs`). |

---

## 2. Exact `OsAdapter` Trait Contract

Defined in [`core/os-adapter/src/lib.rs`](../core/os-adapter/src/lib.rs):

### Required Methods (6)

| Method | Responsibility |
| :--- | :--- |
| `snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String>` | Reads the accessibility tree of the foreground window. |
| `click_point(&mut self, x: i32, y: i32, button: MouseButton, double_click: bool) -> Result<(), String>` | Moves the pointer and clicks at physical screen coordinates. |
| `type_text(&mut self, text: &str, submit: bool) -> Result<(), String>` | Injects layout-independent Unicode text + `Enter` if `submit` is true. |
| `press_hotkey(&mut self, keys: &[String]) -> Result<(), String>` | Sends a keyboard shortcut (e.g., `["Ctrl", "S"]`, `["Alt", "Tab"]`). |
| `scroll(&mut self, target: Option<Rect>, direction: ScrollDirection, amount: u32) -> Result<(), String>` | Scrolls vertically/horizontally, optionally centered on `target`. |
| `launch_app(&mut self, name: &str, args: &[String]) -> Result<(), String>` | Spawns an application directly (never via a shell). |

### Optional Methods with Default Implementations (7)

| Method | Default Behavior | Purpose |
| :--- | :--- | :--- |
| `manage_desktop(&mut self, action: DesktopAction, desktop_id: Option<&str>)` | `Err("not supported")` | Virtual desktops (`create`/`list`/`switch`/`close`). |
| `capture_region(&mut self, region: Rect)` | `Err("not supported")` | Bounded vision fallback capped at `MAX_REGION_CAPTURE_DIM = 640`. |
| `list_windows(&mut self)` | `Err("not supported")` | Lists visible windows without stealing focus. |
| `snapshot_window(&mut self, window_id: &str, max_depth: usize)` | `Err("not supported")` | Reads a specific background window. |
| `desktop_session_state(&self)` | `DesktopSessionState::default()` | Tracks user desktop, AI desktop, and launched PIDs. |
| `return_to_user_desktop(&mut self)` | `Ok(None)` | Automatically returns to the user's desktop on `emergency_stop`. |
| `cleanup_desktop_session(&mut self, close_ai_desktop: bool)` | `Ok("Desktop session already clean")` | Clean teardown when closing a session. |

### Associated Types

- `WindowInfo { id, title, bounds: Rect, is_foreground }`
- `DesktopAction { Create, List, Switch, Close }`
- `DesktopInfo { id, index, name, is_current }`
- `TrackedApp { pid, name, desktop_id }`
- `DesktopSessionState { user_desktop_id, ai_desktop_id, tracked_apps }`
- `RegionCapture { mime_type, width, height, base64_data }`
- Global constant: **`MAX_REGION_CAPTURE_DIM: u32 = 640`**

---

## 3. Mandatory Security & Performance Invariants

1. **Password fields**: Always return `value: None` (never read `PasswordText` / `AXSecureTextField` / `CachedIsPassword`).
2. **Zero shell execution**: `launch_app` must call `std::process::Command::new(bin).args(args)` directly (never `sh -c` or `cmd /C`).
3. **No full-screen screenshots**: `capture_region` must reject any width/height `== 0` or `> MAX_REGION_CAPTURE_DIM` (`640`).
4. **Token budget**: Cap at ~`300` nodes (`MAX_NODES`), `80` chars for `name`, `200` chars for `value`; filter off-screen, zero-size, and duplicate elements.
5. **Latency target**: Aim for **`< 50 ms`** warm snapshots.
6. **Multi-monitor & DPI**: Keep physical coordinates consistent between UI tree bounds and mouse injection (support negative coordinates on secondary displays).
7. **Cargo target isolation**: Gate OS-specific crates strictly under `[target.'cfg(target_os = "linux")'.dependencies]` in `core/os-adapter/Cargo.toml`.

---

## 4. Step-by-Step: Contributing a Linux (`AT-SPI2`) Adapter

### Step 1 — Linux-Only Dependencies

In `core/os-adapter/Cargo.toml`:

```toml
[target.'cfg(target_os = "linux")'.dependencies]
# D-Bus AT-SPI2 accessibility tree
# atspi = "..."
# zbus = "..."
```

For input injection & bounded region capture:
- **X11**: `XTest` / `x11rb` (reliable for clicks, keyboard, scroll, and region capture).
- **Wayland**: `uinput` / `ydotool` / XDG portals (`org.freedesktop.portal.RemoteDesktop`, `Screenshot`) depending on compositor (GNOME/KDE/Sway/Hyprland).

### Step 2 — Module & Wiring

1. Create `core/os-adapter/src/linux.rs` exposing `#[derive(Default)] pub struct LinuxAdapter;`.
2. Export it in `core/os-adapter/src/lib.rs`:
   ```rust
   #[cfg(target_os = "linux")]
   pub mod linux;
   ```
3. Wire `LinuxAdapter` in `core/mcp-server/src/main.rs` (`create_adapter` and `ServerState::new`, under `#[cfg(target_os = "linux")]`).

### Step 3 — AT-SPI2 → `UiRole` Mapping

| AT-SPI2 Role | `UiRole` | Notes |
| :--- | :--- | :--- |
| `PushButton` / `ToggleButton` | `UiRole::Btn` | Leaf |
| `Entry` / `ComboBox` | `UiRole::Input` | Read value only if non-sensitive |
| `PasswordText` | `UiRole::Input` | **Always `value: None`** |
| `Text` / `DocumentFrame` / `DocumentWeb` | `UiRole::Edit` | Truncate to 200 chars |
| `Link` | `UiRole::Link` | — |
| `MenuItem` / `CheckMenuItem` | `UiRole::Menu` | — |
| `PageTab` | `UiRole::Tab` | — |
| `CheckBox` | `UiRole::Chk` | — |
| `RadioButton` | `UiRole::Radio` | — |
| `List` / `Tree` / `Table` | `UiRole::List` | Skip if unnamed |
| `ListItem` / `TreeItem` / `TableCell` | `UiRole::Item` | — |
| `Dialog` / `Alert` | `UiRole::Dialog` | — |
| `Label` / `Static` | `UiRole::Text` | Skip if empty |

### Step 4 — Multi-Window & Virtual Desktops

- **`list_windows` / `snapshot_window`**: Enumerate applications exposed by `org.a11y.atspi.Registry` (`GetChildren` on the Desktop node) with stable IDs (e.g., `atspi-<app>-<idx>`).
- **`manage_desktop`**: On X11, use EWMH properties (`_NET_NUMBER_OF_DESKTOPS`, `_NET_CURRENT_DESKTOP`, `_NET_CLIENT_LIST`); on Wayland, use compositor IPC.

### Step 5 — Headless CI Tests & Manual Verification

- Pure unit tests (role mapping, capture bounds validation, ID parsing, app alias normalization) must run in headless CI **without an X11/Wayland display**.
- Live desktop integration tests must be marked `#[ignore = "requires an interactive Linux desktop session"]`.
- Verify `cargo run -p noname-mcp-server -- --doctor`.

---

## 5. Pre-PR Checklist (`core/`)

- [ ] `cargo fmt --all -- --check` passes cleanly.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with **0 warnings**.
- [ ] `cargo test --workspace` passes 100%.
- [ ] `cargo run -p noname-mcp-server -- --doctor --mock` exits with code `0`.
- [ ] `windows.rs` and `macos.rs` remain untouched and passing.
- [ ] Update `CONTEXT.md` at the end of your PR.
