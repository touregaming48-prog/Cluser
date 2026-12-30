---
id: os-workspace
name: OS Workspaces & Windows
category: Système
description: Créer des Spaces / bureaux virtuels, déplacer des fenêtres d'un espace ou écran à l'autre, et disposer tes apps en split-screen ou grille 2×2.
keywords: bureau, espace, space, spaces, fenêtre, fenetre, window, split, côte à côte, gauche, droite, écran 2, écran 1, organiser les fenêtres, mission control, virtual desktop, tile, snap
---
[EXT OS WORKSPACE]
1) **Créer un nouvel espace et y placer des pages / apps** :
   - Appelle `manage_desktop(action="create")` pour créer et ouvrir un nouvel espace macOS (Space) / bureau virtuel Windows 11.
   - Ouvre ensuite les apps voulues dedans et dispose-les avec `manage_window`.
2) **Split-screen 2 apps en 1 seul appel** :
   - `manage_window(action="side_by_side", app="Microsoft Word", second_app="Google Chrome")` (ajoute `screen=2` pour cibler l'Écran 2).
3) **Grille 2×2 (4 fenêtres) ou placement précis** :
   - Utilise `manage_window(action="top_left"|"top_right"|"bottom_left"|"bottom_right"|"left"|"right"|"center"|"maximize"|"minimize"|"fullscreen", app="<nom>", screen=<n>)`.
4) **Déplacer une fenêtre vers un autre Space / écran** :
   - Vers un autre écran : `manage_window(action="move_to_screen", app="<nom>", screen=2)`.
   - Vers un autre espace : `manage_window(action="move_to_desktop", app="<nom>", direction="next"|"prev"|"new")`.
5) **Gestes OS rapides** :
   - Vue d'ensemble (Mission Control / Task View) : `manage_desktop(action="overview")`.
   - Révéler le bureau : `manage_desktop(action="show_desktop")`.
   - Changer de bureau : `manage_desktop(action="switch", desktop_id="next"|"prev")`.
   - Ne laisse jamais l'utilisateur bloqué dans Mission Control après une création d'espace.
