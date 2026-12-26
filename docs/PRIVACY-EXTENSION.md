# Privacy Policy — Cluser Browser Bridge

*Last updated: December 26, 2026*

**Cluser Browser Bridge** is an open-source (MIT-licensed) browser extension designed to run **exclusively locally** alongside the **Cluser** desktop application.

## Data Collection
- **We do not collect, transmit, store, sell, or share any personal data with any external server.**
- Zero telemetry, zero analytics, zero advertising trackers, and zero remote code execution.

## How It Works Locally
- The extension communicates strictly over a loopback WebSocket on your own device (`ws://127.0.0.1:47891`).
- DOM extraction (`content.js`) runs only when explicitly triggered by your local Cluser desktop app (or when you click **Test DOM Read** in the extension popup).
- Sensitive fields (passwords, credit cards, CVV, 2FA/OTP codes) and critical payment/deletion buttons are blocked locally inside the extension.
- The local pause state (`cluser_bridge_paused`) is stored exclusively in `chrome.storage.local` on your device and never leaves your browser.

## Source Code & Contact
The complete, auditable source code is publicly available at:  
https://github.com/touregaming48-prog/Cluser/tree/main/extensions/browser-bridge
