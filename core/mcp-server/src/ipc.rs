//! Client WebSocket IPC local entre `core/mcp-server` et `app/` (`ws://127.0.0.1:47890`).
//!
//! Implémente le contrat défini dans `protocol/ipc-events.ts` :
//! - Envoi (`CoreToAppEvent`) : `cursor_move`, `cursor_click`, `keyboard_activity`, `action_log`.
//! - Réception (`AppToCoreCommand`) : `emergency_stop`, `set_paused` (prêt pour A3).
//!
//! Si `app/` n'est pas lancée, le serveur MCP continue de fonctionner normalement
//! et tente de se reconnecter automatiquement en arrière-plan.

use noname_protocol::Rect;
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tungstenite::{client, Message};

pub const DEFAULT_IPC_URL: &str = "ws://127.0.0.1:47890";
const SCREENSHOT_BASELINE_TOKENS: usize = 1500;

pub struct IpcClient {
    outbound: Option<Sender<String>>,
    connected: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    emergency_stopped: Arc<AtomicBool>,
    stop_worker: Arc<AtomicBool>,
}

impl IpcClient {
    pub fn disabled() -> Self {
        Self {
            outbound: None,
            connected: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
            emergency_stopped: Arc::new(AtomicBool::new(false)),
            stop_worker: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn start(url: String) -> Self {
        let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let emergency_stopped = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::new(AtomicBool::new(false));

        let conn_clone = Arc::clone(&connected);
        let paused_clone = Arc::clone(&paused);
        let stop_clone = Arc::clone(&emergency_stopped);
        let worker_stop = Arc::clone(&stop_worker);

        let _ = thread::Builder::new()
            .name("mcp-ipc-client".into())
            .spawn(move || {
                run_worker(url, rx, conn_clone, paused_clone, stop_clone, worker_stop);
            });

        Self {
            outbound: Some(tx),
            connected,
            paused,
            emergency_stopped,
            stop_worker,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    #[allow(dead_code)]
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    #[allow(dead_code)]
    pub fn is_emergency_stopped(&self) -> bool {
        self.emergency_stopped.load(Ordering::SeqCst)
    }

    pub fn emit_cursor_move(
        &self,
        x: i32,
        y: i32,
        target_bounds: Option<Rect>,
        label: Option<&str>,
    ) {
        let mut payload = json!({
            "type": "cursor_move",
            "x": x,
            "y": y,
        });
        if let Some(map) = payload.as_object_mut() {
            if let Some(bounds) = target_bounds {
                map.insert("target_bounds".into(), json!(bounds));
            }
            if let Some(lbl) = label {
                map.insert("label".into(), json!(lbl));
            }
        }
        self.send_json(&payload);
    }

    pub fn emit_cursor_click(&self, x: i32, y: i32, button: &str, double_click: bool) {
        self.send_json(&json!({
            "type": "cursor_click",
            "x": x,
            "y": y,
            "button": button,
            "double_click": double_click,
        }));
    }

    pub fn emit_keyboard_activity(&self, summary: &str) {
        self.send_json(&json!({
            "type": "keyboard_activity",
            "summary": summary,
        }));
    }

    pub fn emit_action_log(&self, tool: &str, summary: &str, estimated_tokens: usize) {
        self.send_json(&json!({
            "type": "action_log",
            "timestamp_ms": now_ms(),
            "tool": tool,
            "summary": summary,
            "estimated_tokens": estimated_tokens,
            "estimated_tokens_saved": SCREENSHOT_BASELINE_TOKENS.saturating_sub(estimated_tokens),
        }));
    }

    fn send_json(&self, value: &Value) {
        if !self.is_connected() {
            return;
        }
        if let Some(tx) = &self.outbound {
            let _ = tx.send(value.to_string());
        }
    }
}

impl Drop for IpcClient {
    fn drop(&mut self) {
        self.stop_worker.store(true, Ordering::SeqCst);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn parse_host_port(url: &str) -> Option<String> {
    let stripped = url
        .strip_prefix("ws://")
        .or_else(|| url.strip_prefix("wss://"))
        .unwrap_or(url);
    let authority = stripped.split('/').next()?;
    if authority.is_empty() {
        return None;
    }
    if authority.contains(':') {
        Some(authority.to_string())
    } else {
        Some(format!("{authority}:47890"))
    }
}

fn handle_app_command(val: &Value, paused: &AtomicBool, emergency_stopped: &AtomicBool) {
    match val.get("type").and_then(Value::as_str).unwrap_or("") {
        "emergency_stop" => {
            emergency_stopped.store(true, Ordering::SeqCst);
        }
        "set_paused" => {
            if let Some(p) = val.get("paused").and_then(Value::as_bool) {
                paused.store(p, Ordering::SeqCst);
            }
        }
        _ => {}
    }
}

fn sleep_interruptible(total: Duration, stop_worker: &AtomicBool) {
    let step = Duration::from_millis(25);
    let mut remaining = total;
    while !remaining.is_zero() && !stop_worker.load(Ordering::SeqCst) {
        let s = remaining.min(step);
        thread::sleep(s);
        remaining = remaining.saturating_sub(s);
    }
}

fn run_worker(
    url: String,
    rx: Receiver<String>,
    connected: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    emergency_stopped: Arc<AtomicBool>,
    stop_worker: Arc<AtomicBool>,
) {
    while !stop_worker.load(Ordering::SeqCst) {
        let Some(host_port) = parse_host_port(&url) else {
            return;
        };
        let Ok(mut addrs) = host_port.to_socket_addrs() else {
            sleep_interruptible(Duration::from_millis(500), &stop_worker);
            continue;
        };
        let Some(addr) = addrs.next() else {
            sleep_interruptible(Duration::from_millis(500), &stop_worker);
            continue;
        };

        let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
            while rx.try_recv().is_ok() {}
            sleep_interruptible(Duration::from_millis(500), &stop_worker);
            continue;
        };

        let _ = stream.set_read_timeout(Some(Duration::from_millis(40)));
        let _ = stream.set_nodelay(true);

        let Ok((mut ws, _)) = client(url.as_str(), stream) else {
            while rx.try_recv().is_ok() {}
            sleep_interruptible(Duration::from_millis(500), &stop_worker);
            continue;
        };

        connected.store(true, Ordering::SeqCst);

        while !stop_worker.load(Ordering::SeqCst) {
            while let Ok(msg) = rx.try_recv() {
                if ws.send(Message::Text(msg)).is_err() {
                    connected.store(false, Ordering::SeqCst);
                    break;
                }
            }
            if !connected.load(Ordering::SeqCst) {
                break;
            }

            match ws.read() {
                Ok(Message::Text(text)) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&text) {
                        handle_app_command(&val, &paused, &emergency_stopped);
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(ref e))
                    if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(_) => break,
            }
        }

        let _ = ws.close(None);
        connected.store(false, Ordering::SeqCst);
        if !stop_worker.load(Ordering::SeqCst) {
            sleep_interruptible(Duration::from_millis(500), &stop_worker);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Instant;
    use tungstenite::accept;

    fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if pred() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        pred()
    }

    #[test]
    fn disabled_client_is_noop() {
        let client = IpcClient::disabled();
        assert!(!client.is_connected());
        assert!(!client.is_paused());
        assert!(!client.is_emergency_stopped());
        client.emit_cursor_move(10, 20, None, Some("Test"));
        client.emit_cursor_click(10, 20, "left", false);
        client.emit_keyboard_activity("Saisie (4 caractères)");
        client.emit_action_log("get_ui_tree", "Snapshot", 42);
    }

    #[test]
    fn emits_events_and_receives_commands_over_local_websocket() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut ws = accept(stream).expect("ws handshake");

            let mut received = Vec::new();
            for _ in 0..4 {
                let Message::Text(txt) = ws.read().expect("read event") else {
                    panic!("expected text message");
                };
                received.push(serde_json::from_str::<Value>(&txt).expect("valid json"));
            }

            ws.send(Message::Text(
                json!({ "type": "set_paused", "paused": true }).to_string(),
            ))
            .expect("send pause");
            thread::sleep(Duration::from_millis(80));
            ws.send(Message::Text(
                json!({ "type": "set_paused", "paused": false }).to_string(),
            ))
            .expect("send resume");
            ws.send(Message::Text(
                json!({ "type": "emergency_stop", "reason": "Ctrl+Alt+Esc" }).to_string(),
            ))
            .expect("send emergency_stop");
            thread::sleep(Duration::from_millis(80));
            received
        });

        let client = IpcClient::start(ws_url);
        assert!(wait_until(Duration::from_secs(2), || client.is_connected()));

        client.emit_cursor_move(
            200,
            120,
            Some(Rect {
                x: 180,
                y: 100,
                w: 40,
                h: 40,
            }),
            Some("Clic : Enregistrer"),
        );
        client.emit_cursor_click(200, 120, "left", false);
        client.emit_keyboard_activity("Saisie (5 caractères)");
        client.emit_action_log("click_element", "Clicked [2] \"Enregistrer\"", 18);

        assert!(wait_until(Duration::from_secs(2), || {
            client.is_emergency_stopped()
        }));
        assert!(!client.is_paused());

        let events = server.join().expect("server thread");
        assert_eq!(events[0]["type"], "cursor_move");
        assert_eq!(events[0]["x"], 200);
        assert_eq!(events[0]["target_bounds"]["w"], 40);
        assert_eq!(events[1]["type"], "cursor_click");
        assert_eq!(events[1]["button"], "left");
        assert_eq!(events[2]["type"], "keyboard_activity");
        assert_eq!(events[3]["type"], "action_log");
        assert_eq!(events[3]["estimated_tokens"], 18);
        assert_eq!(events[3]["estimated_tokens_saved"], 1482);
    }
}
