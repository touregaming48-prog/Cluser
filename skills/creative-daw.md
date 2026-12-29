---
id: creative-daw
name: Creative & Music Apps (FL Studio, DAWs, 3D, Design)
category: Création & Audio
description: Create beats & melodies in FL Studio / GarageBand / Ableton, control Blender / Photoshop, and drag-and-drop files across windows using bounded native desktop vision.
keywords: fl studio, flstudio, beat, instru, musique, prod, melody, mélodie, synth, kick, snare, drum, ableton, garageband, logic pro, daw, bpm, blender, photoshop, premiere, glisser déposer, drag and drop, téléchargements, downloads, finder, explorateur, file explorer
---
[EXT CREATIVE APPS, FL STUDIO & CROSS-WINDOW DRAG-AND-DROP]
1) **Custom-drawn native apps (FL Studio, Ableton, GarageBand, Logic Pro, Blender, Photoshop)** do NOT expose their pads, piano rolls, knobs, or timelines to OS Accessibility trees.
   - ALWAYS call `launch_app(name="...")` → `wait_ms(800)` → **`inspect_screen(scope="window")`** to visually see the exact window!
   - Click any step-sequencer pad, button, tool, or menu using pixel-exact normalized `0.0..1.0` coordinates via `click_element(x=..., y=...)` (and `button="right"` to erase an FL Studio step or open Piano Roll!).
   - Adjust sliders, mixer faders, knobs, or draw notes using `drag_mouse(from_x, from_y, to_x, to_y)`.
2) **Making a beat in FL Studio**:
   - After `inspect_screen(scope="window")`, locate the **Channel Rack / Step Sequencer** (rows: Kick, Clap, Hat, Snare — 16 step pads per row).
   - If the Channel Rack isn't visible, press `F6` (or click the Channel Rack icon in the top toolbar).
   - Program a clean groove with `batch_actions` or targeted `click_element(x, y)` clicks:
     - **Kick**: steps 1, 5, 9, 13 (or trap: 1, 7, 11)
     - **Clap / Snare**: steps 5 and 13
     - **Hi-Hat**: steps 1, 3, 5, 7, 9, 11, 13, 15
   - Call `inspect_screen(scope="window")` to verify the pads lit up, then press **`Space`** (`press_hotkey(keys=["space"])`) to play the beat live!
3) **Cross-window file drag-and-drop (e.g. Finder / Windows File Explorer → Discord / Word / browser)**:
   - Call `inspect_screen(scope="monitor")` to see BOTH windows on the active display.
   - Drag the file directly from File Explorer (`Explorateur`) or Finder (`from_x, from_y`) to the drop zone in the target app (`to_x, to_y`) with `drag_mouse(..., duration_ms=650)`.
4) **Adaptive resilience**: if one approach fails, pivot automatically (e.g. clipboard `copy_image` → `paste`, OR download/save to Downloads + File Explorer / Finder drag-and-drop, OR `inspect_screen` visual clicking). Never give up prematurely!
