<div align="center">
  <img src="docs/assets/cluser-logo.png" width="120" height="120" alt="Cluser" />
  <h1>Cluser</h1>
  <p><strong>Open-source, zero-screenshot MCP desktop engine in Rust — give Claude Code, Cursor, Codex, or local Ollama LLMs native OS control in 5 ms with 97.5% fewer tokens.</strong></p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-2563eb.svg" alt="License: MIT" /></a>
    <a href="#quick-start"><img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%2011-334155.svg" alt="Platform: macOS | Windows 11" /></a>
    <a href="protocol/mcp-tools.json"><img src="https://img.shields.io/badge/Protocol-MCP-0d9488.svg" alt="Protocol: MCP" /></a>
    <a href="benchmarks/REPORT.md"><img src="https://img.shields.io/badge/Tokens%20Saved-97.5%25%20(40.5x)-16a34a.svg" alt="Tokens Saved: 97.5% (40.5x)" /></a>
    <a href="SECURITY.md"><img src="https://img.shields.io/badge/Security-Fail--Closed%20%7C%20Local--First-7c3aed.svg" alt="Security: Fail-Closed | Local-First" /></a>
  </p>
</div>

<!--
  Launch demo slot: drop your 30-second MP4/GIF here once recorded (see docs/LAUNCH-PLAYBOOK.md)
  <div align="center">
    <img src="docs/assets/cluser-demo.gif" width="840" alt="Cluser live demo" />
  </div>
-->

---

## Why Cluser?

Traditional Computer Use agents stream full-screen screenshots to cloud vision models on every click — burning **1,500–4,000 tokens per step**, adding **450 ms–2 s of latency**, and leaking your screen to external APIs.

**Cluser** replaces screenshot loops with a **~0.9 MB Rust MCP server** and a **Tauri v2 desktop layer** built around a **3-tier zero-screenshot perception pipeline**:

1. **Tier 1 — 5 ms Browser DOM Bridge (`extensions/browser-bridge`)**: Reads structured web elements (Wikipedia, YouTube, Amazon, GitHub, Google, etc.) over a local WebSocket (`127.0.0.1:47891`) in **~5–30 ms (~40–80 tokens)** — zero screenshots.
2. **Tier 2 — Native OS Accessibility Trees + Delta Diffs**: Queries **Windows `IUIAutomation`** and **macOS `AXUIElement`** natively, computes minimal diffs between actions, and injects exact bounding-box clicks via `SendInput` / `CGEvent`.
3. **Tier 3 — On-Device Local OCR Fallback**: Uses **`Windows.Media.Ocr`** and **`Apple Vision`** locally for opaque canvas/custom apps — still zero images uploaded to the cloud.

### Built for Trust, Control & Speed
- **120 fps Minimum-Jerk Human Cursor & Dock / Taskbar Launch**: Smooth human-like cursor motion with expressive click sparks, dynamic speed (`0.5x` / `1x` / `2x`), automatic **Dock (macOS)** & **Taskbar (Windows 11)** click-to-launch (plus universal Start Menu launcher), automatic physical cursor restoration, and a floating **Pause / Stop HUD**.
- **Live Voice Dictation, Neural TTS & Global Hotkeys**: Built-in speech-to-text dictation (Gemini / OpenAI Whisper / Apple Speech), natural neural spoken replies (Gemini / OpenAI TTS with smart OS voice fallback), plus global shortcuts from any app — **`Ctrl+Shift+Space` / `⌘⇧Space`** (summon Cluser), **`Ctrl+Alt+Space` / `⌥⇧Space`** (summon + voice dictation), and **`Ctrl+Alt+Esc`** (fail-closed emergency stop < 50 ms).
- **Focus-Interference Auto-Pause (macOS & Windows 11)**: Switching into another app while Cluser is typing or running shortcuts automatically pauses execution via the floating HUD **Continue** bar so it never steals focus or leaks keystrokes mid-sentence.
- **Native Drag-and-Drop Chat Attachments & Rolling Memory**: Drop photos, PDFs, or Office files (`DOCX`/`ODT`/`XLSX`/`PPTX`) straight into the prompt with static-reference coordinate protection, plus a persistent rolling conversation memory card and 1-click Screen Pin.
- **0-Token Macro Replay & Command Palette (`Ctrl+K` / `⌘K`)**: Save any completed multi-step task via **`⚡ Macro`** for deterministic local replay with zero LLM calls, manage/run/delete macros in **Settings**, pin 1-click routines, and export sessions natively to `Downloads` as Markdown (`.md`) or JSON.
- **Pure-Rust Sandboxed File & Office Readers (`read_file`)**: Read `TXT`, `MD`, `CSV`, `PDF` (`ASCII85 + FlateDecode`), **`DOCX`**, **`ODT`**, **`XLSX`**, and **`PPTX`** in pure Rust (zero PowerShell, zip-bomb capped) with strict `\\?\` sandbox prefix normalization and secret redaction.
- **Native Desktop Vision & Creative Apps (`inspect_screen`)**: DPI-aware bounded window/monitor vision + cross-window drag-and-drop for opaque canvas apps (**FL Studio, Ableton, Blender, Photoshop**) and **real OS image clipboard (`copy_image`)** with automatic WebP/JPEG/BMP → PNG conversion on Windows.
- **In-App GitHub Releases Updater**: Automatic release checks on startup and 1-click verified installer download & launch directly inside **Settings**.
- **Fail-Closed Security by Design**: OS Keychain / **Windows DPAPI** encrypted API keys, **CSWSH WebSocket `Origin` guard** (HTTP 403 on web origins for ports `47890`/`47891`), **Prompt-Injection Shield** (`<UNTRUSTED_CONTENT>`), Supervised approval modal (*Allow Once / Session / Deny*), hard-coded Rust + DOM blocks on password/credit-card/2FA fields and payment/delete buttons, and automatic return to your main desktop on emergency stop.
- **Works With Any Model or Coding Agent**: Native **MCP stdio server** for Claude Code, Cursor, Codex CLI, Gemini CLI, and Antigravity — plus a built-in desktop chat with rich Markdown, collapsible execution debrief, **100% free local Ollama (`qwen2.5:7b`)**, Google Gemini, Anthropic Claude, OpenAI, DeepSeek, Mistral, and OpenRouter.
- **Dedicated AI Virtual Desktops**: Create and manage isolated Windows virtual desktops and macOS Spaces (`manage_desktop`).
- **Interactive 3D & WebGL Navigation**: Automatically detects Three.js / Spline / Sketchfab / Matterport / Google Earth `<canvas>` scenes, orbits & pans via smooth native `drag_mouse`, walks via hardware `hold_key` (`WASD` / Arrows), zooms with canvas `WheelEvent`, and uses on-demand bounded (`≤ 640 px`) canvas inspection with automatic frame pruning.
- **Lightweight App Skills (`skills/*.md`)**: ~1 KB Markdown playbooks including **`creative-daw.md`**, **`office-suite.md`** (Word, Excel, PowerPoint, Outlook), Apple Music, Spotify, Discord, Notion, Figma, Obsidian, VS Code, and 3D WebGL — installable in one click inside the app.

---

## Reproducible Benchmarks

Measured on Windows 11 (`0.96 MB` LTO/strip release binary, local OCR included). Reproduce locally with `node benchmarks/bench.mjs` — see the full methodology in [`benchmarks/REPORT.md`](benchmarks/REPORT.md):

| Scenario | Cluser Tokens | Screenshot Baseline | Token Savings | Median Latency |
| :--- | :---: | :---: | :---: | :---: |
| **5 Batched Actions (`batch_actions` + delta)** | **93** | 7,500 | **−98.8%** | **11.03 ms** |
| **Filtered Web Navigation (`filter` / 5 ms DOM)** | **41** | 3,000 | **−98.6%** | **0.38 ms** |
| **Multi-Window & Multi-Monitor (`window_id`)** | **60** | 3,000 | **−98.0%** | **0.27 ms** |
| **Isolated AI Desktop (`manage_desktop`)** | **116** | 6,000 | **−98.1%** | **0.56 ms** |
| **Targeted Region Fallback (`get_region_screenshot`)** | **283** | 4,500 | **−93.7%** | **0.55 ms** |
| **Total (5 Combined Scenarios · 16 Steps)** | **593** | **24,000** | **−97.5% (40.5×)** | **12.79 ms** |

- **Live RAM Footprint**: **`23.37 MB`** native live (`6.96 MB` mock mode)
- **JSON-RPC Init (median)**: **`7.24 ms`**
- **MCP Server Release Binary**: **`0.96 MB`** (Windows) / **`0.82 MB`** (macOS Apple Silicon)

---

## Quick Start

### Option 1 — Prebuilt Installers (Zero Setup)

1. Download the latest release from [**GitHub Releases**](../../releases):
   - **macOS (Apple Silicon)**: `.dmg` (bundles the app + native `noname-macos-perception` Swift helper + `browser-bridge` + `skills/`).  
     *Note: Open-source builds are not Apple-notarized yet. On first launch, run `xattr -cr /Applications/Cluser.app` in Terminal.*
   - **Windows 11**: `.exe` (NSIS) or `.msi` (bundles the app + `noname-mcp-server.exe` sidecar + `browser-bridge` + `skills/`).  
     *Note: If Windows SmartScreen warns on an unsigned open-source installer, click **More info → Run anyway**.*
2. Launch **Cluser** and complete the 30-second onboarding.
3. Choose your AI engine in **Settings → Models & API**:
   - **100% Local & Free (Ollama)**: Install [Ollama](https://ollama.com), run `ollama pull qwen2.5:7b` (copyable right inside Settings), and click **Detect models** under **Ollama (Local)** — Cluser automatically lists installed local models as clickable chips with a 16K context window.
   - **Cloud API Keys (Stored Locally Only)**: Google Gemini (1-click link to a free key at `aistudio.google.com/apikey`), Anthropic Claude, OpenAI, DeepSeek, Mistral, or OpenRouter.
   - **External Coding CLIs (MCP)**: Go to **Settings → CLI** for 1-click copy-paste configs for Claude Code, Cursor, Codex CLI, Gemini CLI, and Antigravity — plus a built-in **`--doctor`** check.

### Option 2 — Build & Run from Source (1 Command)

**Prerequisites**: [Rust (stable)](https://rustup.rs) + [Node.js 20+](https://nodejs.org) *(+ Xcode CLI tools on macOS, or MSVC C++ Build Tools on Windows)*.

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

The script verifies Rust/Node, builds `noname-mcp-server`, runs `--doctor`, installs frontend dependencies, and launches Cluser in dev mode.

### Global Shortcuts

| Action | Windows | macOS |
| :--- | :---: | :---: |
| **Summon Cluser & focus prompt** | `Ctrl+Shift+Space` | `⌘⇧Space` |
| **Summon Cluser & toggle voice dictation** | `Ctrl+Alt+Space` | `⌥⇧Space` |
| **Emergency stop (< 50 ms, return to main desktop)** | `Ctrl+Alt+Esc` | `Ctrl+Alt+Esc` |

---

## Connect Any MCP Client (Claude Code, Cursor, Codex, Antigravity)

Add Cluser's Rust MCP server to your client's `mcp_config.json` (or copy the exact path from **Settings → CLI** inside the app):

```json
{
  "mcpServers": {
    "cluser": {
      "command": "/path/to/Cluser/target/release/noname-mcp-server",
      "args": []
    }
  }
}
```

When invoked from the terminal, the MCP server automatically wakes Cluser in lightweight tray/menu-bar mode (`Cluser --background`), displays the live cursor & HUD while working, and enforces all permission & security guards.

---

## Enable the 5 ms Browser Bridge Extension (10 Seconds)

Works with **Google Chrome, Comet, Edge, Brave, Arc, and Firefox (109+)** (macOS & Windows):

- **Chromium (Chrome / Edge / Brave / Comet / Arc)**:
  1. Open **Extensions** (or **AI Desktop**) inside Cluser and click **Select folder** on the *Browser Bridge* card.
  2. Open `chrome://extensions` (or `edge://extensions` / `comet://extensions`) and enable **Developer mode** (top right).
  3. **Drag and drop** the `browser-bridge` folder onto the Extensions page (or click *Load unpacked*).
- **Firefox (109+)**:
  1. Open `about:debugging#/runtime/this-firefox` and click **Load Temporary Add-on…**.
  2. Select `extensions/browser-bridge-firefox/manifest.json`.

The status indicator turns green (**`ON` / `Connected · DOM 5 ms`**) — Cluser now reads web pages directly in ~5–30 ms with zero screenshots.

---

## Architecture

```mermaid
flowchart LR
    CLI["MCP Client / Built-in Prompt"] <--> MCP["core/mcp-server (Rust · 0.9 MB)"]
    MCP <--> PERM["Security & Permission Guard"]
    PERM <--> OS["core/os-adapter (Win UIA / macOS AX / Local OCR)"]
    OS --> INPUT["Bézier Mouse, Unicode Keyboard & Virtual Desktop"]
    MCP <-->|ws://127.0.0.1:47890| APP["app/ (Tauri v2: UI, Cursor Overlay, HUD)"]
    EXT["extensions/browser-bridge (5 ms DOM)"] <-->|ws://127.0.0.1:47891| APP
```

```text
Cluser/
├── protocol/              # Shared contract (10 MCP tools incl. list_windows, UI tree schema, IPC events)
├── core/                  # Rust workspace (protocol, os-adapter Win/Mac/OCR, mcp-server)
├── app/                   # Tauri v2 desktop app (Multi-AI Prompt, Cursor Overlay, HUD, Tray)
├── skills/                # Lightweight Markdown app playbooks (~1 KB each)
├── extensions/
│   ├── browser-bridge/         # Chrome/Edge/Brave MV3 extension (5 ms DOM, exponential backoff)
│   └── browser-bridge-firefox/ # Firefox 109+ MV3 extension (SHA-256 parity)
├── benchmarks/            # Reproducible latency / token / RAM benchmark suite
├── scripts/               # Dev scripts (dev.sh / dev.ps1) & store zip packager (package-extensions.ps1)
├── docs/                  # Architecture, Linux AT-SPI2 adapter guide, CWS kit, launch playbook
├── SECURITY.md            # Threat model & fail-closed security policy
└── CONTRIBUTING.md        # Developer setup & PR guidelines
```

---

## Documentation & Contributing

- **[CONTRIBUTING.md](CONTRIBUTING.md)** — 5-minute dev setup, verification commands, and PR workflow.
- **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)** — Deep dive into the 3-tier perception pipeline and adaptive routing.
- **[docs/ADAPTER-GUIDE.md](docs/ADAPTER-GUIDE.md)** — How to implement a new OS backend (e.g., **Linux AT-SPI2**).
- **[SECURITY.md](SECURITY.md)** — Threat model, fail-closed IPC, password/payment blocks, and `Ctrl+Alt+Esc` emergency stop.
- **[benchmarks/REPORT.md](benchmarks/REPORT.md)** — Full benchmark methodology and raw measurements.

## License

Released under the [MIT License](LICENSE).
