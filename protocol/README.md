# Contrat partagé (`protocol/`)

Ce dossier est la **source de vérité** entre le moteur natif (`core/`) et l'application desktop (`app/`).

## Contenu

- `mcp-tools.json` : définition des 8 outils MCP exposés aux CLI d'IA (`get_ui_tree`, `click_element`, `type_text`, `press_hotkey`, `scroll_element`, `batch_actions`, `launch_app`, `manage_desktop`).
- `ui-tree.schema.json` : structure interne de l'arbre UI et du diff (delta).
- `ipc-events.ts` : types TypeScript des événements temps réel échangés entre `core/` et `app/` (curseur visible, demandes de permissions, arrêt d'urgence, statistiques de tokens).

## Format texte ultra-compact envoyé au LLM

Pour minimiser drastiquement le nombre de tokens, le serveur MCP sérialise l'arbre UI dans ce format court plutôt qu'en JSON verbeux :

```text
WIN "Notepad - sans titre" [1280x720]
[1] menu "Fichier"
[2] menu "Édition"
[3] edit "Éditeur de texte" val=""
[4] btn "Enregistrer"
```

En mode **diff (delta)** après une action, seules les lignes modifiées sont renvoyées :

```text
DELTA WIN "Notepad - sans titre"
~ [3] edit "Éditeur de texte" val="Bonjour !"
+ [5] dialog "Enregistrer sous"
+ [6] btn "Enregistrer"
```
