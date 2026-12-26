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
3) **Orbit / Rotate / Look around**: use `drag_mouse(from_x=0.5, from_y=0.5, to_x=0.78, to_y=0.5, button="left", duration_ms=500)`.
   - Left-drag horizontally (`to_x=0.78` or `0.22`) rotates/orbits around the object or looks left/right.
   - Left-drag vertically (`to_y=0.30` or `0.70`) tilts pitch up/down.
   - Right-drag (`button="right"`) pans the camera sideways/vertically in Three.js, Sketchfab, Spline, and Blender-style viewers.
4) **Walk / Drive / Fly**: use `hold_key(key="w"|"a"|"s"|"d"|"up"|"down"|"left"|"right"|"space", duration_ms=700)` for continuous movement inside walkthroughs, 3D portfolios (e.g. bruno-simon.com), and Matterport/WebGL worlds.
5) **Zoom in / out**: use `scroll(direction="up", amount=6)` to zoom in or `scroll(direction="down", amount=6)` to zoom out — Browser Bridge dispatches real `WheelEvent` ticks directly onto the 3D `<canvas>`.
6) After 1–2 movement/orbit calls, call `inspect_canvas()` once to verify what is now in front of the camera before concluding or taking the next step.
