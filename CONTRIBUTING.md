# Contribuer à NoNameProject

Merci de vouloir contribuer ! Ce guide permet à n'importe quel développeur (Windows ou macOS) de lancer le projet, exécuter tous les tests et proposer une Pull Request propre en **moins de 5 minutes**.

---

## 1. Prérequis

| Outil | Version | Installation |
| :--- | :--- | :--- |
| **Rust** (`cargo`, `rustc`) | Stable | https://rustup.rs |
| **Node.js** (`node`, `npm`) | 20+ | https://nodejs.org |
| **Windows** | Win 10/11 | Visual Studio Build Tools (*Développement Desktop en C++*) + WebView2 (préinstallé Win 11) |
| **macOS** | macOS 13+ | `xcode-select --install` + autoriser **Accessibilité** dans *Réglages Système → Confidentialité et sécurité → Accessibilité* |
| **Ollama** *(optionnel)* | Dernière | https://ollama.com puis `ollama pull qwen2.5:7b` pour tester le Prompt sans clé API |

---

## 2. Démarrage en 1 commande

```bash
git clone https://github.com/touregaming48-prog/NoNameProject.git
cd NoNameProject
```

- **Sur macOS :**
  ```bash
  ./scripts/dev.sh
  ```
- **Sur Windows (PowerShell) :**
  ```powershell
  .\scripts\dev.ps1
  ```

### Installation de l'extension navigateur (optionnel, recommandé)
1. Une fois l'app lancée, va dans **Bureau IA** et clique **Ouvrir le dossier** sur la ligne *Extension Navigateur*.
2. Ouvre `chrome://extensions` (ou `edge://extensions` / `comet://extensions`) → active **Mode développeur**.
3. **Glisse-dépose** le dossier `browser-bridge` dans la fenêtre → le badge passe au vert (`Connectée · DOM 5 ms`).

---

## 3. Architecture & Répartition des dossiers (zéro conflit)

| Zone | Contenu | Stack |
| :--- | :--- | :--- |
| `core/` | Moteur OS (`protocol`, `os-adapter` Windows/macOS/Mock, `mcp-server` stdio + `--doctor`) | Rust |
| `app/` | Interface Desktop (Prompt Multi-IA, Bureau IA, Paramètres, Overlay Curseur Bézier, HUD Pause/Stop) | Tauri v2 + TypeScript + Vite |
| `extensions/browser-bridge/` | Extension Manifest V3 (DOM 5 ms, `browser_extract`, gestion d'onglets, garde-fous sécurité) | JS (Manifest V3) |
| `protocol/` | Contrat partagé (`mcp-tools.json`, `ui-tree.schema.json`, `ipc-events.ts`) | JSON Schema / TS |
| `benchmarks/` | Suite de benchmarks latence / tokens / RAM | Node.js |

> **Envie d'ajouter Linux (AT-SPI2) ?** Lis le guide pas-à-pas dédié dans **[docs/ADAPTER-GUIDE.md](docs/ADAPTER-GUIDE.md)** !

---

## 4. Commandes de vérification (à lancer avant toute PR)

```bash
# 1. Tests & formatage du moteur Rust (core/)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Build frontend + tests Rust de l'app desktop (app/)
cd app && npm run build
cd src-tauri && cargo test

# 3. Diagnostic complet du serveur MCP
cargo run -p noname-mcp-server -- --doctor

# 4. Vérifier la syntaxe de l'extension navigateur & des schémas JSON
node --check extensions/browser-bridge/background.js
node --check extensions/browser-bridge/content.js
python3 -m json.tool protocol/mcp-tools.json > /dev/null
```

---

## 5. Workflow Git, PR & Contexte IA partagé

1. **Lire [AGENTS.md](AGENTS.md) et [CONTEXT.md](CONTEXT.md)** avant de coder (surtout si tu utilises un agent IA : Antigravity, Claude Code, Codex, Cursor, Gemini CLI).
2. Créer une branche dédiée depuis `main` :
   ```bash
   git checkout main && git pull origin main
   git checkout -b feat/ma-fonctionnalite
   ```
3. Utiliser des commits clairs (*Conventional Commits*) :
   - `feat(core): ...`, `feat(app): ...`, `feat(browser): ...`, `fix(...): ...`, `docs(...): ...`
4. Ne jamais modifier un contrat dans `protocol/` sans synchroniser `core/` et `app/` (et le préciser dans la PR).
5. **Respecter les règles de sécurité** décrites dans [SECURITY.md](SECURITY.md) (jamais de secrets/clés API commités, blocage des champs mots de passe/CB, arrêt d'urgence `Ctrl+Alt+Esc` respecté).
6. Ouvrir une **Pull Request** sur GitHub et vérifier que tous les checks CI (**Windows + macOS**) passent au vert.
