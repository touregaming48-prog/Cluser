---
id: discord
name: Discord
category: Communication
description: Envoyer des messages privés, envoyer de vraies images par copier-coller OS, changer de serveur/salon via Quick Switcher (Cmd/Ctrl+K).
keywords: discord, salon, serveur, dm, vocal, message privé, image, photo, envoie lui, envoyer une image
---
[EXT DISCORD]
1) `launch_app(name="Discord")` → `wait_ms(600)`.
2) Pour ouvrir un contact ou un salon sans chercher dans les listes : `press_hotkey(keys=["command", "k"])` (ou `["ctrl", "k"]` sur Windows) → `type_text("<nom du contact ou salon>", submit=true)` → `wait_ms(500)`.
3) Sinon utilise `get_ui_tree(filter="<nom>")` (l'OCR local détecte les pseudos et boutons avec leurs coordonnées exactes) puis `click_element(id)`.
4) Pour envoyer un message texte : `type_text(text="<message>", submit=true)`.
5) **Pour envoyer une VRAIE IMAGE sur Discord (ex: « envoie-lui une image de fusée SpaceX »)** :
   - `open_search(site="google_images", query="<sujet>")` → `wait_ms(1400)` → `browser_extract()` (liste `IMAGES` avec `[id]` copiables !).
   - Appelle `clipboard(action="copy_image", id=<img_id>)` (copie le vrai fichier image PNG dans le presse-papiers OS avec mouvement de curseur sur l'image !).
   - Reviens sur Discord : `launch_app(name="Discord")` → `wait_ms(500)`.
   - Colle l'image dans la discussion active : `clipboard(action="paste")` → `wait_ms(650)` (laisse Discord joindre la pièce jointe) → `press_hotkey(keys=["return"])` pour l'envoyer !
