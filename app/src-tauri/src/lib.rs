use serde::{Deserialize, Serialize};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

#[derive(Serialize)]
struct AppStatus {
    platform: String,
    mcp_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RectPayload {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorMovePayload {
    pub x: f64,
    pub y: f64,
    pub label: Option<String>,
    pub target_bounds: Option<RectPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorClickPayload {
    pub x: f64,
    pub y: f64,
    pub button: String,
    pub double_click: bool,
}

#[derive(Debug, Clone, Serialize)]
struct ScreenSize {
    width: f64,
    height: f64,
}

fn configure_overlay_window(app: &AppHandle) -> Result<ScreenSize, String> {
    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| "Overlay window not found".to_string())?;

    let mut logical_w = 1440.0;
    let mut logical_h = 900.0;

    if let Ok(Some(monitor)) = overlay.primary_monitor() {
        let pos = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let _ = overlay.set_position(PhysicalPosition::new(pos.x, pos.y));
        let _ = overlay.set_size(PhysicalSize::new(size.width, size.height));
        logical_w = (size.width as f64) / scale;
        logical_h = (size.height as f64) / scale;
    }

    // Indispensable : les clics de l'utilisateur traversent l'overlay sans jamais bloquer
    let _ = overlay.set_ignore_cursor_events(true);

    Ok(ScreenSize {
        width: logical_w,
        height: logical_h,
    })
}

#[tauri::command]
fn get_app_status() -> AppStatus {
    AppStatus {
        platform: std::env::consts::OS.to_string(),
        mcp_mode: "MCP local · Overlay prêt".to_string(),
    }
}

#[tauri::command]
fn set_overlay_visible(app: AppHandle, visible: bool) -> Result<bool, String> {
    let _ = configure_overlay_window(&app)?;
    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| "Overlay window not found".to_string())?;

    if visible {
        overlay.show().map_err(|e| e.to_string())?;
        let _ = overlay.set_ignore_cursor_events(true);
    } else {
        let _ = app.emit_to("overlay", "ai-cursor-hide", ());
        overlay.hide().map_err(|e| e.to_string())?;
    }
    Ok(visible)
}

#[tauri::command]
fn emit_cursor_move(app: AppHandle, payload: CursorMovePayload) -> Result<(), String> {
    let _ = configure_overlay_window(&app)?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.show();
        let _ = overlay.set_ignore_cursor_events(true);
    }
    app.emit_to("overlay", "ai-cursor-move", payload)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn emit_cursor_click(app: AppHandle, payload: CursorClickPayload) -> Result<(), String> {
    app.emit_to("overlay", "ai-cursor-click", payload)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn run_cursor_demo(app: AppHandle) -> Result<(), String> {
    let screen = configure_overlay_window(&app)?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        overlay.show().map_err(|e| e.to_string())?;
        let _ = overlay.set_ignore_cursor_events(true);
    }

    let w = screen.width;
    let h = screen.height;

    thread::spawn(move || {
        let steps = vec![
            (
                w * 0.28,
                h * 0.30,
                "Lecture arbre UI · 58 tok",
                Some(RectPayload {
                    x: w * 0.22,
                    y: h * 0.25,
                    w: 220.0,
                    h: 72.0,
                }),
                false,
            ),
            (
                w * 0.56,
                h * 0.36,
                "Clic · Champ recherche",
                Some(RectPayload {
                    x: w * 0.48,
                    y: h * 0.33,
                    w: 260.0,
                    h: 44.0,
                }),
                true,
            ),
            (
                w * 0.68,
                h * 0.58,
                "Clic · Bouton Valider",
                Some(RectPayload {
                    x: w * 0.63,
                    y: h * 0.55,
                    w: 150.0,
                    h: 42.0,
                }),
                true,
            ),
            (
                w * 0.42,
                h * 0.66,
                "Delta UI · Terminé (19 tok)",
                None,
                false,
            ),
        ];

        for (x, y, label, bounds, should_click) in steps {
            let _ = app.emit_to(
                "overlay",
                "ai-cursor-move",
                CursorMovePayload {
                    x,
                    y,
                    label: Some(label.to_string()),
                    target_bounds: bounds,
                },
            );
            let _ = app.emit_to(
                "main",
                "demo-cursor-step",
                CursorMovePayload {
                    x: x.round(),
                    y: y.round(),
                    label: Some(label.to_string()),
                    target_bounds: None,
                },
            );
            thread::sleep(Duration::from_millis(620));

            if should_click {
                let _ = app.emit_to(
                    "overlay",
                    "ai-cursor-click",
                    CursorClickPayload {
                        x,
                        y,
                        button: "left".to_string(),
                        double_click: false,
                    },
                );
                thread::sleep(Duration::from_millis(480));
            }
        }
    });

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let _ = configure_overlay_window(&app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_status,
            set_overlay_visible,
            emit_cursor_move,
            emit_cursor_click,
            run_cursor_demo
        ])
        .run(tauri::generate_context!())
        .expect("error while running NoNameProject Tauri application");
}
