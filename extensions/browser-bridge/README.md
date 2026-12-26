# Cluser Browser Bridge (`v0.3.0`)

Ultra-lightweight Manifest V3 extension that connects **Chrome, Comet, Edge, Brave, or Arc** to your local **Cluser** desktop app over `ws://127.0.0.1:47891`.

- **5–30 ms DOM reading** (vs. 3–7 s via OS accessibility) — **zero screenshots**.
- **Structured page extraction (`browser_extract`, ~40–80 tokens)** for Wikipedia, Amazon, YouTube, GitHub, and Google (including product variants and Add-to-Cart buttons).
- **Tab & media control** (`list_tabs`, `switch_tab`, `history`, YouTube playback/seek) without opening duplicate tabs.
- **Hard-coded local safety guards**: blocks clicks on checkout, 1-click buy, place order, account deletion, and blocks typing into password, 2FA/OTP, or credit-card fields.

## 10-Second Setup

1. Open **Extensions** (or **AI Desktop**) inside **Cluser** and click **Select folder** on the *Browser Bridge* card.
2. Open `chrome://extensions` (or `comet://extensions` / `edge://extensions`) and enable **Developer mode** (top right).
3. **Drag and drop** the `browser-bridge` folder onto the page (or click *Load unpacked*).

The badge turns green (**`Connected · DOM 5 ms`**) automatically.

> **Updating after `git pull`:** open `chrome://extensions` and click the **↻ Reload** button on the *Cluser Browser Bridge* card.
