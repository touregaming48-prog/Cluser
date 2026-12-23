---
id: notion
name: Notion
category: Productivité
description: Recherche rapide (Cmd/Ctrl+P), création de page et prise de notes dans Notion.
keywords: notion, page notion, base de données notion
---
1) Ouvre Notion avec `launch_app(name="Notion")` puis `wait_ms(600)`.
2) Pour ouvrir une page existante : `press_hotkey(keys=["command", "p"])` (ou `["Ctrl", "P"]` sur Windows) → `wait_ms(250)` → `type_text("<nom>", submit=true)`.
3) Pour créer une nouvelle page : `press_hotkey(keys=["command", "n"])` (ou `["Ctrl", "N"]` sur Windows) puis `type_text("<titre>", submit=true)`.
