use serde_json::Value;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::{accept_hdr, Message};

pub const IPC_ADDR: &str = "127.0.0.1:47890";

/// Local MCP IPC is strictly for native processes (no browser `Origin` header).
fn is_allowed_ipc_origin(origin: Option<&str>) -> bool {
    origin.is_none()
}

pub struct IpcBridge {
    outbound: Arc<Mutex<Option<Sender<String>>>>,
    connected: Arc<Mutex<bool>>,
}

impl IpcBridge {
    pub fn start(app: AppHandle) -> Self {
        let outbound: Arc<Mutex<Option<Sender<String>>>> = Arc::new(Mutex::new(None));
        let connected = Arc::new(Mutex::new(false));

        let out_clone = Arc::clone(&outbound);
        let conn_clone = Arc::clone(&connected);

        thread::spawn(move || {
            let Ok(listener) = TcpListener::bind(IPC_ADDR) else {
                return;
            };

            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                let Ok(mut ws) = accept_hdr(stream, |req: &Request, resp: Response| {
                    let origin = req.headers().get("origin").and_then(|v| v.to_str().ok());
                    if is_allowed_ipc_origin(origin) {
                        Ok(resp)
                    } else {
                        let mut err =
                            ErrorResponse::new(Some("Forbidden IPC WebSocket origin".to_string()));
                        *err.status_mut() = StatusCode::FORBIDDEN;
                        Err(err)
                    }
                }) else {
                    continue;
                };
                let _ = ws
                    .get_ref()
                    .set_read_timeout(Some(Duration::from_millis(60)));

                let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
                if let Ok(mut guard) = out_clone.lock() {
                    *guard = Some(tx);
                }
                if let Ok(mut c) = conn_clone.lock() {
                    *c = true;
                }
                let _ = app.emit_to("main", "ipc-connection", true);

                loop {
                    while let Ok(msg) = rx.try_recv() {
                        if ws.send(Message::Text(msg)).is_err() {
                            break;
                        }
                    }

                    match ws.read() {
                        Ok(Message::Text(text)) => {
                            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                                dispatch_core_event(&app, &val);
                            }
                        }
                        Ok(Message::Close(_)) => break,
                        Ok(_) => {}
                        Err(tungstenite::Error::Io(ref e))
                            if e.kind() == ErrorKind::WouldBlock
                                || e.kind() == ErrorKind::TimedOut =>
                        {
                            continue;
                        }
                        Err(_) => break,
                    }
                }

                if let Ok(mut guard) = out_clone.lock() {
                    *guard = None;
                }
                if let Ok(mut c) = conn_clone.lock() {
                    *c = false;
                }
                let _ = app.emit_to("overlay", "ai-cursor-hide", ());
                if let Some(hud) = app.get_webview_window("hud") {
                    let _ = hud.hide();
                }
                let _ = app.emit_to("main", "ipc-connection", false);
            }
        });

        Self { outbound, connected }
    }

    pub fn send_command(&self, payload: &Value) -> bool {
        if let Ok(guard) = self.outbound.lock() {
            if let Some(tx) = guard.as_ref() {
                return tx.send(payload.to_string()).is_ok();
            }
        }
        false
    }

    pub fn is_connected(&self) -> bool {
        self.connected.lock().map(|v| *v).unwrap_or(false)
    }
}

fn dispatch_core_event(app: &AppHandle, event: &Value) {
    let event_type = event.get("type").and_then(Value::as_str).unwrap_or("");
    match event_type {
        "cursor_move" => {
            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = overlay.show();
                let _ = overlay.set_ignore_cursor_events(true);
            }
            if let Some(hud) = app.get_webview_window("hud") {
                let _ = hud.show();
            }
            let _ = app.emit_to("overlay", "ai-cursor-move", event);
        }
        "cursor_click" => {
            let _ = app.emit_to("overlay", "ai-cursor-click", event);
        }
        "permission_request" => {
            // Si Cluser tourne en mode arrière-plan (--background / Tray), afficher la fenêtre
            // pour que l'utilisateur voie toujours la demande de confirmation clairement.
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.unminimize();
                let _ = main.show();
                let _ = main.set_focus();
            }
        }
        _ => {}
    }
    let _ = app.emit_to("main", "ipc-core-event", event);
}

#[cfg(test)]
mod tests {
    use super::is_allowed_ipc_origin;

    #[test]
    fn ipc_origin_guard_blocks_all_browser_origins() {
        assert!(is_allowed_ipc_origin(None));
        assert!(!is_allowed_ipc_origin(Some("https://evil.com")));
        assert!(!is_allowed_ipc_origin(Some("http://127.0.0.1")));
        assert!(!is_allowed_ipc_origin(Some("chrome-extension://abc")));
        assert!(!is_allowed_ipc_origin(Some("null")));
        assert!(!is_allowed_ipc_origin(Some("")));
    }
}
