# Instructions pour les agents IA (AGENTS.md)

Avant toute action dans ce dépôt :
1. **Lire [CONTEXT.md](CONTEXT.md)** en priorité pour récupérer l'historique récent, les décisions actées et l'état de chaque module.
2. **Lire le plan actif : [docs/RUN3-ROADMAP.md](docs/RUN3-ROADMAP.md)** (**Run 3** — Perception 3 Étages : DOM 5 ms + AX/UIA natif + OCR local On-Device 0 token image, File A = Elies/`core/`, File B = Drissa/`app/`). Les **Run 1** ([docs/ROADMAP-V1.md](docs/ROADMAP-V1.md)) et **Run 2** ([docs/RUN2-ROADMAP.md](docs/RUN2-ROADMAP.md)) sont terminés ✅.
3. **Respecter la frontière de contrat dans `protocol/`** (`mcp-tools.json`, `ui-tree.schema.json`, `ipc-events.ts`) : ne jamais modifier un schéma ou un outil MCP silencieusement sans mettre à jour les deux côtés (`core/` et `app/`) et le signaler dans la PR.
4. **Priorités techniques du projet :**
   - **Économie maximale de tokens** : ne jamais réintroduire de boucle de captures d'écran par défaut ; privilégier l'arbre d'accessibilité compact + diff (delta) + Browser Bridge DOM.
   - **Performance native** : garder `core/` en Rust léger et sans dépendances superflues.
   - **Windows en priorité**, tout en gardant le trait `OsAdapter` propre pour macOS.
   - **Sécurité** : toute action système sensible doit passer par la validation de permission utilisateur et respecter l'arrêt d'urgence.
5. **À la fin d'une tâche / avant un commit ou une PR :**
   - Cocher `[x]` la tâche terminée dans [docs/RUN2-ROADMAP.md](docs/RUN2-ROADMAP.md).
   - Mettre à jour le tableau **État actuel des modules** et ajouter une entrée courte en haut de **Historique des sessions** dans [CONTEXT.md](CONTEXT.md) pour que le collaborateur et son IA reprennent instantanément avec le bon contexte.
