# Publier `Cluser Browser Bridge` sur le Chrome Web Store

Une fois publiée (validation Google en ~24–72 h, frais unique de **5 $** à vie pour créer un compte développeur), l'extension s'installe en **1 seul clic (« Ajouter à Chrome »)** sur **Google Chrome, Comet, Brave, Arc, Edge et Opera** (macOS & Windows).

---

## 1. Générer le `.zip` prêt à uploader

Depuis la racine du projet :

```bash
python3 -c "import shutil; shutil.make_archive('cluser-browser-bridge-v0.3.0', 'zip', 'extensions/browser-bridge')"
```

---

## 2. Remplir la fiche sur Chrome Web Store Developer Dashboard

1. Va sur **https://chrome.google.com/webstore/devconsole**
2. Clique **New Item** → téléverse `cluser-browser-bridge-v0.3.0.zip`.
3. **Store Listing :**
   - **Nom :** `Cluser Browser Bridge`
   - **Résumé (≤ 132 car.) :** `Ultra-fast 5ms local DOM bridge for Cluser desktop AI agent (97% fewer tokens, no screenshot loops, 100% local).`
   - **Catégorie :** `Productivity` (Productivité)
   - **Icône Store (`128×128`) :** déjà incluse (`extensions/browser-bridge/icons/icon128.png`)
   - **Small Promo Tile (`440×280`) :** `docs/assets/cluser-cws-promo-440x280.png`
   - **URL Politique de confidentialité :** `https://github.com/touregaming48-prog/Cluser/blob/main/docs/PRIVACY-EXTENSION.md` *(une fois le dépôt passé en Public)*

---

## 3. Justifications des permissions (copier-coller dans l'onglet *Privacy practices*)

- **Single purpose description :**
  > Connects the user's browser locally (`ws://127.0.0.1:47891`) to the open-source Cluser desktop app so user-initiated AI prompts can read structured page elements and interact with web pages without taking screenshots.
- **`activeTab` :** Read structured elements and click/type on the active tab when explicitly triggered by the user via Cluser.
- **`tabs` :** List open tabs, switch tabs, or navigate the active tab during a user-initiated Cluser workflow.
- **`scripting` :** Inject the local DOM extractor (`content.js`) into tabs that were already open before the extension was installed.
- **`alarms` :** Keep the local `127.0.0.1:47891` WebSocket connection alive under Manifest V3 service worker lifecycle rules.
- **`storage` :** Persist the user's local pause/resume toggle (`cluser_bridge_paused`) in `chrome.storage.local`.
- **Host permissions (`<all_urls>`) :** Allow the user to run Cluser workflows on any website they choose while strictly blocking password fields and payment buttons locally.
- **Remote code :** **No** — 100 % of the code is bundled locally in the extension package.
- **Data usage :** **We do NOT collect or use any user data.**

---

## 4. Activer le bouton 1-clic dans l'app Cluser

Dès que Google valide l'extension, copie son URL officielle (`https://chromewebstore.google.com/detail/...`) dans la constante `CHROME_WEB_STORE_URL` de `app/src/main.ts` — tous les boutons « Installer l'extension Chrome » de Cluser (macOS & Windows) ouvriront directement la fiche 1-clic !
