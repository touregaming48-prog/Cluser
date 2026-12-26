# Technical Architecture — Cluser

## 1. Performance Targets

| Metric | Traditional Computer Use (Screenshots) | Cluser |
| :--- | :--- | :--- |
| **Tokens per observation** | ~1,500–4,000 tokens | **~40–150 tokens** (snapshot) / **~10–30** (delta) |
| **UI read latency** | 200–800 ms (capture + encode + vision upload) | **5–30 ms** (DOM bridge / native `IUIAutomation` / `AXUIElement`) |
| **Core memory footprint** | 150–400 MB (Electron + Python) | **< 20 MB** (native Rust, `17.1 MB` live) |
| **Click precision** | Approximate (vision-guessed coordinates) | **100% exact** (DOM / Accessibility bounding boxes) |

---

## 2. Action Execution Pipeline

1. An AI client (external MCP CLI or Cluser's built-in prompt) requests UI context via `get_ui_tree(diff_only=true)` or `browser_extract`.
2. **Tiered Perception** picks the fastest, lowest-token channel available:
   - **Tier 1 (Web)**: `extensions/browser-bridge` reads interactive DOM elements over `ws://127.0.0.1:47891` in ~5–30 ms.
   - **Tier 2 (Native OS)**: `core/os-adapter` queries `IUIAutomation` (Windows) or `AXUIElement` via bounded BFS (macOS), strips decorative/hidden nodes, and assigns compact IDs (`1..N`).
   - **Tier 3 (Local OCR Fallback)**: `Windows.Media.Ocr` or `Apple Vision` extracts text/buttons locally for opaque canvas apps — still zero screenshots sent to the LLM.
3. `core/protocol` computes the **minimal delta** against the previous snapshot and serializes a compact text representation.
4. The AI responds with `click_element(id=12)` or `batch_actions([...])`.
5. The **Security & Permission Guard** validates the scope, blocks sensitive fields or destructive clicks, and prompts the user via `app/` when confirmation is required.
6. The engine sends `cursor_move(x, y, target_bounds)` to the transparent click-through Tauri overlay → the visible Bézier AI cursor glides to the target.
7. `core/os-adapter` performs the real input (`SendInput` on Windows, `CGEvent` on macOS), restores the user's physical mouse cursor, and returns the result + compact delta.

---

## 3. Adaptive 3-Tier Perception Routing

Instead of forcing one expensive mechanism across all applications, Cluser dynamically selects the cheapest, fastest channel:

| Priority | Channel | Typical Targets | Cost & Speed |
| :---: | :--- | :--- | :--- |
| **1. Optimal** | **Local DOM Bridge (MV3 Extension)** | Chrome, Comet, Edge, Brave, Arc (Wikipedia, YouTube, Amazon, GitHub, Google, web apps) | **~40–80 tokens · 5–30 ms** |
| **2. Standard** | **Native OS Accessibility Tree** | Desktop apps (Word, Apple Music, Spotify, Finder, Explorer, Calculator, VS Code, Discord) via Windows `IUIAutomation` / macOS `AXUIElement` | **~50–150 tokens · 10–45 ms** |
| **3. Fallback** | **On-Device Local OCR / Bounded Region** | Opaque canvas apps, custom UI toolkits (`Windows.Media.Ocr` / `Apple Vision`, bounded ≤ `640×640` px) | **Last resort · 0 cloud images** |

---

## 4. Dedicated Virtual Desktops & Transparency

- **Transparent Click-Through Overlay + Floating HUD**: Always shows where the AI is acting and provides 1-click **Pause / Stop** plus the global **`Ctrl+Alt+Esc`** kill switch.
- **Virtual Desktops (`manage_desktop`)**: Supports Windows virtual desktops and macOS Spaces so autonomous workflows can run cleanly without colliding with the user's primary workspace.
- **Background Daemon Mode (`--background`)**: When an external CLI (Claude Code, Cursor, Antigravity) connects to `noname-mcp-server`, Cluser wakes cleanly in the menu bar / System Tray without stealing window focus, while keeping the cursor overlay, HUD, and permission modals active.
