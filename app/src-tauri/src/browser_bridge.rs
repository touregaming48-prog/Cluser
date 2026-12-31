use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{accept_hdr_with_config, Message};

pub const BROWSER_BRIDGE_ADDR: &str = "127.0.0.1:47891";
const MAX_WS_MESSAGE_BYTES: usize = 4 * 1024 * 1024;

fn ws_server_config() -> WebSocketConfig {
    WebSocketConfig {
        max_message_size: Some(MAX_WS_MESSAGE_BYTES),
        max_frame_size: Some(MAX_WS_MESSAGE_BYTES),
        ..WebSocketConfig::default()
    }
}

/// Restricts WebSocket connections on `127.0.0.1:47891` against Cross-Site WebSocket Hijacking
/// (CSWSH): arbitrary web pages (`http://`/`https://`/`null`/`file://`) are rejected with HTTP 403,
/// while native clients (no `Origin`) and browser extensions (`chrome-extension://`,
/// `moz-extension://`, `safari-web-extension://`, `extension://`) are allowed.
fn is_allowed_bridge_origin(origin: Option<&str>) -> bool {
    let Some(raw) = origin else {
        return true;
    };
    let o = raw.trim().to_ascii_lowercase();
    o.starts_with("chrome-extension://")
        || o.starts_with("moz-extension://")
        || o.starts_with("safari-web-extension://")
        || o.starts_with("extension://")
}

type PendingMap = Arc<Mutex<HashMap<String, Sender<Result<Value, String>>>>>;

#[derive(Clone)]
pub struct BrowserBridge {
    outbound: Arc<Mutex<Option<Sender<String>>>>,
    pending: PendingMap,
    connected: Arc<Mutex<bool>>,
    seq: Arc<AtomicU64>,
}

impl BrowserBridge {
    pub fn start(app: AppHandle) -> Self {
        let on_conn_change: Arc<dyn Fn(bool) + Send + Sync + 'static> = Arc::new(move |is_conn| {
            let _ = app.emit_to("main", "browser-bridge-connection", is_conn);
        });
        match TcpListener::bind(BROWSER_BRIDGE_ADDR) {
            Ok(listener) => Self::start_on_listener(listener, on_conn_change),
            Err(_) => Self {
                outbound: Arc::new(Mutex::new(None)),
                pending: Arc::new(Mutex::new(HashMap::new())),
                connected: Arc::new(Mutex::new(false)),
                seq: Arc::new(AtomicU64::new(1)),
            },
        }
    }

    fn start_on_listener(
        listener: TcpListener,
        on_conn_change: Arc<dyn Fn(bool) + Send + Sync + 'static>,
    ) -> Self {
        let outbound: Arc<Mutex<Option<Sender<String>>>> = Arc::new(Mutex::new(None));
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let connected = Arc::new(Mutex::new(false));
        let seq = Arc::new(AtomicU64::new(1));
        let active_gen = Arc::new(AtomicU64::new(0));

        let out_clone = Arc::clone(&outbound);
        let pend_clone = Arc::clone(&pending);
        let conn_clone = Arc::clone(&connected);

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let out_c = Arc::clone(&out_clone);
                let pend_c = Arc::clone(&pend_clone);
                let conn_c = Arc::clone(&conn_clone);
                let gen_c = Arc::clone(&active_gen);
                let notify_c = Arc::clone(&on_conn_change);

                thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    let Ok(mut ws) = accept_hdr_with_config(
                        stream,
                        |req: &Request, resp: Response| {
                            let origin = req.headers().get("origin").and_then(|v| v.to_str().ok());
                            if is_allowed_bridge_origin(origin) {
                                Ok(resp)
                            } else {
                                let mut err = ErrorResponse::new(Some(
                                    "Forbidden WebSocket origin".to_string(),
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
                        .set_read_timeout(Some(Duration::from_millis(40)));

                    let my_gen = gen_c.fetch_add(1, Ordering::SeqCst) + 1;
                    let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
                    if let Ok(mut g) = out_c.lock() {
                        *g = Some(tx);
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
                                    if let Some(req_id) = val.get("req_id").and_then(Value::as_str)
                                    {
                                        let waiter = pend_c
                                            .lock()
                                            .ok()
                                            .and_then(|mut map| map.remove(req_id));
                                        if let Some(reply_tx) = waiter {
                                            let ok = val
                                                .get("ok")
                                                .and_then(Value::as_bool)
                                                .unwrap_or(false);
                                            if ok {
                                                let res = val
                                                    .get("result")
                                                    .cloned()
                                                    .unwrap_or(json!({}));
                                                let _ = reply_tx.send(Ok(res));
                                            } else {
                                                let err = val
                                                    .get("error")
                                                    .and_then(Value::as_str)
                                                    .unwrap_or("Erreur extension navigateur")
                                                    .to_string();
                                                let _ = reply_tx.send(Err(err));
                                            }
                                        }
                                    }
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
                        if let Ok(mut g) = out_c.lock() {
                            *g = None;
                        }
                        if let Ok(mut c) = conn_c.lock() {
                            *c = false;
                        }
                        if let Ok(mut map) = pend_c.lock() {
                            for (_, tx) in map.drain() {
                                let _ = tx.send(Err("Extension navigateur déconnectée".into()));
                            }
                        }
                        notify_c(false);
                    }
                });
            }
        });

        Self {
            outbound,
            pending,
            connected,
            seq,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.lock().map(|v| *v).unwrap_or(false)
    }

    pub fn call(&self, action: &str, args: Value) -> Result<Value, String> {
        let tx = {
            let guard = self
                .outbound
                .lock()
                .map_err(|_| "Bridge lock error".to_string())?;
            guard
                .as_ref()
                .cloned()
                .ok_or_else(|| "Extension navigateur non connectée".to_string())?
        };

        let req_id = format!("br-{}", self.seq.fetch_add(1, Ordering::SeqCst));
        let (reply_tx, reply_rx) = mpsc::channel();

        if let Ok(mut map) = self.pending.lock() {
            map.insert(req_id.clone(), reply_tx);
        }

        let payload = json!({
            "req_id": req_id,
            "action": action,
            "args": args
        });

        if tx.send(payload.to_string()).is_err() {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&req_id);
            }
            return Err("Impossible d'envoyer la commande au navigateur".into());
        }

        match reply_rx.recv_timeout(Duration::from_secs(8)) {
            Ok(res) => res,
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                Err("Timeout de l'extension navigateur (8s)".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use tungstenite::connect;

    #[test]
    fn second_client_preempts_first_and_old_close_keeps_second_connected() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let last_event = Arc::new(AtomicBool::new(false));
        let last_event_c = Arc::clone(&last_event);
        let bridge = BrowserBridge::start_on_listener(
            listener,
            Arc::new(move |is_conn| {
                last_event_c.store(is_conn, Ordering::SeqCst);
            }),
        );

        let url = format!("ws://{addr}");
        let (mut c1, _) = connect(&url).expect("first client connect");
        thread::sleep(Duration::from_millis(80));
        assert!(bridge.is_connected());

        let (mut c2, _) = connect(&url).expect("second client connect");
        thread::sleep(Duration::from_millis(120));
        assert!(bridge.is_connected());
        assert!(last_event.load(Ordering::SeqCst));

        // Closing the superseded first client must NOT mark the bridge disconnected.
        let _ = c1.close(None);
        drop(c1);
        thread::sleep(Duration::from_millis(150));
        assert!(bridge.is_connected());
        assert!(last_event.load(Ordering::SeqCst));

        // Second client can still handle commands cleanly.
        let call_handle = {
            let b = bridge.clone();
            thread::spawn(move || b.call("active_tab_info", json!({})))
        };
        let msg = c2.read().expect("c2 receives command").into_text().expect("text");
        let parsed: Value = serde_json::from_str(&msg).expect("json cmd");
        let req_id = parsed["req_id"].as_str().expect("req_id");
        c2.send(Message::Text(
            json!({ "req_id": req_id, "ok": true, "result": { "title": "OK" } }).to_string(),
        ))
        .expect("send reply");
        let res = call_handle.join().expect("join").expect("call ok");
        assert_eq!(res["title"], "OK");

        let _ = c2.close(None);
        drop(c2);
        thread::sleep(Duration::from_millis(150));
        assert!(!bridge.is_connected());
    }

    #[test]
    fn bridge_origin_guard_allows_extension_and_native_blocks_web_origins() {
        assert!(is_allowed_bridge_origin(None));
        assert!(is_allowed_bridge_origin(Some("chrome-extension://abcdef123456")));
        assert!(is_allowed_bridge_origin(Some("moz-extension://1234-5678")));
        assert!(is_allowed_bridge_origin(Some("safari-web-extension://cluser-id")));
        assert!(is_allowed_bridge_origin(Some("extension://cluser-id")));

        assert!(!is_allowed_bridge_origin(Some("https://evil.com")));
        assert!(!is_allowed_bridge_origin(Some("http://localhost:3000")));
        assert!(!is_allowed_bridge_origin(Some("null")));
        assert!(!is_allowed_bridge_origin(Some("file:///tmp/a.html")));
        assert!(!is_allowed_bridge_origin(Some("")));
    }

    #[test]
    fn web_origin_handshake_is_rejected_and_preserves_active_extension() {
        use tungstenite::client::IntoClientRequest;
        use tungstenite::http::HeaderValue;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let bridge = BrowserBridge::start_on_listener(listener, Arc::new(|_| {}));
        let url = format!("ws://{addr}");

        let mut ext_req = url.as_str().into_client_request().expect("ext request");
        ext_req.headers_mut().insert(
            "Origin",
            HeaderValue::from_static("chrome-extension://test-ext"),
        );
        let (mut ext_ws, _) = connect(ext_req).expect("extension client connect");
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
            "rejected CSWSH probe must not drop active extension"
        );

        let _ = ext_ws.close(None);
        drop(ext_ws);
        thread::sleep(Duration::from_millis(120));
        assert!(!bridge.is_connected());
    }
}
