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
use tungstenite::{accept, Message};

pub const BROWSER_BRIDGE_ADDR: &str = "127.0.0.1:47891";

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
        let outbound: Arc<Mutex<Option<Sender<String>>>> = Arc::new(Mutex::new(None));
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let connected = Arc::new(Mutex::new(false));
        let seq = Arc::new(AtomicU64::new(1));

        let out_clone = Arc::clone(&outbound);
        let pend_clone = Arc::clone(&pending);
        let conn_clone = Arc::clone(&connected);

        thread::spawn(move || {
            let Ok(listener) = TcpListener::bind(BROWSER_BRIDGE_ADDR) else {
                return;
            };

            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(40)));
                let Ok(mut ws) = accept(stream) else {
                    continue;
                };

                let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
                if let Ok(mut g) = out_clone.lock() {
                    *g = Some(tx);
                }
                if let Ok(mut c) = conn_clone.lock() {
                    *c = true;
                }
                let _ = app.emit_to("main", "browser-bridge-connection", true);

                loop {
                    while let Ok(msg) = rx.try_recv() {
                        if ws.send(Message::Text(msg)).is_err() {
                            break;
                        }
                    }

                    match ws.read() {
                        Ok(Message::Text(text)) => {
                            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                                if let Some(req_id) = val.get("req_id").and_then(Value::as_str) {
                                    let waiter = pend_clone
                                        .lock()
                                        .ok()
                                        .and_then(|mut map| map.remove(req_id));
                                    if let Some(reply_tx) = waiter {
                                        let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                                        if ok {
                                            let res = val.get("result").cloned().unwrap_or(json!({}));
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

                if let Ok(mut g) = out_clone.lock() {
                    *g = None;
                }
                if let Ok(mut c) = conn_clone.lock() {
                    *c = false;
                }
                if let Ok(mut map) = pend_clone.lock() {
                    for (_, tx) in map.drain() {
                        let _ = tx.send(Err("Extension navigateur déconnectée".into()));
                    }
                }
                let _ = app.emit_to("main", "browser-bridge-connection", false);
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
            let guard = self.outbound.lock().map_err(|_| "Bridge lock error".to_string())?;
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
