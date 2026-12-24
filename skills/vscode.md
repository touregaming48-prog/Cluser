---
id: vscode
name: VS Code
category: Développement
description: Ouvrir fichiers (Cmd/Ctrl+P), palette de commandes (Cmd/Ctrl+Shift+P) et terminal intégré.
keywords: vscode, vs code, visual studio code, éditeur, editeur, fichier code
---
[EXT VS CODE] 1) `launch_app(name="Visual Studio Code")` → `wait_ms(600)`.
2) Ouvrir un fichier par son nom : `press_hotkey(keys=["command", "p"])` (ou `["ctrl", "p"]`) → `type_text("<fichier>", submit=true)`.
3) Exécuter une commande : `press_hotkey(keys=["command", "shift", "p"])` → `type_text("<commande>", submit=true)`.
4) Ouvrir/basculer le terminal intégré : `press_hotkey(keys=["ctrl", "`"])`.
