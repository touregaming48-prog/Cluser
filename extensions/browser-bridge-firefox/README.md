# Cluser Browser Bridge for Firefox (`v0.3.0`)

Ultra-lightweight Manifest V3 extension that connects **Firefox (109+)** to your local **Cluser** desktop app over `ws://127.0.0.1:47891`.

- **5–30 ms DOM reading** (vs. 3–7 s via OS accessibility) — **zero screenshots**.
- **Structured page extraction (`browser_extract`, ~40–80 tokens)** for Wikipedia, Amazon, YouTube, GitHub, and Google (including product variants and Add-to-Cart buttons).
- **Tab & media control** (`list_tabs`, `switch_tab`, `history`, YouTube playback/seek) without opening duplicate tabs.
- **Hard-coded local safety guards**: blocks clicks on checkout, 1-click buy, place order, account deletion, and blocks typing into password, 2FA/OTP, or credit-card fields.
- **Local WebSocket origin guard**: Cluser rejects arbitrary web origins with HTTP 403 and accepts only extension origins (`moz-extension://`, `chrome-extension://`, `safari-web-extension://`).

## 10-Second Setup (Firefox 109+)

1. Open `about:debugging#/runtime/this-firefox` in Firefox.
2. Click **Load Temporary Add-on…** (or *Charger un module complémentaire temporaire…*).
3. Select `extensions/browser-bridge-firefox/manifest.json`.

The toolbar badge turns green (**`ON`**) automatically when Cluser is running.

> **Updating after `git pull`:** return to `about:debugging#/runtime/this-firefox` and click **Reload** next to *Cluser Browser Bridge (Firefox)*.
