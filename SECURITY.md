# Security Policy — Cluser

> **Summary:** Cluser is engineered to be **100% local-first**, **fail-closed**, and **transparently supervised by the user**. No third-party cloud relay sits between your machine and your chosen AI model.

---

## 1. Supported Versions

| Version | Security Support |
| :--- | :---: |
| `0.1.x` (pre-release / `main`) | ✅ Active fixes |
| `1.0.x` (stable release) | ✅ Active fixes |

---

## 2. Threat Model & Built-in Defenses

| Threat | Implemented Defense | Location |
| :--- | :--- | :--- |
| **Action executed without user consent / desktop app absent** | **Fail-closed IPC policy**: every sensitive action (`mouse_keyboard`, `launch_app`, `manage_desktop` other than `list`) requires an explicit `permission_response` over local WebSocket (`ws://127.0.0.1:47890`). If the desktop app is disconnected, execution is denied (except the dev-only `--no-ipc` flag). | `core/mcp-server/src/ipc.rs` |
| **Accidental typing in sensitive fields or secret leakage** | Multi-layer EN/FR filtering (`check_sensitive_input_field` in MCP + `is_sensitive_field_label` in native app + `SENSITIVE_INPUT_PATTERN` in Browser Bridge) automatically blocks password, OTP/2FA, API key, credit card, CVV, IBAN, and expiration fields. OS-level redaction via `CachedIsPassword` (Windows UIA) and `AXSecureTextField` (macOS). Typed text is never logged in plaintext in `action_log`, IPC frames, `LoopBreaker` (hashed), `RECOVERY_FAILED` errors, or `stderr`. | `core/mcp-server/src/security.rs`, `core/os-adapter/src/windows.rs`, `core/os-adapter/src/macos.rs`, `app/src-tauri/src/macos_exec.rs`, `extensions/browser-bridge/content.js` |
| **Prompt injection triggering destructive or financial clicks** | EN/FR critical-click detection (`check_critical_click` + `is_dangerous_click_label` + `DANGEROUS_PATTERNS`) intercepts checkout, pay, place order, delete account, wipe, reset, and revoke actions. Triggers `request_explicit_confirmation`, which **bypasses any session cache**, refuses in `--no-ipc` mode, and forbids silent execution inside `batch_actions` or self-healing retries. | `core/mcp-server/src/security.rs`, `core/mcp-server/src/ipc.rs`, `app/src-tauri/src/macos_exec.rs`, `extensions/browser-bridge/content.js` |
| **Loss of control during autonomous execution** | Global **`Ctrl+Alt+Esc` emergency stop**: unblocks any pending request in **< 50 ms**, revokes all session grants immediately, aborts `wait_ms` / `batch_actions`, and switches back to the user's primary desktop (`return_to_user_desktop`). | `core/mcp-server/src/ipc.rs`, `core/mcp-server/src/main.rs`, `core/os-adapter/src/windows.rs`, `app/src-tauri/src/lib.rs` |
| **Infinite loops or full-screen screenshot exfiltration** | `LoopBreaker` halts after **3 identical consecutive tool calls**. Zero full-screen screenshot loops: `get_region_screenshot` is strictly capped at **`640×640` px** (`MAX_REGION_CAPTURE_DIM`), UI trees at `MAX_NODES = 300`, and recovery mini-deltas at 25 lines. | `core/mcp-server/src/security.rs`, `core/os-adapter/src/lib.rs`, `core/mcp-server/src/recovery.rs` |
| **Shell command injection** | `launch_app` spawns binaries directly via `std::process::Command::new` with explicit arguments — **never** via `cmd /C` or `sh -c`. | `core/os-adapter/src/windows.rs`, `core/os-adapter/src/macos.rs` |
| **Cross-Site WebSocket Hijacking (CSWSH) & oversized frames** | Both loopback WebSocket servers validate HTTP `Origin` headers via `accept_hdr_with_config` (`4 MiB` max message/frame cap + generation preemption): `127.0.0.1:47890` rejects **all** browser origins (native processes only), and `127.0.0.1:47891` allows only native/extension origins (`chrome-extension://`, `moz-extension://`, `safari-web-extension://`, `extension://`) — rejecting arbitrary web origins with **HTTP 403 Forbidden**. | `app/src-tauri/src/ipc.rs`, `app/src-tauri/src/browser_bridge.rs` |
| **Prompt injection from web pages, files, or clipboard** | **Prompt-Injection Shield v2**: strips zero-width Unicode obfuscation (`U+200B`/`U+FEFF`/etc.), collapses whitespace, escapes case-insensitive `</untrusted_content>` breakouts to `[/UNTRUSTED_CONTENT]`, and wraps `browser_extract`, `get_ui_tree`, `read_file`, `clipboard`, **and attached text files** in `<UNTRUSTED_CONTENT>` passive-data boundaries with `[SECURITY WARNING]`. | `app/src-tauri/src/ai.rs` |
| **Unsafe multimodal attachments & API key leakage in URLs** | Text attachments are capped at **6 files**, redacted with `redact_file_secrets`, and shielded against prompt injection; image attachments are capped at **4 × 8 MiB** base64 with a strict MIME allowlist (`png`/`jpeg`/`webp`/`gif` — blocking SVG/HTML). Gemini STT passes keys via the `x-goog-api-key` HTTP header (never `?key=` URL query strings) and caps audio payloads at 20 MiB base64 (~15 MB raw). | `app/src-tauri/src/ai.rs` |
| **MCP JSON-RPC / `batch_actions` / 0-token macro abuse** | Malformed JSON-RPC returns standard **`-32700`**, `get_region_screenshot` rejects invalid dimensions (`0` or `>7680×4320`), `press_hotkey` rejects empty keys, `batch_actions` forces a fresh snapshot before critical-click checks when `last_snapshot` is absent, and `replay_macro` enforces a **50-step cap** while blocking non-replayable meta tools (`batch_actions`, `update_plan`, `request_user_takeover`, `inspect_canvas`, `inspect_screen`). | `core/mcp-server/src/main.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/permissions.rs` |
| **Focus theft during typing / shortcuts** | **Auto-Pause Focus Guard (macOS & Windows 11)**: detects when the user switches into another app (ignoring Cluser itself) and pauses cleanly via the floating HUD **Continue** bar before sending keystrokes or shortcuts. | `app/src-tauri/src/macos_exec.rs`, `app/src/hud.ts` |
| **UI tree / window-title newline spoofing & memory growth** | Compact UI tree lines and `format_window_list` titles strip control chars/newlines, replace `"` with `'`, cap field/title lengths (UTF-8 safe), and bound `AnchorHistory` (`1024` entries) + `RECOVERY_FAILED` headers (`120` chars). | `core/protocol/src/lib.rs`, `core/os-adapter/src/lib.rs`, `core/mcp-server/src/recovery.rs` |
| **Path traversal, symlinks & sandbox escape (incl. Windows `\\?\`)** | `ensure_safe_path` rejects `..`, skips symlinks in recursive listing, strips Windows verbatim `\\?\` / `\\?\UNC\` prefixes before checking expanded `blocked_prefixes` (`.azure`, `.config/gh`, `.pypirc`, browser profiles, `ntuser.dat`, `vault.dpapi`), expands `redact_file_secrets` (PGP, `gho_`/`ghu_`/`ghs_`, `xoxp-`/`xoxa-`, `glpat-`), and enforces zip-bomb limits (`2 MiB/entry`, `8 MiB` total) in pure-Rust Office readers. | `app/src-tauri/src/fs_tools.rs` |
| **Static attached image mistaken for live screen** | Reference images attached to chat inject an explicit warning forbidding clicking coordinates read from the static image without opening the live target app/site first. | `app/src-tauri/src/ai.rs` |
| **Atomic OS vault writes on Windows** | Windows DPAPI vault writes use a `.tmp` sibling followed by atomic `System.IO.File::Replace` so crashes never corrupt `vault.dpapi`. | `app/src-tauri/src/keychain.rs` |
| **SSRF via `copy_image` & unsafe URLs** | `validate_navigable_http_url` rejects control chars, quotes, and non-`http(s)` schemes before `open_url` (with silent Windows `rundll32`). `validate_remote_image_url` blocks `localhost`, `*.local`, `*.internal`, loopback, private, link-local, metadata (`169.254.0.0/16`), and CGNAT IPs both **before** fetching and **after** HTTP redirects. | `app/src-tauri/src/macos_exec.rs` |
| **Termination of critical OS processes via `close_app`** | `resolve_windows_close_exe` hard-blocks self/system targets (`Cluser`, `noname-mcp-server`, `explorer.exe`, `dwm`, `lsass`, `csrss`, `winlogon`, `services`, `smss`, `svchost`, `wininit`) and validates custom executable names strictly (`[A-Za-z0-9._-]`). | `app/src-tauri/src/macos_exec.rs` |
| **Stealth / invisible background control** | **No stealth mode ever:** even when started via `--background` by a CLI client, Cluser always shows its **macOS menu bar / Windows System Tray icon** (*Open / Emergency Stop / Quit*), displays the **visible AI cursor**, raises the **floating `Pause / Stop` HUD** on CLI activity, and reopens the main window on any permission prompt. | `app/src-tauri/src/lib.rs`, `app/src-tauri/src/ipc.rs` |

---

## 3. Local Key Storage & Privacy

- **100% Local**: Zero telemetry, zero analytics, zero proprietary cloud relay.
- **API Keys**: Encrypted in the native OS vault (**macOS Keychain** / **Windows DPAPI** `%APPDATA%\Cluser\vault.dpapi`); **never** included in exported JSON configs, logs, or Git commits.
- **Loopback-Only Networking**: Local IPC servers bind strictly to `127.0.0.1`:
  - **`47890`**: `core/mcp-server` ↔ Desktop App (`app/`).
  - **`47891`**: Browser extension (`extensions/browser-bridge`) ↔ Desktop App (`app/`).
- **Contributor Hygiene**: `--no-ipc` must never be enabled by default in end-user configurations.

---

## 4. Reporting a Vulnerability

Please **do not** open a public GitHub Issue for security vulnerabilities.

Use **GitHub Private Security Advisories**:
`Security → Advisories → Report a vulnerability` on the official repository.

Please include:
- Cluser version and OS (`noname-mcp-server --doctor` or `--version`).
- A minimal reproduction (never include real API keys or personal data).
- Estimated impact (permission bypass, secret leak, unintended execution, etc.).

**Target response times**: Acknowledgment within **48 hours**, prioritized triage and patch ahead of coordinated disclosure.

---

## 5. Local Integrity Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p noname-mcp-server -- --doctor --mock
```
