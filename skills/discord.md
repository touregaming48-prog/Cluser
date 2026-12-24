---
id: discord
name: Discord
category: Communication
description: Envoyer des messages privés, changer de serveur/salon via Quick Switcher (Cmd/Ctrl+K) et OCR local.
keywords: discord, salon, serveur, dm, vocal, message privé
---
[EXT DISCORD] 1) `launch_app(name="Discord")` → `wait_ms(600)`.
2) Pour ouvrir un contact ou un salon sans chercher dans les listes : `press_hotkey(keys=["command", "k"])` (ou `["ctrl", "k"]` sur Windows) → `type_text("<nom du contact ou salon>", submit=true)` → `wait_ms(500)`.
3) Sinon utilise `get_ui_tree(filter="<nom>")` (l'OCR local détecte les pseudos et boutons avec leurs coordonnées exactes) puis `click_element(id)`.
4) Pour envoyer un message : `type_text(text="<message>", submit=true)`.
