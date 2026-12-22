# NoNameProject

> **Donnez à n'importe quel CLI d'IA son propre bureau, un curseur visible en direct et un contrôle rapide du PC — sans captures d'écran en boucle.**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%20(priority)%20%7C%20macOS-slate.svg)](#plateformes)
[![Protocol](https://img.shields.io/badge/Protocol-MCP-0d9488.svg)](protocol/mcp-tools.json)

## Pourquoi ce projet ?

Les agents *Computer Use* classiques prennent un screenshot à chaque clic : c'est lent et très coûteux en tokens.  
**NoNameProject** remplace cette boucle par :

1. **Perception structurée ultra-légère** : lecture native de l'arbre d'accessibilité (**Windows UI Automation** en priorité, puis **macOS AXUIElement**) converti en texte ultra-compact (`~50–150 tokens` au lieu de `1 500+`).
2. **Mode Delta (Diff)** : après une action, seuls les changements (`+`, `-`, `~`) sont envoyés au CLI d'IA (`~10–30 tokens`).
3. **Curseur IA visible en direct** : l'IA renvoie un ID (`click(12)`), l'app calcule les coordonnées localement (0 token vision) et anime un curseur virtuel dédié à l'écran.
4. **Permissions explicites & arrêt d'urgence** : l'IA demande les accès avant d'agir et peut être stoppée instantanément (`Ctrl+Alt+Esc`).
5. **Protocole MCP standard** : compatible avec **Claude Code**, **Gemini CLI**, **Codex CLI**, `agy`, etc.

---

## Architecture

```mermaid
flowchart LR
    CLI["CLI IA (Terminal)"] <--> MCP["core/mcp-server (Rust)"]
    MCP <--> PERM["Gardien Permissions & Secu"]
    PERM <--> OS["core/os-adapter (Win UIA / macOS AX)"]
    OS --> INPUT["Souris, Clavier & Bureau dedie"]
    OS <--> APP["app/ (Tauri v2 : Dashboard + Curseur visible)"]
    USER["Utilisateur"] <--> APP
```

Plus de détails dans [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) et le cahier des charges [docs/cahier-des-charges.pdf](docs/cahier-des-charges.pdf).

---

## Structure du dépôt

```text
NoNameProject/
├── protocol/              # Contrat partagé (schémas MCP, arbre UI, événements IPC)
├── core/                  # Workspace Rust (moteur natif ultra-léger)
│   ├── protocol/          # Types Rust + formateur compact + moteur de diff (delta)
│   ├── os-adapter/        # Trait OsAdapter + implémentations Windows / macOS / Mock
│   └── mcp-server/        # Serveur MCP stdio JSON-RPC 2.0
├── app/                   # App Desktop Tauri v2 (Dashboard + Curseur Overlay + Permissions)
├── docs/                  # Architecture & cahier des charges PDF
└── .github/workflows/     # CI Windows & macOS
```

---

## Prérequis

- **Rust** (stable) : https://rustup.rs (`cargo`, `rustc`)
- **Node.js 20+** : https://nodejs.org
- **Windows** (prioritaire) : MSVC Build Tools + WebView2 (préinstallé sur Windows 11)
- **macOS** : Xcode Command Line Tools (`xcode-select --install`)

## Démarrage rapide

```bash
# 1. Cloner le dépôt
git clone git@github.com:touregaming48-prog/NoNameProject.git
cd NoNameProject

# 2. Lancer les tests du moteur Rust (fonctionne partout grâce à l'adaptateur Mock)
cargo test

# 3. Lancer le serveur MCP en mode mock (test local sans toucher au système)
cargo run -p noname-mcp-server -- --mock
```

## Organisation à deux & Contexte IA partagé

- **[docs/ROADMAP-V1.md](docs/ROADMAP-V1.md)** : plan d'exécution étape par étape en **2 files parallèles** (File A `core/` + File B `app/`) avec points de synchro & merge jusqu'à la V1.
- **[CONTEXT.md](CONTEXT.md)** : mémoire commune et journal chronologique des sessions (mis à jour à chaque PR pour que vos IA respectives aient toujours le même contexte).
- **[AGENTS.md](AGENTS.md)** / **[CLAUDE.md](CLAUDE.md)** : règles automatiques lues par les assistants IA (Antigravity, Codex, Claude Code, Cursor, Gemini CLI).
- **[CONTRIBUTING.md](CONTRIBUTING.md)** : répartition des pôles (**Dev 1 : `core/`**, **Dev 2 : `app/`**, contrat commun dans **`protocol/`**) et workflow Git/PR.

## Licence

Distribué sous licence [MIT](LICENSE).
