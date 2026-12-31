use serde_json::Value;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{accept_hdr_with_config, Message};

pub const IPC_ADDR: &str = "127.0.0.1:47890";
const MAX_IPC_MESSAGE_BYTES: usize = 4 * 1024 * 1024;

fn ws_server_config() -> WebSocketConfig {
    WebSocketConfig {
        max_message_size: Some(MAX_IPC_MESSAGE_BYTES),
        max_frame_size: Some(MAX_IPC_MESSAGE_BYTES),
        ..WebSocketConfig::default()
    }
}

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
        let app_conn = app.clone();
        let on_conn_change: Arc<dyn Fn(bool) + Send + Sync + 'static> = Arc::new(move |is_conn| {
            if !is_conn {
                let _ = app_conn.emit_to("overlay", "ai-cursor-hide", ());
                if let Some(hud) = app_conn.get_webview_window("hud") {
                    let _ = hud.hide();
                }
            }
            let _ = app_conn.emit_to("main", "ipc-connection", is_conn);
        });
        let on_event: Arc<dyn Fn(&Value) + Send + Sync + 'static> = Arc::new(move |event| {
            dispatch_core_event(&app, event);
        });
        match TcpListener::bind(IPC_ADDR) {
            Ok(listener) => Self::start_on_listener(listener, on_conn_change, on_event),
            Err(_) => Self {
                outbound: Arc::new(Mutex::new(None)),
                connected: Arc::new(Mutex::new(false)),
            },
        }
    }

    fn start_on_listener(
        listener: TcpListener,
        on_conn_change: Arc<dyn Fn(bool) + Send + Sync + 'static>,
        on_event: Arc<dyn Fn(&Value) + Send + Sync + 'static>,
    ) -> Self {
        let outbound: Arc<Mutex<Option<Sender<String>>>> = Arc::new(Mutex::new(None));
        let connected = Arc::new(Mutex::new(false));
        let active_gen = Arc::new(AtomicU64::new(0));

        let out_clone = Arc::clone(&outbound);
        let conn_clone = Arc::clone(&connected);

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let out_c = Arc::clone(&out_clone);
                let conn_c = Arc::clone(&conn_clone);
                let gen_c = Arc::clone(&active_gen);
                let notify_c = Arc::clone(&on_conn_change);
                let event_c = Arc::clone(&on_event);

                thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    let Ok(mut ws) = accept_hdr_with_config(
                        stream,
                        |req: &Request, resp: Response| {
                            let origin = req.headers().get("origin").and_then(|v| v.to_str().ok());
                            if is_allowed_ipc_origin(origin) {
                                Ok(resp)
                            } else {
                                let mut err = ErrorResponse::new(Some(
                                    "Forbidden IPC WebSocket origin".to_string(),
                                ));
                                *err.status_mut() = StatusCode::FORBIDDEN;
                                Err(err)
                            }
                        },
                        Some(ws_server_config()),
                    ) else {
                        return;
                    };
                    let _ = ws
                        .get_ref()
                        .set_read_timeout(Some(Duration::from_millis(60)));

                    let my_gen = gen_c.fetch_add(1, Ordering::SeqCst) + 1;
                    let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
                    if let Ok(mut guard) = out_c.lock() {
                        *guard = Some(tx);
                    }
                    if let Ok(mut c) = conn_c.lock() {
                        *c = true;
                    }
                    notify_c(true);

                    let mut send_failed = false;
                    loop {
                        if gen_c.load(Ordering::SeqCst) != my_gen {
                            let _ = ws.close(None);
                            break;
                        }

                        while let Ok(msg) = rx.try_recv() {
                            if ws.send(Message::Text(msg)).is_err() {
                                send_failed = true;
                                break;
                            }
                        }
                        if send_failed {
                            break;
                        }

                        match ws.read() {
                            Ok(Message::Text(text)) => {
                                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                                    event_c(&val);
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

                    if gen_c.load(Ordering::SeqCst) == my_gen {
                        if let Ok(mut guard) = out_c.lock() {
                            *guard = None;
                        }
                        if let Ok(mut c) = conn_c.lock() {
                            *c = false;
                        }
                        notify_c(false);
                    }
                });
            }
        });

        Self {
            outbound,
            connected,
        }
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
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicBool;
    use tungstenite::connect;

    #[test]
    fn ipc_origin_guard_blocks_all_browser_origins() {
        assert!(is_allowed_ipc_origin(None));
        assert!(!is_allowed_ipc_origin(Some("https://evil.com")));
        assert!(!is_allowed_ipc_origin(Some("http://127.0.0.1")));
        assert!(!is_allowed_ipc_origin(Some("chrome-extension://abc")));
        assert!(!is_allowed_ipc_origin(Some("null")));
        assert!(!is_allowed_ipc_origin(Some("")));
    }

    #[test]
    fn ipc_second_client_preempts_first_and_old_close_keeps_connected() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let last_conn = Arc::new(AtomicBool::new(false));
        let last_conn_c = Arc::clone(&last_conn);
        let bridge = IpcBridge::start_on_listener(
            listener,
            Arc::new(move |is_conn| {
                last_conn_c.store(is_conn, Ordering::SeqCst);
            }),
            Arc::new(|_| {}),
        );

        let url = format!("ws://{addr}");
        let (mut c1, _) = connect(&url).expect("first native client connect");
        thread::sleep(Duration::from_millis(80));
        assert!(bridge.is_connected());

        let (mut c2, _) = connect(&url).expect("second native client connect");
        thread::sleep(Duration::from_millis(120));
        assert!(bridge.is_connected());
        assert!(last_conn.load(Ordering::SeqCst));

        // Closing superseded first client must NOT mark IPC disconnected.
        let _ = c1.close(None);
        drop(c1);
        thread::sleep(Duration::from_millis(150));
        assert!(bridge.is_connected());
        assert!(last_conn.load(Ordering::SeqCst));

        // Commands sent over IPC must reach the second active client.
        assert!(bridge.send_command(&json!({ "type": "set_paused", "paused": true })));
        let msg = c2
            .read()
            .expect("c2 receives command")
            .into_text()
            .expect("text");
        let parsed: Value = serde_json::from_str(&msg).expect("json cmd");
        assert_eq!(parsed["type"], "set_paused");
        assert_eq!(parsed["paused"], true);

        let _ = c2.close(None);
        drop(c2);
        thread::sleep(Duration::from_millis(150));
        assert!(!bridge.is_connected());
        assert!(!last_conn.load(Ordering::SeqCst));
    }

    #[test]
    fn ipc_web_origin_handshake_is_rejected_and_preserves_active_client() {
        use tungstenite::client::IntoClientRequest;
        use tungstenite::http::HeaderValue;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let bridge = IpcBridge::start_on_listener(listener, Arc::new(|_| {}), Arc::new(|_| {}));
        let url = format!("ws://{addr}");

        let (mut native_ws, _) = connect(&url).expect("native client connect");
        thread::sleep(Duration::from_millis(80));
        assert!(bridge.is_connected());

        let mut evil_req = url.as_str().into_client_request().expect("evil request");
        evil_req
            .headers_mut()
            .insert("Origin", HeaderValue::from_static("https://evil.com"));
        let evil_res = connect(evil_req);
        assert!(evil_res.is_err(), "web origin must be rejected with 403");

        thread::sleep(Duration::from_millis(80));
        assert!(
            bridge.is_connected(),
            "rejected CSWSH probe must not drop active IPC client"
        );

        let _ = native_ws.close(None);
        drop(native_ws);
        thread::sleep(Duration::from_millis(120));
        assert!(!bridge.is_connected());
    }
}
