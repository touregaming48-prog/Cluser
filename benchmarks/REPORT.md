# Rapport de Benchmarks — NoNameProject (`noname-mcp-server`)

> Généré automatiquement par `node benchmarks/bench.mjs` le **2026-12-23T11:56:37.433Z**.

## Environnement & Empreinte

| Paramètre | Valeur |
| :--- | :--- |
| OS / Arch | `win32 10.0.26300 (x64)` |
| CPU | 11th Gen Intel(R) Core(TM) i7-11370H @ 3.30GHz (8 cœurs) |
| Node.js / Rust | `v26.15.1` · `rustc 1.100.1 (20ddd0171 2026-11-25)` |
| Itérations (médiane) | 5 |
| Taille binaire release | **0.93 Mo** (`noname-mcp-server.exe`) |
| RAM serveur (`--mock`) | **7.6 Mo** |
| RAM serveur (natif live) | **17.11 Mo** |
| Init JSON-RPC (médiane) | **7.36 ms** |

## 1. Comparatif 5 Scénarios Standards (vs Screenshots plein écran)

> Baseline vision plein écran : **1 500 tokens / frame** et **~450 ms / étape** (capture + encodage + transport vision).

| ID | Scénario | Frames | Tokens MCP | Baseline Vision | Économie | Latence médiane | Note |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| **S1** | Bloc-notes : 5 actions groupées (`batch_actions` + delta) | 5 | **93** | 7500 | **−98.8 %** | **11.25 ms** | Inclut 10 ms de wait_ms réel |
| **S2** | Navigation Web filtrée (`filter` + delta) | 2 | **41** | 3000 | **−98.6 %** | **0.32 ms** | Ref Browser Bridge v2 : ~80 tok / ~5 ms |
| **S3** | Multi-Fenêtres & Multi-Écrans (`list_windows` + `window_id`) | 2 | **60** | 3000 | **−98.0 %** | **0.43 ms** | Fenêtre arrière-plan à x=-1280 sans vol de focus |
| **S4** | Bureau IA Isolé (`manage_desktop` + suivi PIDs) | 4 | **116** | 6000 | **−98.1 %** | **0.61 ms** | Cycle create → launch → list → close |
| **S5** | Fallback Zone Ciblée & Delta (`get_region_screenshot`) | 3 | **283** | 4500 | **−93.7 %** | **0.36 ms** | Zone bornée (≤640×640, ~250 tok fallback) |
| **Total** | **5 scénarios combinés** | **16** | **593** | **24000** | **−97.5 %** | **12.97 ms** | **40.5× moins de tokens** |

## 2. Mesures OS Natives Réelles (sans `--mock`)

| Mesure native (lecture seule) | Statut | Latence | Coût / Taille |
| :--- | :---: | :---: | :---: |
| `list_windows` (7 fenêtres) | ✅ | **0.68 ms** | 91 tok |
| `get_ui_tree` (cold) | ✅ | **98.98 ms** | 727 tok |
| `get_ui_tree` (warm) | ✅ | **59.47 ms** | 727 tok |
| `get_ui_tree` (delta) | ✅ | **56.14 ms** | 14 tok |
| `get_region_screenshot` (64×64) | ✅ | **7.75 ms** | 16.1 Ko (~250 tok) |
| RAM réelle du processus (`WorkingSet`) | ✅ | — | **17.11 Mo** |

## 3. Références Complémentaires (A9 & B9)

| Optimisation | Avant | Après | Gain |
| :--- | :---: | :---: | :---: |
| **A9 — Explorateur Windows** | 1 479 tok | 686 tok | **−53,6 %** |
| **A9 — Google Chrome (UIA)** | 830 tok | 423 tok | **−49,0 %** |
| **A9 — VS Code (Electron)** | 1 103 tok | 553 tok | **−49,9 %** |
| **B9 — Browser Bridge v2 (DOM JSON)** | ~1 500 tok (screenshot) | ~80 tok (~5 ms) | **−94,7 %** |

## Reproduire ce benchmark

```bash
node benchmarks/bench.mjs                 # build release + 5 scénarios + mesures OS réelles
node benchmarks/bench.mjs --skip-build    # réutilise target/release/noname-mcp-server
node benchmarks/bench.mjs --skip-live     # CI headless sans bureau interactif
node benchmarks/bench.mjs --iterations 10 # affine la médiane
```
