# Extensions de compatibilité applicative (`skills/`)

Ce dossier contient les extensions légères (`.md`, ~300 octets chacune) qui apprennent à **NoNameProject** les meilleurs raccourcis et réflexes pour des applications précises (Spotify, Notion, Figma, Blender…).

- **Coût = 0 token** tant que l'utilisateur ne mentionne pas l'application.
- Chargées automatiquement par l'app (visibles et activables/désactivables dans **Paramètres → Extensions**).
- Les utilisateurs peuvent aussi créer leurs propres extensions dans `~/.nonameproject/skills/` ou directement depuis l'interface **Paramètres → Extensions → + Créer une extension**.

## Format d'un fichier `skills/<app>.md`

```markdown
---
id: mon-app
name: Mon App
category: Productivité
description: Raccourcis rapides pour Mon App.
keywords: mon app, monapp
---
1) Ouvre Mon App avec `launch_app(name="Mon App")`.
2) Utilise `press_hotkey(keys=["command", "k"])` (ou `Ctrl+K` sur Windows) pour la recherche rapide.
```
