---
id: spotify
name: Spotify
category: Musique & Audio
description: Lecture, pause, recherche de titres/artistes et changement de piste sur Spotify.
keywords: spotify, musique, chanson, playlist, album, morceau
---
1) Ouvre Spotify avec `launch_app(name="Spotify")` puis `wait_ms(600)`.
2) Pour chercher un titre ou artiste : `press_hotkey(keys=["command", "l"])` (ou `["Ctrl", "L"]` sur Windows) → `type_text("<recherche>", submit=true)` → `wait_ms(700)` → `get_ui_tree(filter="<titre>")` → `click_element(id)`.
3) Pour play/pause rapide : `press_hotkey(keys=["space"])`.
