---
id: 3d-web
name: 3D & WebGL Sites
category: Web & 3D
description: Orbit, pan, zoom, and walk inside interactive 3D websites (Three.js, Spline, Sketchfab, Matterport, Google Earth/Maps 3D) with bounded canvas vision.
keywords: 3d, webgl, three.js, threejs, spline, sketchfab, matterport, google earth, maps 3d, canvas, visite virtuelle, virtual tour, walkthrough, showroom, orbiter, orbit, balade, explorer, tourner, rotation
---
[EXT 3D & WEBGL NAVIGATION]
When navigating an interactive 3D/WebGL website (`<canvas>` detected by `browser_extract` or `get_ui_tree`):
1) **Focus the 3D canvas first**: call `click_element(id=<canvas_id>)` (or dismiss any welcome/cookie overlay button first) so keyboard and wheel events reach the 3D engine.
2) **See the scene on demand**: call `inspect_canvas()` to capture ONE compact <=640px JPEG frame of the 3D viewport. (Never spam `inspect_canvas()` — call it only after moving/orbiting to observe the new angle.)
3) **Orbit / Rotate / Look around (CRITICAL OrbitControls axis convention!)**:
   In Three.js, Sketchfab, Spline, Google Earth, and standard 3D OrbitControls, dragging moves the **object** under your cursor (so the camera orbits the opposite way):
   - **To see the TOP / roof / bird's-eye view (vue de dessus)** → **Drag DOWN** (`from_x=0.5, from_y=0.28, to_x=0.5, to_y=0.82` — `to_y > from_y`).
   - **To see the BOTTOM / underside (vue de dessous)** → **Drag UP** (`from_x=0.5, from_y=0.78, to_x=0.5, to_y=0.22` — `to_y < from_y`).
   - **To turn around to the RIGHT side of the model** → **Drag LEFT** (`from_x=0.75, from_y=0.5, to_x=0.25, to_y=0.5`).
   - **To turn around to the LEFT side of the model** → **Drag RIGHT** (`from_x=0.25, from_y=0.5, to_x=0.75, to_y=0.5`).
   - **To see the BACK (180°)** → do 2 horizontal drags in the same direction (`0.80 → 0.20` twice).
   - **To PAN sideways/vertically** → use `button="right"`.
   - Note: `y=0.0` is the TOP of the screen and `y=1.0` is the BOTTOM of the screen.
4) **Walk / Drive / Fly**: use `hold_key(key="w"|"a"|"s"|"d"|"up"|"down"|"left"|"right"|"space", duration_ms=700)` for continuous movement inside walkthroughs, 3D portfolios (e.g. bruno-simon.com), and Matterport/WebGL worlds.
5) **Zoom in / out**: use `scroll(direction="up", amount=6)` to zoom in or `scroll(direction="down", amount=6)` to zoom out — Browser Bridge dispatches real `WheelEvent` ticks directly onto the 3D `<canvas>`.
6) **Google Earth 3D fast-flight tip**: to fly directly to any country, city, or landmark on Google Earth without hunting for the canvas search bar, call `open_url(url="https://earth.google.com/web/search/<URL_ENCODED_PLACE>")` (e.g. `https://earth.google.com/web/search/Brazil`), wait `wait_ms(4500)` for the 3D globe fly-in animation to settle, then `inspect_canvas()` (and optionally `drag_mouse` to orbit/tilt).
7) After dragging or moving, ALWAYS call `inspect_canvas()` once to visually verify the camera actually shows the requested angle (top vs underside vs back); if inverted, immediately perform the opposite drag!
