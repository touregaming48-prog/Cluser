# Publishing `Cluser Browser Bridge` to the Chrome Web Store

Anyone (including an independent/individual developer — no company required) can publish on the Chrome Web Store with a standard Google account and a **one-time \$5 USD registration fee**. Once approved (~24–72 hours), users on **Chrome, Comet, Brave, Arc, Edge, and Opera** (macOS & Windows) can install the extension in **one click ("Add to Chrome")**.

---

## 1. Build the Uploadable `.zip` Package

From the repository root:

```bash
python3 -c "import shutil; shutil.make_archive('cluser-browser-bridge-v0.3.0', 'zip', 'extensions/browser-bridge')"
```

---

## 2. Create Your Developer Account & Upload

1. Go to **https://chrome.google.com/webstore/devconsole** and sign in with your Google account.
2. Pay the one-time **\$5 USD** Chrome Web Store developer registration fee and choose an **Individual (non-trader)** developer profile (since Cluser is free & open source).
3. Click **New Item** → upload `cluser-browser-bridge-v0.3.0.zip`.
4. Fill out the **Store Listing**:
   - **Name:** `Cluser Browser Bridge`
   - **Summary (≤ 132 chars):** `Ultra-fast 5ms local DOM bridge for Cluser desktop AI agent (97% fewer tokens, zero screenshot loops, 100% local).`
   - **Category:** `Productivity`
   - **Store Icon (`128×128`):** bundled (`extensions/browser-bridge/icons/icon128.png`)
   - **Small Promo Tile (`440×280`):** `docs/assets/cluser-cws-promo-440x280.png`
   - **Screenshot (`1280×800`):** take 1–2 clean screenshots showing the Cluser Bridge popup (`Connected · DOM 5 ms`) next to Cluser Desktop.
   - **Privacy Policy URL:** `https://github.com/touregaming48-prog/Cluser/blob/main/docs/PRIVACY-EXTENSION.md` *(make sure the GitHub repo is Public first!)*

---

## 3. Permission Justifications (Copy-Paste into *Privacy practices*)

- **Single purpose description:**
  > Connects the user's browser locally (`ws://127.0.0.1:47891`) to the open-source Cluser desktop app so user-initiated AI prompts can read structured page elements and interact with web pages without taking screenshots.
- **`activeTab`:** Read structured elements and click/type on the active tab when explicitly triggered by the user via Cluser.
- **`tabs`:** List open tabs, switch tabs, or navigate the active tab during a user-initiated Cluser workflow.
- **`scripting`:** Inject the local DOM extractor (`content.js`) into tabs that were already open before the extension was installed.
- **`alarms`:** Keep the local `127.0.0.1:47891` WebSocket connection alive under Manifest V3 service worker lifecycle rules.
- **`storage`:** Persist the user's local pause/resume toggle (`cluser_bridge_paused`) in `chrome.storage.local`.
- **Host permissions (`<all_urls>`):** Allow the user to run Cluser workflows on any website they choose while strictly blocking password fields and payment buttons locally.
- **Remote code:** **No** — 100% of the code is bundled locally in the extension package.
- **Data usage:** **We do NOT collect or use any user data.**

---

## 4. Enable 1-Click Install Inside Cluser Desktop

As soon as Google approves the listing, paste the published store URL (`https://chromewebstore.google.com/detail/...`) into `CHROME_WEB_STORE_URL` in `app/src/main.ts`. Every "Install Chrome Extension" button in Cluser (macOS & Windows) will automatically switch to 1-click Chrome Web Store installation.
