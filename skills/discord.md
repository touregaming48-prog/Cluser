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
5) **Pour envoyer une VRAIE IMAGE sur Discord (ex: « envoie-lui une image de fusée SpaceX »)** — exécute TOUT le parcours visible jusqu'à l'envoi final (ne t'arrête jamais au presse-papiers !) :
   - `open_search(site="google_images", query="<sujet>")` → `wait_ms(1400)` → `browser_extract()` (liste `IMAGES` avec `[id]` cliquables).
   - Appelle `clipboard(action="copy_image", id=<img_id>)` : le curseur 120 FPS glisse sur la photo, fait un clic droit ambre visible et copie le vrai fichier image PNG dans le presse-papiers OS.
   - Reviens visiblement sur Discord : `launch_app(name="Discord")` → `wait_ms(500)`.
   - Si un contact précis est demandé, ouvre-le via `Cmd/Ctrl+K` + `type_text("<contact>", submit=true)` → `wait_ms(400)`.
   - Colle l'image dans la discussion active : `clipboard(action="paste")` → `wait_ms(750)` (laisse Discord charger l'aperçu de l'image) → `press_hotkey(keys=["return"])` pour envoyer !
