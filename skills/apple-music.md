---
id: apple-music
name: Apple Music
category: Audio & Média
description: Recherche globale dans Apple Music (sans tomber dans le filtre local de playlist) et lancement de lecture.
keywords: apple music, apple musique, musique, music, chanson, morceau, album, playlist
---
[EXT APPLE MUSIC]
1) `launch_app(name="Music")` → `wait_ms(600)`.
2) ATTENTION : dans Apple Music, `Cmd+F` ouvre uniquement le filtre local (`"Rechercher dans la playlist"` → affiche `"Aucun élément"` si le titre n'est pas dans la playlist ouverte !).
   Pour chercher dans TOUT Apple Music :
   - Clique d'abord sur l'onglet **`Rechercher`** en haut de la barre latérale (`get_ui_tree(filter="Rechercher")` → `click_element(id)`), puis `wait_ms(450)`.
3) Repère ensuite le vrai champ de recherche (`get_ui_tree(filter="input")`) → `type_text(id=..., text="<morceau artiste>", submit=true)` → `wait_ms(1400)`.
   - INTERDIT : ne reclique JAMAIS sur l'onglet `Rechercher` après avoir saisi (ça efface la recherche !).
4) Appelle `get_ui_tree(filter="<mot clé du titre>")` pour repérer le morceau / album dans les résultats (AX natif ou OCR local) → clique ou double-clique (`double_click=true`) sur le titre ou son bouton `Lire`.
5) Ne dis JAMAIS que la musique est lancée si tu n'as pas réellement cliqué sur le morceau ou un bouton `Lire` correspondant !
