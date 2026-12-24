---
id: obsidian
name: Obsidian
category: Productivité
description: Ouvrir et créer des notes via Quick Switcher (Cmd/Ctrl+O) et palette de commandes.
keywords: obsidian, coffre, vault, markdown, note obsidian
---
[EXT OBSIDIAN] 1) `launch_app(name="Obsidian")` → `wait_ms(600)`.
2) Ouvrir une note existante ou en créer une : `press_hotkey(keys=["command", "o"])` (ou `["ctrl", "o"]`) → `type_text("<titre de la note>", submit=true)`.
3) Nouvelle note rapide : `press_hotkey(keys=["command", "n"])` → `type_text("<titre>", submit=true)` → `type_text("<contenu>")`.
