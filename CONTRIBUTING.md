# Contributing to Cluser

Thank you for contributing to **Cluser**! This guide lets any developer on **macOS** or **Windows** clone the repository, run the full test suite, and submit a clean Pull Request in under **5 minutes**.

---

## 1. Prerequisites

| Tool | Version | Installation |
| :--- | :--- | :--- |
| **Rust** (`cargo`, `rustc`) | Stable | https://rustup.rs |
| **Node.js** (`node`, `npm`) | 20+ | https://nodejs.org |
| **macOS** | macOS 13+ | `xcode-select --install` + grant **Accessibility** permission in *System Settings → Privacy & Security → Accessibility* |
| **Windows** | Win 10/11 | Visual Studio Build Tools (*Desktop development with C++*) + WebView2 (preinstalled on Win 11) |
| **Ollama** *(optional)* | Latest | https://ollama.com then `ollama pull qwen2.5:7b` to test local prompts with no API key |

---

## 2. One-Command Dev Setup

```bash
git clone https://github.com/touregaming48-prog/Cluser.git
cd Cluser
```

- **macOS:**
  ```bash
  ./scripts/dev.sh
  ```
- **Windows (PowerShell):**
  ```powershell
  .\scripts\dev.ps1
  ```

### Load the Browser Bridge Extension (Optional, Recommended)
1. Once Cluser opens, go to **Extensions** (or **AI Desktop**) and click **Select folder** on *Browser Bridge*.
2. Open `chrome://extensions` (or `edge://extensions` / `comet://extensions`) and enable **Developer mode**.
3. **Drag and drop** the `browser-bridge` folder onto the page — the badge switches to green (`Connected · DOM 5 ms`).

---

## 3. Repository Layout & Ownership Boundaries

| Directory | Contents | Stack |
| :--- | :--- | :--- |
| `core/` | OS engine (`protocol`, `os-adapter` Win/macOS/Mock, `mcp-server` stdio + `--doctor`) | Rust |
| `app/` | Desktop app (Multi-AI Prompt, AI Desktop, Settings, Bézier Cursor Overlay, HUD, Tray) | Tauri v2 + TypeScript + Vite |
| `extensions/browser-bridge/` | Manifest V3 extension (5 ms DOM, `browser_extract`, tab/media control, security guards) | JavaScript (MV3) |
| `skills/` | Lightweight Markdown playbooks for desktop/web apps | Markdown |
| `protocol/` | Shared contract (`mcp-tools.json`, `ui-tree.schema.json`, `ipc-events.ts`) | JSON Schema / TypeScript |
| `benchmarks/` | Reproducible latency, token, and RAM benchmark suite | Node.js |

> **Want to add Linux (`AT-SPI2`) support?** Check out our step-by-step guide in **[docs/ADAPTER-GUIDE.md](docs/ADAPTER-GUIDE.md)**!

---

## 4. Verification Checklist (Run Before Every PR)

```bash
# 1. Core Rust workspace formatting, linting, and tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Desktop app frontend build + Tauri Rust tests & clippy
cd app && npm run build
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test

# 3. MCP server self-check
cargo run -p noname-mcp-server -- --doctor --mock

# 4. Browser extension syntax & JSON schema checks
node --check extensions/browser-bridge/background.js
node --check extensions/browser-bridge/content.js
node --check extensions/browser-bridge/popup.js
python3 -m json.tool protocol/mcp-tools.json > /dev/null
```

---

## 5. Git & Pull Request Guidelines

1. Read **[AGENTS.md](AGENTS.md)** and **[CONTEXT.md](CONTEXT.md)** before starting (especially when collaborating with AI coding agents).
2. Branch off `main`:
   ```bash
   git checkout main && git pull origin main
   git checkout -b feat/your-feature
   ```
3. Use clear **Conventional Commits**:
   - `feat(core): ...`, `feat(app): ...`, `feat(browser): ...`, `fix(...): ...`, `docs(...): ...`
4. Never change a contract in `protocol/` without synchronizing both `core/` and `app/` (and calling it out in your PR).
5. **Follow [SECURITY.md](SECURITY.md)**: never commit API keys or personal paths, preserve password/payment/destructive-action blocks, and respect the `Ctrl+Alt+Esc` emergency stop.
6. Open a Pull Request and verify that all CI checks (**Windows + macOS**) pass.
