# Contribuer à NoNameProject

## Répartition à deux (zéro conflit)

- **Pôle 1 (`core/`)** : Moteur OS (Windows UI Automation prioritaire, puis macOS AXUIElement), calcul de diff/delta, actions souris/clavier, bureau dédié et serveur MCP.
- **Pôle 2 (`app/`)** : Interface Desktop Tauri v2, fenêtre transparente d'overlay pour le curseur IA visible, système de permissions / consentement, arrêt d'urgence (`Ctrl+Alt+Esc`) et génération de config MCP pour les CLI.
- **Contrat commun (`protocol/`)** : Toute modification d'outil MCP, du format d'arbre UI ou des événements IPC se valide à deux via une Pull Request dédiée avant implémentation.

## Workflow Git

1. Ne jamais pousser directement sur `main` une fois la base en place.
2. Créer une branche courte par tâche :
   - `feat/windows-uia-tree`
   - `feat/cursor-overlay`
   - `feat/permissions-modal`
   - `fix/delta-diff-ordering`
3. Utiliser des commits clairs (Conventional Commits) :
   - `feat(core): add Windows UI Automation node filter`
   - `feat(app): animate AI cursor click halo`
   - `docs(protocol): update batch_actions schema`
4. Ouvrir une **Pull Request** sur GitHub et demander la relecture rapide de l'autre membre avant de merger.
5. Vérifier que la CI (`cargo test` + validation des schémas) passe au vert.
