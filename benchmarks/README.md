# Benchmarks — NoNameProject (`benchmarks/`)

Suite reproductible et sans dépendance externe permettant de mesurer les gains réels de `noname-mcp-server` (latence, tokens, RAM, taille du binaire) sur **Windows** et **macOS**.

## Lancer les benchmarks

```bash
# Complet (build release + 5 scénarios standards + mesures OS natives en lecture seule)
node benchmarks/bench.mjs

# Windows PowerShell (recharge automatiquement Path pour cargo/node)
.\benchmarks\run.ps1
```

### Options utiles

| Flag | Effet |
| :--- | :--- |
| `--skip-build` | Réutilise `target/release/noname-mcp-server` déjà compilé |
| `--skip-live` | Exécute uniquement les 5 scénarios `--mock` (CI headless) |
| `--iterations <N>` | Nombre d'itérations par scénario pour la médiane (défaut : `5`) |

## Fichiers générés

- **[`REPORT.md`](REPORT.md)** : rapport Markdown prêt à publier dans le `README.md`.
- **[`results.json`](results.json)** : données brutes structurées pour suivre l'évolution d'une version à l'autre.
