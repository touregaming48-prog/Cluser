---
id: spotify
name: Spotify
category: Musique & Audio
description: Lecture, pause, recherche de titres/artistes et changement de piste sur Spotify.
keywords: spotify, musique, chanson, playlist, album, morceau
---
1) Pour ouvrir Spotify directement sur une recherche d'artiste/titre/album : appelle **`open_search(site="spotify", query="<recherche>")`** (ouvre directement l'app native Spotify, jamais Google !).
2) Si l'utilisateur demande de **mettre / jouer** de la musique (ex. « met du Ninho »), ne t'arrête PAS à la page de recherche : appelle `get_ui_tree(filter="<recherche>")` ou `inspect_screen(scope="window")` pour repérer le bouton **Lire / Play** ou le premier titre/artiste correspondant et clique dessus pour lancer la lecture réelle !
3) Pour play/pause rapide une fois Spotify actif : `press_hotkey(keys=["space"])`.
4) **Règle d'honnêteté** : ne dis JAMAIS que la musique joue si tu n'as pas réellement cliqué sur un résultat / bouton Lire dans Spotify.
