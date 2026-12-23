mod ai;
mod browser_bridge;
mod ipc;
mod macos_exec;
mod permissions;
mod skills;

use ai::{call_provider, AiPromptRequest, AiPromptResponse};
use browser_bridge::{BrowserBridge, BROWSER_BRIDGE_ADDR};
use ipc::{IpcBridge, IPC_ADDR};
use permissions::PermissionGate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct SharedState {
    stop_flag: Arc<AtomicBool>,
    ipc: IpcBridge,
    browser: BrowserBridge,
    perm_gate: PermissionGate,
}

#[derive(Serialize)]
struct AppStatus {
    platform: String,
    mcp_mode: String,
    ipc_endpoint: String,
    ipc_connected: bool,
    browser_endpoint: String,
    browser_connected: bool,
    emergency_shortcut: String,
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

    let _ = overlay.set_visible_on_all_workspaces(true);
    let _ = overlay.set_always_on_top(true);
    let _ = overlay.set_ignore_cursor_events(true);

    Ok(ScreenSize {
        width: logical_w,
        height: logical_h,
    })
}

fn execute_emergency_stop(app: &AppHandle, state: &SharedState, reason: &str) {
    state.stop_flag.store(true, Ordering::SeqCst);
    state.perm_gate.cancel_all();
    let _ = app.emit_to("overlay", "ai-cursor-hide", ());
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.hide();
    }
    state.ipc.send_command(&json!({
        "type": "emergency_stop",
        "reason": reason
    }));
    let _ = app.emit_to("main", "emergency-stop-triggered", reason);
}

#[tauri::command]
async fn send_ai_prompt(
    app: AppHandle,
    state: State<'_, SharedState>,
    request: AiPromptRequest,
) -> Result<AiPromptResponse, String> {
    state.stop_flag.store(false, Ordering::SeqCst);
    let stop_flag = Arc::clone(&state.stop_flag);
    let browser = state.browser.clone();
    let perm_gate = state.perm_gate.clone();
    tauri::async_runtime::spawn_blocking(move || {
        call_provider(app, stop_flag, browser, perm_gate, request)
    })
    .await
    .map_err(|e| format!("Erreur tâche agent: {e}"))?
}

#[tauri::command]
fn get_app_status(state: State<SharedState>) -> AppStatus {
    AppStatus {
        platform: std::env::consts::OS.to_string(),
        mcp_mode: if state.ipc.is_connected() {
            "MCP connecté".to_string()
        } else {
            "MCP local · Prêt".to_string()
        },
        ipc_endpoint: format!("ws://{IPC_ADDR}"),
        ipc_connected: state.ipc.is_connected(),
        browser_endpoint: format!("ws://{BROWSER_BRIDGE_ADDR}"),
        browser_connected: state.browser.is_connected(),
        emergency_shortcut: "Ctrl+Alt+Esc".to_string(),
    }
}

#[tauri::command]
fn trigger_emergency_stop(
    app: AppHandle,
    state: State<SharedState>,
    reason: Option<String>,
) -> Result<(), String> {
    let why = reason.unwrap_or_else(|| "Arrêt demandé par l'utilisateur".to_string());
    execute_emergency_stop(&app, &state, &why);
    Ok(())
}

#[tauri::command]
fn send_permission_decision(
    state: State<SharedState>,
    request_id: String,
    granted: bool,
    remember_for_session: bool,
) -> Result<bool, String> {
    let resolved_local = state
        .perm_gate
        .resolve(&request_id, granted, remember_for_session);
    let sent_ipc = state.ipc.send_command(&json!({
        "type": "permission_response",
        "request_id": request_id,
        "granted": granted,
        "remember_for_session": remember_for_session
    }));
    Ok(resolved_local || sent_ipc)
}

#[tauri::command]
fn send_pause_state(state: State<SharedState>, paused: bool) -> Result<bool, String> {
    if !paused {
        state.stop_flag.store(false, Ordering::SeqCst);
    }
    let sent = state.ipc.send_command(&json!({
        "type": "set_paused",
        "paused": paused
    }));
    Ok(sent)
}

#[tauri::command]
fn set_overlay_visible(app: AppHandle, visible: bool) -> Result<bool, String> {
    let _ = configure_overlay_window(&app)?;
    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| "Overlay window not found".to_string())?;

    if visible {
        overlay.show().map_err(|e| e.to_string())?;
        let _ = overlay.set_visible_on_all_workspaces(true);
    let _ = overlay.set_always_on_top(true);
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
        let _ = overlay.set_visible_on_all_workspaces(true);
    let _ = overlay.set_always_on_top(true);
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
fn run_cursor_demo(app: AppHandle, state: State<SharedState>) -> Result<(), String> {
    state.stop_flag.store(false, Ordering::SeqCst);
    let stop_flag = Arc::clone(&state.stop_flag);
    let screen = configure_overlay_window(&app)?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        overlay.show().map_err(|e| e.to_string())?;
        let _ = overlay.set_visible_on_all_workspaces(true);
    let _ = overlay.set_always_on_top(true);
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
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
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

            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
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
    let emergency_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Escape);

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed && shortcut == &emergency_shortcut {
                        let state = app.state::<SharedState>();
                        execute_emergency_stop(app, &state, "Raccourci global Ctrl+Alt+Esc");
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let ipc = IpcBridge::start(app.handle().clone());
            let browser = BrowserBridge::start(app.handle().clone());
            app.manage(SharedState {
                stop_flag: Arc::new(AtomicBool::new(false)),
                ipc,
                browser,
                perm_gate: PermissionGate::new(),
            });
            let _ = configure_overlay_window(&app.handle());
            let _ = app.global_shortcut().register(emergency_shortcut);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            send_ai_prompt,
            get_app_status,
            trigger_emergency_stop,
            send_permission_decision,
            send_pause_state,
            set_overlay_visible,
            emit_cursor_move,
            emit_cursor_click,
            run_cursor_demo
        ])
        .run(tauri::generate_context!())
        .expect("error while running NoNameProject Tauri application");
}
