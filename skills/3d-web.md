---
id: 3d-web
name: 3D & WebGL Sites
category: Web & 3D
description: Universal navigation for ANY interactive 3D, WebGL, canvas, or iframe website (Three.js, Spline, Sketchfab, Matterport, Google Earth, Unity/Flutter Web, virtual tours).
keywords: 3d, webgl, three.js, threejs, spline, sketchfab, matterport, google earth, maps, map, globe, canvas, visite virtuelle, virtual tour, walkthrough, showroom, orbiter, orbit, balade, explorer, tourner, rotation, jeu, game, unity, figma
---
[EXT UNIVERSAL 3D & CANVAS NAVIGATION]
Works on **ANY** interactive 3D, WebGL, `<canvas>`, Flutter Web, Unity WebGL, or `<iframe>` site:
1) **Inspect visually on demand**: call `inspect_canvas()` to see ONE bounded <=640px JPEG of the live viewport (including `<canvas>` and cross-origin `<iframe>` content). Never spam screenshots — call it only to orient yourself or verify after acting.
2) **Click ANY visual UI control, search bar, button, or 3D hotspot inside the canvas/iframe**:
   - Look at where the button/icon/object sits in the `inspect_canvas()` image as normalized `(x, y)` ratios (`0.0` = top/left edge, `0.5` = center, `1.0` = bottom/right edge).
   - Call `click_element(x=<0..1>, y=<0..1>)` — Cluser maps it with pixel-exact precision onto the captured viewport!
   - After clicking a canvas search bar or text input, immediately call `type_text(text="...", submit=true)` to search or submit (works on any WebGL/Flutter/iframe search UI).
3) **Orbit / Rotate / Look around (OrbitControls axis convention)**:
   In standard 3D OrbitControls (Three.js, Sketchfab, Spline, Google Earth, Blender-web), dragging moves the **object** under your cursor (camera orbits the opposite way):
   - **See the TOP / roof / bird's-eye view (vue de dessus)** → **Drag DOWN** (`from_x=0.5, from_y=0.28, to_x=0.5, to_y=0.82` — `to_y > from_y`).
   - **See the BOTTOM / underside (vue de dessous)** → **Drag UP** (`from_x=0.5, from_y=0.78, to_x=0.5, to_y=0.22` — `to_y < from_y`).
   - **Orbit to the RIGHT side of the model** → **Drag LEFT** (`from_x=0.75, from_y=0.5, to_x=0.25, to_y=0.5`).
   - **Orbit to the LEFT side of the model** → **Drag RIGHT** (`from_x=0.25, from_y=0.5, to_x=0.75, to_y=0.5`).
   - **See the BACK (180°)** → do 2 horizontal drags in the same direction (`0.80 → 0.20` twice).
   - **PAN sideways/vertically** → use `button="right"`.
4) **Walk / Drive / Fly**: click the canvas center first (`click_element(x=0.5, y=0.5)`) to ensure keyboard focus, then use `hold_key(key="w"|"a"|"s"|"d"|"up"|"down"|"left"|"right"|"space"|"shift", duration_ms=700)`.
5) **Zoom in / out**: use `scroll(direction="up", amount=6)` to zoom in or `scroll(direction="down", amount=6)` to zoom out.
6) **2D/3D Maps (Google Maps, Mapbox, OpenStreetMap, Apple Maps web)**:
   - Call `inspect_canvas()` FIRST to see what area and zoom scale are currently shown.
   - Map panning direction is the OPPOSITE of mouse drag: to move the map **EAST/right** → drag **LEFT** (`from_x=0.75, to_x=0.25`); to move **WEST/left** → drag **RIGHT** (`from_x=0.25, to_x=0.75`); to move **NORTH/up** → drag **DOWN** (`from_y=0.25, to_y=0.75`); to move **SOUTH/down** → drag **UP** (`from_y=0.75, to_y=0.25`).
   - If the requested city is far away and the map is zoomed way in (e.g. `200 m`), zoom out (`scroll(direction="down", amount=10)`) until you see the city in `inspect_canvas()`, then drag smoothly onto it and zoom back in!
7) **Closed-loop verification**: after dragging/moving, ALWAYS call `inspect_canvas()` once to visually verify the result; NEVER claim you reached a city/angle unless you actually see it in `inspect_canvas()`!
