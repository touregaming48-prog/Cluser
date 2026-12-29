# Cluser — Silicon Valley Open-Source Launch Playbook

A concrete, step-by-step guide to launching **Cluser** on **Hacker News (Show HN)**, **X (Twitter)**, **Reddit**, and **LinkedIn** so engineers, founders, and recruiters take it seriously from day one.

---

## Phase 0 — Pre-Launch Checklist (Do in Order)

1. **Repo is already Public** (`https://github.com/touregaming48-prog/Cluser`) with unlimited free GitHub Actions CI.
   - Verify GitHub **Topics**: `mcp`, `rust`, `tauri`, `computer-use`, `ai-agent`, `ollama`, `accessibility`, `macos`, `windows`, `open-source`
   - Verify **Social Preview** (`Settings → Social preview`) uses `docs/assets/cluser-social-preview.png`
2. **Release `v1.0.0` is live!** Next milestone: tag **`v1.1.0`** to trigger the automated V2 Windows (`.exe`/`.msi`) + macOS (`.dmg`) build and light up the in-app update checker for `v1.0.0` users:
   - Bump version to `1.1.0`, commit, then `git tag v1.1.0 && git push origin v1.1.0`.
3. **Record the 30-second demo video** (see script below) and save a crisp GIF/MP4 in `docs/assets/cluser-demo.gif` (then uncomment the demo block at the top of `README.md`).
4. **Submit `Cluser Browser Bridge` to the Chrome Web Store** (see [`docs/CHROME-WEB-STORE.md`](CHROME-WEB-STORE.md)).

---

## Phase 1 — The 30-Second Demo Video (Most Important Asset)

Engineers scroll on mute. Keep it **1080p, 60 fps, 25–35 seconds max, zero talking, crisp visual proof**:

- **0:00–0:04**: Split screen — **Cluser** on the left (dark mode, English UI) + Chrome/Word on the right. User types 1 prompt: *"Search Wikipedia for Alan Turing, open Word, and write a clean 3-bullet summary."*
- **0:04–0:14**: Browser Bridge extracts Wikipedia in **5 ms** (zero screenshots) → visible glowing Bézier cursor glides smoothly to Word → types the structured summary cleanly.
- **0:14–0:22**: Zoom/highlight the token pill at the bottom of Cluser: **`~93 tokens · 0 screenshots · 12 ms`** vs traditional screenshot Computer Use (`~7,500 tokens`).
- **0:22–0:30**: Quick cut showing `agy` / Claude Code calling Cluser over MCP in the terminal (`Cluser` wakes silently in the menu bar, executes with the floating `Pause / Stop` HUD, then hits `Ctrl+Alt+Esc` to show the instant emergency stop).

---

## Phase 2 — Launch Day Schedule (Best Timing)

- **Best days**: **Tuesday, Wednesday, or Thursday**
- **Best time**: **8:30–9:30 AM Pacific Time** (**17:30–18:30 Paris time**) — hits both San Francisco morning coffee and European evening traffic.
- **Golden rule**: Stay online for the first **3–4 hours** after posting and reply honestly, technically, and humbly to every single comment (especially criticism!).

---

## Phase 3 — Copy-Paste Launch Templates

### 1. Hacker News — `Show HN`
Submit at https://news.ycombinator.com/submit

- **URL:** `https://github.com/touregaming48-prog/Cluser`
- **Title (≤ 80 chars, zero hype):**
  > `Show HN: Cluser – Zero-screenshot MCP desktop engine in Rust (5ms DOM + AX/UIA)`

- **First Comment (post immediately after submitting — HN loves honest technical maker comments):**
  > Hi HN! We're two junior developers (one on macOS, one on Windows 11) who got frustrated watching Computer Use agents burn 1,500–4,000 tokens and 1–2 seconds per click just streaming full-screen screenshots to cloud vision APIs.
  >
  > So we built **Cluser** (MIT): an open-source, ~0.9 MB Rust MCP server + Tauri v2 desktop layer that replaces screenshot loops with a 3-tier perception pipeline:
  >
  > 1. **5 ms local Browser DOM bridge (MV3)** over `127.0.0.1:47891` for web apps (~40–80 tokens).
  > 2. **Native OS Accessibility trees + delta diffs** (`IUIAutomation` on Windows, bounded-BFS `AXUIElement` in Swift on macOS) for exact bounding-box clicks via `SendInput` / `CGEvent`.
  > 3. **On-device local OCR fallback** (`Windows.Media.Ocr` / `Apple Vision`) for opaque canvas apps — still zero screenshots sent to the cloud.
  >
  > On our 5-scenario benchmark (`node benchmarks/bench.mjs`), this cuts token usage from ~24,000 tokens (screenshot baseline) down to 593 tokens (**−97.5% / 40.5×**) with ~13 ms median latency and ~17 MB RAM.
  >
  > **Security & trust were our #1 concern**:
  > - Fail-closed IPC (actions are denied unless the local desktop app approves).
  > - Hard-coded Rust + DOM guards block password/2FA/credit-card fields and payment/delete buttons — even if an LLM hallucinates or hits prompt injection.
  > - Global `Ctrl+Alt+Esc` emergency stop (< 50 ms) + visible Bézier cursor overlay + floating Pause/Stop HUD (no stealth mode).
  > - Works with Claude Code, Cursor, Codex, Antigravity over MCP, or 100% free local Ollama (`qwen2.5:7b` with 16K ctx).
  >
  > **Known limitations right now**: macOS/Windows installers aren't code-signed yet (standard OSS `xattr -cr` / SmartScreen), and Linux `AT-SPI2` isn't implemented yet (we wrote `docs/ADAPTER-GUIDE.md` if anyone wants to take a stab!).
  >
  > We'd love brutally honest feedback on the architecture, benchmarks, and security model!

---

### 2. X (Twitter) — Launch Thread (4 Short Posts)

**Post 1 (Attach the 30-second video):**
> Screenshot-based Computer Use is too slow and expensive (~1,500–4,000 tokens per click).
>
> We built **Cluser** — an open-source, zero-screenshot MCP desktop engine in Rust (~0.9 MB) for Claude Code, Cursor, Codex & local Ollama.
>
> • 5 ms DOM + native Windows UIA / macOS AX + local OCR
> • 97.5% fewer tokens (40.5×)
> • Hard-coded password & payment blocks
>
> MIT · macOS + Win 11 🧵👇
> https://github.com/touregaming48-prog/Cluser

**Post 2 (Attach the benchmark table screenshot):**
> Why 3-tier perception beats screenshot loops:
>
> 1. Web → local 5 ms DOM bridge (~40–80 tok)
> 2. Native apps → Windows `IUIAutomation` / macOS `AXUIElement` with delta diffs
> 3. Opaque apps → on-device `Windows.Media.Ocr` / `Apple Vision`
>
> Result across 16 real steps: **593 tokens vs 24,000** (~13 ms median latency, 17 MB RAM). Reproducible via `node benchmarks/bench.mjs`.

**Post 3 (Security):**
> Nobody wants an autonomous agent silently clicking "Buy Now" or typing into a password box.
>
> Cluser is fail-closed & local-first:
> • Hard-coded Rust + DOM guards block passwords, 2FA, cards & payments
> • Visible Bézier cursor + floating Pause/Stop HUD (never stealth)
> • `Ctrl+Alt+Esc` kills everything in < 50 ms

**Post 4 (CTA):**
> Plug it into Claude Code / Cursor / Antigravity over MCP, or run it 100% free with local Ollama (`qwen2.5:7b`).
>
> Built from scratch by two junior devs (one on macOS, one on Windows). Stars, brutal feedback & Linux `AT-SPI2` contributors welcome!
> https://github.com/touregaming48-prog/Cluser

---

### 3. Reddit — Tailored Posts (Don't Spam — Adapt to Each Subreddit)

- **`r/LocalLLaMA`** *(Angle: Running a real Computer Use agent locally on `qwen2.5:7b` with 0 screenshots!)*
  - Title: `We built an open-source zero-screenshot MCP desktop engine in Rust so local 7B models (Ollama qwen2.5:7b) can actually control macOS & Windows at ~50 tokens/step`
  - Ready-to-post body:
    > Local 7B models choke when you feed them full-screen screenshots on every click (~1,500–4,000 tokens + slow vision latency). So two of us (one on macOS, one on Windows 11) built **Cluser** (MIT): a **0.96 MB** Rust MCP server + Tauri v2 desktop app that gives **Ollama (`qwen2.5:7b`, 16K ctx)**, Gemini, Claude, Cursor, or Codex native OS control with **zero screenshots by default**.
    >
    > **3-tier perception pipeline**:
    > 1. **5 ms local Browser DOM Bridge (MV3)** over `127.0.0.1:47891` (~40–80 tokens).
    > 2. **Native OS Accessibility trees + delta diffs** (`IUIAutomation` on Windows, `AXUIElement` on macOS).
    > 3. **On-device local OCR** (`Windows.Media.Ocr` / `Apple Vision`) + opt-in bounded `inspect_screen` only for opaque canvas apps (e.g. FL Studio, Blender).
    >
    > **Reproducible benchmark (`node benchmarks/bench.mjs` on Windows 11)**:
    > - **593 tokens vs 24,000** screenshot baseline across 16 steps (**−97.5% / 40.5× fewer tokens**)
    > - **12.79 ms** median total latency (**7.24 ms** JSON-RPC init)
    > - **0.96 MB** release binary · **6.96 MB** RAM mock / **23.37 MB** live
    >
    > **Latest V2 highlights**: 120 fps minimum-jerk cursor with Dock/Taskbar click-to-launch, live voice dictation (Gemini / Whisper / Apple Speech), global hotkeys (`Ctrl+Shift+Space`/`⌘⇧Space` to summon, `Ctrl+Alt+Space`/`⌥⇧Space` for voice, `Ctrl+Alt+Esc` emergency stop < 50 ms), real OS image clipboard (`copy_image`), and an in-app GitHub Releases updater.
    >
    > Repo + prebuilt Windows/macOS installers: https://github.com/touregaming48-prog/Cluser
    >
    > Honest feedback welcome — especially from anyone running small local models or interested in writing the Linux `AT-SPI2` adapter (`docs/ADAPTER-GUIDE.md`).

- **`r/rust`** *(Angle: Systems engineering — 0.9 MB LTO binary, cross-platform OS traits, Win32 UIA + macOS AX + Tauri v2)*
  - Title: `Cluser: a 0.9 MB Rust MCP server for zero-screenshot desktop automation (Windows UIA + macOS AX + local OCR, 17 MB RAM)`
  - Emphasize: `OsAdapter` trait design, fail-closed security in Rust, `clippy -D warnings` clean, Linux `AT-SPI2` guide (`docs/ADAPTER-GUIDE.md`).

- **`r/ClaudeAI`** *(Angle: Giving Claude Code native desktop control without burning your context window)*
  - Title: `Open-source MCP server (Rust) that gives Claude Code native macOS/Windows desktop control using 97.5% fewer tokens than screenshots`

---

### 4. LinkedIn (For US/EU Tech Recruiters, Staff Engineers & Startup Founders)

> Over the past few weeks, my teammate Elies and I built **Cluser** — an open-source (MIT), zero-screenshot MCP desktop engine written in **Rust, Swift, Win32, and TypeScript (Tauri v2)**.
>
> **The problem we wanted to solve:**
> Current Computer Use agents send full-screen screenshots to cloud vision APIs on every single click — slow (~500ms–2s), expensive (~1,500–4,000 tokens/step), and a privacy nightmare.
>
> **What we engineered instead:**
> • A **~0.9 MB Rust MCP server** (~17 MB RAM) exposing a 3-tier zero-screenshot pipeline: **5 ms Browser DOM bridge → Native Windows UIA / macOS AXUIElement + delta diffs → On-device local OCR**.
> • **−97.5% token reduction (40.5×)** in reproducible benchmarks (`593` vs `24,000` tokens across 16 steps).
> • **Defense-in-depth security**: fail-closed IPC, hard-coded Rust + DOM guards blocking passwords/2FA/payments, visible Bézier cursor overlay, and a `< 50 ms` `Ctrl+Alt+Esc` kill switch.
> • Works natively with **Claude Code, Cursor, Codex, Antigravity**, and **100% free local Ollama (`qwen2.5:7b`)**.
>
> We're two junior engineers passionate about AI systems, developer tools, and low-level performance — and we'd love feedback from the community!
>
> GitHub: https://github.com/touregaming48-prog/Cluser
>
> #Rust #MCP #AI #OpenSource #SystemsEngineering #DevTools #Tauri
