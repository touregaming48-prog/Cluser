---
id: office-suite
name: Microsoft Office & Productivity
category: Productivité
description: Word, Excel, PowerPoint & Outlook (Windows & macOS) — direct launch, formatting, tables, and clipboard image paste.
keywords: excel, powerpoint, pptx, xlsx, outlook, tableur, diapo, présentation, presentation, slide, rapport, document word, feuille de calcul
---
[EXT MICROSOFT OFFICE]
1) **Exact app launch**: always open the requested app (`launch_app(name="Microsoft Word")`, `"Microsoft Excel"`, `"Microsoft PowerPoint"`, or `"Outlook"`) → `wait_ms(800)`.
2) **Create & save cleanly**:
   - New blank document / workbook / deck: `press_hotkey(keys=["ctrl", "n"])` (mapped from `command` automatically on Windows) → `wait_ms(400)`.
   - Save: `press_hotkey(keys=["ctrl", "s"])`.
3. **Text & real image paste**:
   - Insert structured UTF-8 text via `type_text(text="...", submit=false)` using `\n` for line breaks.
   - Insert a real image (e.g. from Google Images): `open_search(site="google_images", query="...")` → `wait_ms(1400)` → `browser_extract()` → `clipboard(action="copy_image", id=<img_id>)` → switch back to the Office app → `clipboard(action="paste")`.
4. **Excel navigation & PowerPoint slides**:
   - Move between cells with `Tab` (next column), `Return` (next row), or arrow keys (`right`, `down`).
   - Add a new slide in PowerPoint with `press_hotkey(keys=["ctrl", "m"])`.
   - For ribbon buttons that don't expose clear labels in `get_ui_tree()`, call `inspect_screen(scope="window")` and click using normalized coordinates.
