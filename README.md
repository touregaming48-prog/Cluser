<div align="center">
  <img src="docs/assets/cluser-logo.png" width="124" height="124" alt="Cluser" />
  <h1>Cluser</h1>
  <p><strong>Donnez à n'importe quelle IA (CLI MCP ou modèle local Ollama / Gemini / Claude / OpenAI) son propre bureau, un curseur visible fluide en arc et un contrôle rapide du PC — sans captures d'écran en boucle.</strong></p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-2563eb.svg" alt="License: MIT" /></a>
    <a href="#installation-rapide"><img src="https://img.shields.io/badge/Platform-Windows%20%7C%20macOS-334155.svg" alt="Platform: Windows | macOS" /></a>
    <a href="protocol/mcp-tools.json"><img src="https://img.shields.io/badge/Protocol-MCP-0d9488.svg" alt="Protocol: MCP" /></a>
    <a href="benchmarks/REPORT.md"><img src="https://img.shields.io/badge/Tokens%20Saved-97.5%25%20(40.5x)-16a34a.svg" alt="Tokens Saved: 97.5%" /></a>
  </p>
</div>

---

## Pourquoi Cluser ?

Les agents *Computer Use* classiques envoient une capture d'écran plein écran à chaque clic : c'est lent (~450 ms+ par étape) et très coûteux (~1 500 tokens par image).  
**Cluser** remplace cette boucle par une pile native **Rust + Tauri v2** à **perception 3 étages** :

1. **Perception 3 étages sans screenshot envoyé au LLM** : **Extension DOM 5 ms** (`extensions/browser-bridge`) → **Accessibilité native OS** (**Windows UIA** / **macOS AXUIElement**) + **mode Delta** → **OCR Local On-Device** (`Windows.Media.Ocr` / `Apple Vision`, 0 image envoyée au cloud).
2. **Curseur IA visible en direct (sans voler ta souris)** : mouvement fluide en **courbe de Bézier** (clic gauche, clic droit / menus contextuels, surbrillance de cible), restauration automatique de ta souris physique après chaque clic natif + **mini-barre flottante Pause/Stop**.
3. **Sécurité & Contrôle total** : mode **Supervisé** (popup *Autoriser 1× / Session / Refuser*), blocage natif des champs mots de passe/CB et boutons paiement/suppression, **arrêt d'urgence global `Ctrl+Alt+Esc`** (< 50 ms) avec retour sur votre bureau principal.
4. **Multi-IA, 100 % Local gratuit & Catalogue d'Extensions `.md`** : fonctionne avec **Ollama local (`qwen2.5:7b` — 0 € illimité)**, **Google Gemini**, **Anthropic Claude**, **OpenAI / Codex**, **DeepSeek**, **Mistral**, **OpenRouter**, tout **CLI MCP externe**, et des packs d'apps légers (`skills/*.md` : Discord, Spotify, Apple Music, Notion, Figma, VS Code, Obsidian…).
5. **Bureau dédié isolé** : création et gestion de bureaux virtuels Windows et macOS Spaces (`manage_desktop`).

---

## Benchmarks réels (Windows 11 · binaire `0,89 Mo` LTO/strip)

Mesures reproductibles via `node benchmarks/bench.mjs` ([voir le rapport complet](benchmarks/REPORT.md)) :

| Scénario | Tokens Cluser | Baseline Screenshots | Économie | Latence médiane |
| :--- | :---: | :---: | :---: | :---: |
| **5 actions groupées (`batch_actions` + delta)** | **93** | 7 500 | **−98,8 %** | **11,25 ms** |
| **Navigation Web filtrée (`filter` / DOM 5 ms)** | **41** | 3 000 | **−98,6 %** | **0,32 ms** |
| **Multi-Fenêtres & Multi-Écrans (`window_id`)** | **60** | 3 000 | **−98,0 %** | **0,43 ms** |
| **Bureau IA Isolé (`manage_desktop`)** | **116** | 6 000 | **−98,1 %** | **0,61 ms** |
| **Total 5 scénarios combinés (16 étapes)** | **593** | **24 000** | **−97,5 % (40,5×)** | **12,97 ms** |

- **Empreinte RAM** : **`17,1 Mo`** en natif live (`7,6 Mo` en mode mock)
- **Taille du serveur MCP release** : **`0,91 Mo`** (`noname-mcp-server.exe`, OCR local inclus)

---

## Installation rapide

### Option A — Utilisateur (Installateur prêt à l'emploi, 0 code)

1. Télécharge l'installateur depuis [**GitHub Releases**](../../releases) :
   - **Windows** : `.msi` ou `.exe` (inclut l'app + le sidecar MCP + l'extension `browser-bridge`) — *si Windows SmartScreen affiche un avertissement d'app open source non signée au premier lancement, clique sur **Informations complémentaires → Exécuter quand même**.*
   - **macOS** : `.dmg` (inclut l'app + le helper natif `noname-macos-perception` + `browser-bridge`) — *si macOS affiche un avertissement d'app open source non notarisée au premier lancement, exécute `xattr -cr /Applications/Cluser.app` puis ouvre l'app.*
2. Lance **Cluser** et suis le guide de bienvenue (30 s).
3. Choisis ton moteur IA dans **Paramètres → Modèles & API** :
   - **Gratuit & 100 % local (recommandé pour tester sans limite) :** installe [Ollama](https://ollama.com) puis lance `ollama pull qwen2.5:7b` → choisis **Ollama (Local)** dans l'app.
   - **Ou colle une clé API** (stockée uniquement en local sur ton PC) : Google Gemini, Anthropic Claude, OpenAI, DeepSeek, Mistral ou OpenRouter.
   - **Ou connecte ton CLI terminal** dans **Paramètres → CLI** (copier-coller en 1 clic pour Claude Code / Gemini CLI / Codex CLI + bouton **`Diagnostic --doctor`**).

### Option B — Développeur / Contributeur (1 seule commande)

**Prérequis :** [Rust (stable)](https://rustup.rs) + [Node.js 20+](https://nodejs.org) *(+ MSVC Build Tools sur Windows ou `xcode-select --install` sur macOS)*.

```bash
git clone https://github.com/touregaming48-prog/Cluser.git
cd Cluser
```

- **macOS :**
  ```bash
  ./scripts/dev.sh
  ```
- **Windows (PowerShell) :**
  ```powershell
  .\scripts\dev.ps1
  ```

Le script vérifie Rust/Node, compile `noname-mcp-server`, lance `--doctor`, installe `app/node_modules` si besoin et démarre l'application !

---

## Activer l'extension navigateur (DOM 5 ms — 10 secondes)

Compatible **Chrome, Comet, Edge, Brave, Arc** (Windows & macOS) :

1. Dans **Cluser**, ouvre l'onglet **Extensions** (ou **Bureau IA**) et clique sur **Ouvrir le dossier** sur la carte *Browser Bridge*.
2. Dans ton navigateur, ouvre `chrome://extensions` (ou `edge://extensions` / `comet://extensions`) et active **Mode développeur** en haut à droite.
3. **Glisse-dépose** le dossier `browser-bridge` dans la fenêtre des extensions (ou clique *Charger l'extension non empaquetée*).
4. Le voyant passe au vert (**`Connectée · DOM 5 ms`**) dans **Bureau IA** — l'IA lit maintenant Wikipédia, YouTube, Amazon et GitHub en ~10–30 ms sans aucune capture d'écran !

---

## Architecture

```mermaid
flowchart LR
    CLI["CLI IA / Prompt Intégré"] <--> MCP["core/mcp-server (Rust · 0.91 Mo)"]
    MCP <--> PERM["Gardien Sécurité & Permissions"]
    PERM <--> OS["core/os-adapter (Win UIA / macOS AX)"]
    OS --> INPUT["Souris en arc, Clavier & Bureau dédié"]
    MCP <-->|ws://127.0.0.1:47890| APP["app/ (Tauri v2 : UI, Overlay Curseur, HUD)"]
    EXT["extensions/browser-bridge (DOM 5 ms)"] <-->|ws://127.0.0.1:47891| APP
```

```text
Cluser/
├── protocol/              # Contrat partagé (9 outils MCP, schéma arbre UI, événements IPC)
├── core/                  # Workspace Rust (protocol, os-adapter Win/Mac/OCR, mcp-server)
├── app/                   # App Desktop Tauri v2 (UI, Overlay Curseur Bézier, HUD Pause/Stop)
├── skills/                # Extensions de compatibilité d'apps en Markdown (~1 Ko chacune)
├── extensions/
│   └── browser-bridge/    # Extension Manifest V3 (DOM 5 ms, extraction structurée, onglets, média)
├── benchmarks/            # Suite de benchmarks reproductibles + rapport Markdown
├── scripts/               # Scripts 1-commande (dev.sh / dev.ps1)
├── docs/                  # Architecture, guide contributeur adapter Linux, assets, roadmaps
├── SECURITY.md            # Modèle de menace & politique de sécurité
└── CONTRIBUTING.md        # Guide pas-à-pas pour contribuer
```

---

## Documentation & Contribution

- **[CONTRIBUTING.md](CONTRIBUTING.md)** : tutoriel complet d'installation dev, commandes de tests et workflow PR.
- **[docs/ADAPTER-GUIDE.md](docs/ADAPTER-GUIDE.md)** : comment ajouter un nouvel OS (ex. **Linux AT-SPI2**) dans `core/os-adapter`.
- **[SECURITY.md](SECURITY.md)** : politique fail-closed, blocage secrets/paiements, arrêt d'urgence `Ctrl+Alt+Esc`.
- **[benchmarks/REPORT.md](benchmarks/REPORT.md)** : méthodologie et résultats détaillés.
- **[CONTEXT.md](CONTEXT.md)** & **[AGENTS.md](AGENTS.md)** : mémoire partagée pour travailler à plusieurs avec des agents IA.

## Licence

Distribué sous licence [MIT](LICENSE).
