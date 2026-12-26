//! Client WebSocket IPC local entre `core/mcp-server` et `app/` (`ws://127.0.0.1:47890`).
//!
//! Implémente le contrat défini dans `protocol/ipc-events.ts` :
//! - Envoi (`CoreToAppEvent`) : `cursor_move`, `cursor_click`, `keyboard_activity`, `permission_request`, `action_log`.
//! - Réception (`AppToCoreCommand`) : `permission_response`, `emergency_stop`, `set_paused`.
//!
//! Sécurité (A3) :
//! - Toute action sensible demande une permission explicite (`permission_request`) et bloque
//!   jusqu'à `permission_response` (fail-closed si `app/` n'est pas connectée).
//! - `emergency_stop` révoque les autorisations de session et débloque instantanément (< 50 ms)
//!   toute demande de permission en attente.

use noname_protocol::Rect;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tungstenite::{client, Message};

pub const DEFAULT_IPC_URL: &str = "ws://127.0.0.1:47890";
pub const DEFAULT_PERMISSION_TIMEOUT: Duration = Duration::from_secs(60);
const SCREENSHOT_BASELINE_TOKENS: usize = 1500;

#[derive(Debug, Clone, Copy)]
struct PermissionDecision {
    granted: bool,
    remember_for_session: bool,
}

type PendingMap = Arc<Mutex<HashMap<String, Sender<PermissionDecision>>>>;

pub struct IpcClient {
    outbound: Option<Sender<String>>,
    require_permissions: bool,
    connected: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    emergency_stopped: Arc<AtomicBool>,
    emergency_return_pending: Arc<AtomicBool>,
    emergency_reason: Arc<Mutex<Option<String>>>,
    pending_permissions: PendingMap,
    session_grants: Arc<Mutex<HashSet<String>>>,
    next_request_id: AtomicU64,
    stop_worker: Arc<AtomicBool>,
}

pub(crate) fn resolve_cluser_app_candidates(
    current_exe: Option<&std::path::Path>,
) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(custom) = std::env::var("CLUSER_APP_BIN") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            out.push(std::path::PathBuf::from(trimmed));
        }
    }
    if let Some(exe) = current_exe {
        if let Some(dir) = exe.parent() {
            #[cfg(target_os = "windows")]
            {
                out.push(dir.join("Cluser.exe"));
                out.push(dir.join("noname-desktop-app.exe"));
                if let Some(parent) = dir.parent() {
                    out.push(parent.join("Cluser.exe"));
                    out.push(parent.join("noname-desktop-app.exe"));
                }
            }
            #[cfg(target_os = "macos")]
            {
                if let Some(contents_dir) = dir.parent() {
                    out.push(contents_dir.join("MacOS").join("Cluser"));
                    out.push(contents_dir.join("MacOS").join("noname-desktop-app"));
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let base = std::path::PathBuf::from(local_app_data).join("Cluser");
            out.push(base.join("Cluser.exe"));
            out.push(base.join("noname-desktop-app.exe"));
        }
        if let Ok(program_files) = std::env::var("ProgramFiles") {
            let base = std::path::PathBuf::from(program_files).join("Cluser");
            out.push(base.join("Cluser.exe"));
            out.push(base.join("noname-desktop-app.exe"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        out.push(std::path::PathBuf::from(
            "/Applications/Cluser.app/Contents/MacOS/Cluser",
        ));
        out.push(std::path::PathBuf::from(
            "/Applications/Cluser.app/Contents/MacOS/noname-desktop-app",
        ));
    }
    out
}

#[cfg(not(test))]
fn try_auto_wake_cluser_background(url: &str) {
    if url != DEFAULT_IPC_URL {
        return;
    }
    let disabled = std::env::var("CLUSER_NO_AUTO_WAKE")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    if disabled {
        return;
    }
    if let Ok(addr) = "127.0.0.1:47890".parse() {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(80)).is_ok() {
            return;
        }
    }
    let current_exe = std::env::current_exe().ok();
    for candidate in resolve_cluser_app_candidates(current_exe.as_deref()) {
        if candidate.is_file() {
            let _ = std::process::Command::new(&candidate)
                .arg("--background")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            return;
        }
    }
}

#[cfg(test)]
fn try_auto_wake_cluser_background(_url: &str) {}

impl IpcClient {
    pub fn disabled() -> Self {
        Self {
            outbound: None,
            require_permissions: false,
            connected: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
            emergency_stopped: Arc::new(AtomicBool::new(false)),
            emergency_return_pending: Arc::new(AtomicBool::new(false)),
            emergency_reason: Arc::new(Mutex::new(None)),
            pending_permissions: Arc::new(Mutex::new(HashMap::new())),
            session_grants: Arc::new(Mutex::new(HashSet::new())),
            next_request_id: AtomicU64::new(1),
            stop_worker: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn start(url: String) -> Self {
        try_auto_wake_cluser_background(&url);
        let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let emergency_stopped = Arc::new(AtomicBool::new(false));
        let emergency_return_pending = Arc::new(AtomicBool::new(false));
        let emergency_reason = Arc::new(Mutex::new(None));
        let pending_permissions: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let session_grants = Arc::new(Mutex::new(HashSet::new()));
        let stop_worker = Arc::new(AtomicBool::new(false));

        let ctx = WorkerContext {
            url,
            rx,
            connected: Arc::clone(&connected),
            paused: Arc::clone(&paused),
            emergency_stopped: Arc::clone(&emergency_stopped),
            emergency_return_pending: Arc::clone(&emergency_return_pending),
            emergency_reason: Arc::clone(&emergency_reason),
            pending_permissions: Arc::clone(&pending_permissions),
            session_grants: Arc::clone(&session_grants),
            stop_worker: Arc::clone(&stop_worker),
        };

        let _ = thread::Builder::new()
            .name("mcp-ipc-client".into())
            .spawn(move || run_worker(ctx));

        Self {
            outbound: Some(tx),
            require_permissions: true,
            connected,
            paused,
            emergency_stopped,
            emergency_return_pending,
            emergency_reason,
            pending_permissions,
            session_grants,
            next_request_id: AtomicU64::new(1),
            stop_worker,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn is_emergency_stopped(&self) -> bool {
        self.emergency_stopped.load(Ordering::SeqCst)
    }

    pub fn take_emergency_desktop_return_pending(&self) -> bool {
        self.emergency_return_pending.swap(false, Ordering::SeqCst)
    }

    pub fn check_execution_allowed(&self) -> Result<(), String> {
        if self.is_emergency_stopped() {
            let reason = self
                .emergency_reason
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or_else(|| "Arrêt d'urgence déclenché".into());
            return Err(format!(
                "Exécution interrompue par arrêt d'urgence ({reason})"
            ));
        }
        if self.is_paused() {
            return Err("Exécution en pause par l'utilisateur".into());
        }
        Ok(())
    }

    pub fn request_permission(
        &self,
        scope: &str,
        tool_name: &str,
        description: &str,
        timeout: Duration,
    ) -> Result<(), String> {
        self.check_execution_allowed()?;
        if !self.require_permissions {
            return Ok(());
        }
        self.send_permission_prompt(scope, tool_name, description, timeout, true)
    }

    /// Confirmation interactive fraîche obligatoire pour une action critique (paiement, suppression…) :
    /// ignore toute autorisation de session et refuse même en mode `--no-ipc`.
    pub fn request_explicit_confirmation(
        &self,
        scope: &str,
        tool_name: &str,
        description: &str,
        timeout: Duration,
    ) -> Result<(), String> {
        self.check_execution_allowed()?;
        if !self.require_permissions {
            return Err(format!(
                "Action critique '{tool_name}' bloquée sans confirmation utilisateur interactive (désactivée en mode --no-ipc)."
            ));
        }
        self.send_permission_prompt(scope, tool_name, description, timeout, false)
    }

    fn send_permission_prompt(
        &self,
        scope: &str,
        tool_name: &str,
        description: &str,
        timeout: Duration,
        allow_session_cache: bool,
    ) -> Result<(), String> {
        if !self.is_connected() {
            return Err(format!(
                "Application Cluser non connectée ({DEFAULT_IPC_URL}) : impossible de valider la permission '{scope}' pour '{tool_name}'. Ouvre Cluser (`Cluser --background`) ou passe --no-ipc."
            ));
        }

        if allow_session_cache
            && self
                .session_grants
                .lock()
                .map(|g| g.contains(scope))
                .unwrap_or(false)
        {
            return Ok(());
        }

        let req_num = self.next_request_id.fetch_add(1, Ordering::SeqCst);
        let request_id = format!("req-{}-{req_num}", now_ms());
        let (tx, rx) = mpsc::channel::<PermissionDecision>();

        if let Ok(mut pending) = self.pending_permissions.lock() {
            pending.insert(request_id.clone(), tx);
        }

        let payload = json!({
            "type": "permission_request",
            "request_id": request_id,
            "scope": scope,
            "description": description,
            "tool_name": tool_name,
        });
        let sent = self
            .outbound
            .as_ref()
            .is_some_and(|out| out.send(payload.to_string()).is_ok());
        if !sent {
            if let Ok(mut pending) = self.pending_permissions.lock() {
                pending.remove(&request_id);
            }
            return Err(format!(
                "Impossible d'envoyer permission_request pour '{tool_name}' (IPC déconnecté)"
            ));
        }

        match rx.recv_timeout(timeout) {
            Ok(decision) => {
                self.check_execution_allowed()?;
                if decision.granted {
                    if allow_session_cache && decision.remember_for_session {
                        if let Ok(mut grants) = self.session_grants.lock() {
                            grants.insert(scope.to_string());
                        }
                    }
                    Ok(())
                } else {
                    Err(format!(
                        "Action '{tool_name}' refusée par l'utilisateur (scope: {scope})"
                    ))
                }
            }
            Err(_) => {
                if let Ok(mut pending) = self.pending_permissions.lock() {
                    pending.remove(&request_id);
                }
                self.check_execution_allowed()?;
                Err(format!(
                    "Délai dépassé : aucune réponse utilisateur pour '{tool_name}' (scope: {scope})"
                ))
            }
        }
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
        deny_all_pending(&self.pending_permissions);
    }
}

struct WorkerContext {
    url: String,
    rx: Receiver<String>,
    connected: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    emergency_stopped: Arc<AtomicBool>,
    emergency_return_pending: Arc<AtomicBool>,
    emergency_reason: Arc<Mutex<Option<String>>>,
    pending_permissions: PendingMap,
    session_grants: Arc<Mutex<HashSet<String>>>,
    stop_worker: Arc<AtomicBool>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn deny_all_pending(pending_permissions: &PendingMap) {
    if let Ok(mut pending) = pending_permissions.lock() {
        for (_, tx) in pending.drain() {
            let _ = tx.send(PermissionDecision {
                granted: false,
                remember_for_session: false,
            });
        }
    }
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

fn handle_app_command(val: &Value, ctx: &WorkerContext) {
    match val.get("type").and_then(Value::as_str).unwrap_or("") {
        "emergency_stop" => {
            let reason = val
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("Arrêt d'urgence déclenché")
                .to_string();
            if let Ok(mut r) = ctx.emergency_reason.lock() {
                *r = Some(reason);
            }
            ctx.emergency_stopped.store(true, Ordering::SeqCst);
            ctx.emergency_return_pending.store(true, Ordering::SeqCst);
            if let Ok(mut grants) = ctx.session_grants.lock() {
                grants.clear();
            }
            deny_all_pending(&ctx.pending_permissions);
        }
        "set_paused" => {
            if let Some(p) = val.get("paused").and_then(Value::as_bool) {
                ctx.paused.store(p, Ordering::SeqCst);
                if !p {
                    ctx.emergency_stopped.store(false, Ordering::SeqCst);
                    ctx.emergency_return_pending.store(false, Ordering::SeqCst);
                    if let Ok(mut r) = ctx.emergency_reason.lock() {
                        *r = None;
                    }
                }
            }
        }
        "permission_response" => {
            let Some(request_id) = val.get("request_id").and_then(Value::as_str) else {
                return;
            };
            let granted = val.get("granted").and_then(Value::as_bool).unwrap_or(false);
            let remember_for_session = val
                .get("remember_for_session")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let waiter = ctx
                .pending_permissions
                .lock()
                .ok()
                .and_then(|mut pending| pending.remove(request_id));
            if let Some(tx) = waiter {
                let _ = tx.send(PermissionDecision {
                    granted,
                    remember_for_session,
                });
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

fn run_worker(ctx: WorkerContext) {
    while !ctx.stop_worker.load(Ordering::SeqCst) {
        let Some(host_port) = parse_host_port(&ctx.url) else {
            return;
        };
        let Ok(mut addrs) = host_port.to_socket_addrs() else {
            sleep_interruptible(Duration::from_millis(500), &ctx.stop_worker);
            continue;
        };
        let Some(addr) = addrs.next() else {
            sleep_interruptible(Duration::from_millis(500), &ctx.stop_worker);
            continue;
        };

        let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
            while ctx.rx.try_recv().is_ok() {}
            sleep_interruptible(Duration::from_millis(500), &ctx.stop_worker);
            continue;
        };

        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_nodelay(true);

        let Ok((mut ws, _)) = client(ctx.url.as_str(), stream) else {
            while ctx.rx.try_recv().is_ok() {}
            sleep_interruptible(Duration::from_millis(500), &ctx.stop_worker);
            continue;
        };
        let _ = ws
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(20)));

        ctx.connected.store(true, Ordering::SeqCst);

        while !ctx.stop_worker.load(Ordering::SeqCst) {
            while let Ok(msg) = ctx.rx.try_recv() {
                if ws.send(Message::Text(msg)).is_err() {
                    ctx.connected.store(false, Ordering::SeqCst);
                    break;
                }
            }
            if !ctx.connected.load(Ordering::SeqCst) {
                break;
            }

            match ws.read() {
                Ok(Message::Text(text)) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&text) {
                        handle_app_command(&val, &ctx);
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
        ctx.connected.store(false, Ordering::SeqCst);
        deny_all_pending(&ctx.pending_permissions);
        if !ctx.stop_worker.load(Ordering::SeqCst) {
            sleep_interruptible(Duration::from_millis(500), &ctx.stop_worker);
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

    fn spawn_ephemeral_ws_server<F, R>(handler: F) -> (String, thread::JoinHandle<R>)
    where
        F: FnOnce(tungstenite::WebSocket<TcpStream>) -> R + Send + 'static,
        R: Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let ws = accept(stream).expect("ws handshake");
            handler(ws)
        });
        (ws_url, handle)
    }

    #[test]
    fn disabled_client_is_noop() {
        let client = IpcClient::disabled();
        assert!(!client.is_connected());
        assert!(!client.is_paused());
        assert!(!client.is_emergency_stopped());
        assert!(client.check_execution_allowed().is_ok());
        assert!(client
            .request_permission(
                "mouse_keyboard",
                "click_element",
                "test",
                Duration::from_secs(1)
            )
            .is_ok());
        client.emit_cursor_move(10, 20, None, Some("Test"));
        client.emit_cursor_click(10, 20, "left", false);
        client.emit_keyboard_activity("Saisie (4 caractères)");
        client.emit_action_log("get_ui_tree", "Snapshot", 42);
    }

    #[test]
    fn disconnected_enabled_client_fails_closed() {
        let client = IpcClient::start("ws://127.0.0.1:1".into());
        let err = client
            .request_permission(
                "mouse_keyboard",
                "click_element",
                "test",
                Duration::from_millis(500),
            )
            .expect_err("must fail closed when disconnected");
        assert!(err.contains("non connectée"));
    }

    #[test]
    fn emits_events_and_receives_commands_over_local_websocket() {
        let (ws_url, server) = spawn_ephemeral_ws_server(|mut ws| {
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

    #[test]
    fn permission_request_grants_once_and_denies_when_rejected() {
        let (ws_url, server) = spawn_ephemeral_ws_server(|mut ws| {
            // 1st request -> allow once
            let Message::Text(t1) = ws.read().expect("req 1") else {
                panic!("expected text");
            };
            let v1: Value = serde_json::from_str(&t1).unwrap();
            assert_eq!(v1["type"], "permission_request");
            assert_eq!(v1["scope"], "mouse_keyboard");
            ws.send(Message::Text(
                json!({
                    "type": "permission_response",
                    "request_id": v1["request_id"],
                    "granted": true,
                    "remember_for_session": false
                })
                .to_string(),
            ))
            .unwrap();

            // 2nd request (must prompt again!) -> deny
            let Message::Text(t2) = ws.read().expect("req 2") else {
                panic!("expected text");
            };
            let v2: Value = serde_json::from_str(&t2).unwrap();
            assert_ne!(v1["request_id"], v2["request_id"]);
            ws.send(Message::Text(
                json!({
                    "type": "permission_response",
                    "request_id": v2["request_id"],
                    "granted": false,
                    "remember_for_session": false
                })
                .to_string(),
            ))
            .unwrap();
        });

        let client = IpcClient::start(ws_url);
        assert!(wait_until(Duration::from_secs(2), || client.is_connected()));

        assert!(client
            .request_permission(
                "mouse_keyboard",
                "click_element",
                "first",
                Duration::from_secs(2)
            )
            .is_ok());

        let err = client
            .request_permission(
                "mouse_keyboard",
                "click_element",
                "second",
                Duration::from_secs(2),
            )
            .expect_err("second request should be denied");
        assert!(err.contains("refusée"));

        server.join().expect("server thread");
    }

    #[test]
    fn permission_session_grant_caches_and_emergency_stop_revokes() {
        let (ws_url, server) = spawn_ephemeral_ws_server(|mut ws| {
            // Grant for session
            let Message::Text(t1) = ws.read().expect("req 1") else {
                panic!("expected text");
            };
            let v1: Value = serde_json::from_str(&t1).unwrap();
            ws.send(Message::Text(
                json!({
                    "type": "permission_response",
                    "request_id": v1["request_id"],
                    "granted": true,
                    "remember_for_session": true
                })
                .to_string(),
            ))
            .unwrap();

            // Wait briefly for client to reuse cached grant, then trigger emergency_stop
            thread::sleep(Duration::from_millis(80));
            ws.send(Message::Text(
                json!({ "type": "emergency_stop", "reason": "Ctrl+Alt+Esc" }).to_string(),
            ))
            .unwrap();
            thread::sleep(Duration::from_millis(80));

            // Resume via set_paused(false)
            ws.send(Message::Text(
                json!({ "type": "set_paused", "paused": false }).to_string(),
            ))
            .unwrap();

            // Because emergency_stop revoked session grants, a new request MUST arrive!
            let Message::Text(t2) = ws.read().expect("req 2 after revoke") else {
                panic!("expected text");
            };
            let v2: Value = serde_json::from_str(&t2).unwrap();
            assert_eq!(v2["type"], "permission_request");
            ws.send(Message::Text(
                json!({
                    "type": "permission_response",
                    "request_id": v2["request_id"],
                    "granted": true,
                    "remember_for_session": false
                })
                .to_string(),
            ))
            .unwrap();
        });

        let client = IpcClient::start(ws_url);
        assert!(wait_until(Duration::from_secs(2), || client.is_connected()));

        // 1st asks server and caches for session
        assert!(client
            .request_permission(
                "mouse_keyboard",
                "click_element",
                "first",
                Duration::from_secs(2)
            )
            .is_ok());
        // 2nd uses session cache immediately
        assert!(client
            .request_permission(
                "mouse_keyboard",
                "type_text",
                "cached",
                Duration::from_secs(2)
            )
            .is_ok());

        // Wait for emergency_stop
        assert!(wait_until(Duration::from_secs(2), || {
            client.is_emergency_stopped()
        }));
        assert!(client.check_execution_allowed().is_err());

        // Wait for resume
        assert!(wait_until(Duration::from_secs(2), || {
            !client.is_emergency_stopped()
        }));

        // Must prompt again since session grant was revoked
        assert!(client
            .request_permission(
                "mouse_keyboard",
                "click_element",
                "after resume",
                Duration::from_secs(2)
            )
            .is_ok());

        server.join().expect("server thread");
    }

    #[test]
    fn emergency_stop_unblocks_pending_permission_under_50ms() {
        let (stop_tx, stop_rx) = mpsc::channel::<Instant>();
        let (ws_url, server) = spawn_ephemeral_ws_server(move |mut ws| {
            let Message::Text(txt) = ws.read().expect("read permission_request") else {
                panic!("expected text");
            };
            let v: Value = serde_json::from_str(&txt).unwrap();
            assert_eq!(v["type"], "permission_request");
            let sent_at = Instant::now();
            ws.send(Message::Text(
                json!({ "type": "emergency_stop", "reason": "Ctrl+Alt+Esc" }).to_string(),
            ))
            .unwrap();
            let _ = stop_tx.send(sent_at);
            thread::sleep(Duration::from_millis(80));
        });

        let client = IpcClient::start(ws_url);
        assert!(wait_until(Duration::from_secs(2), || client.is_connected()));

        let err = client
            .request_permission(
                "mouse_keyboard",
                "click_element",
                "blocked",
                Duration::from_secs(5),
            )
            .expect_err("emergency_stop must unblock and deny");
        let returned_at = Instant::now();
        let sent_at = stop_rx.recv().expect("sent timestamp");
        let reaction = returned_at.saturating_duration_since(sent_at);

        assert!(err.contains("arrêt d'urgence"));
        assert!(
            reaction < Duration::from_millis(50),
            "emergency_stop took {reaction:?}, expected < 50ms"
        );

        server.join().expect("server thread");
    }

    #[test]
    fn resolve_cluser_app_candidates_returns_relative_and_standard_paths() {
        let fake_exe = if cfg!(target_os = "windows") {
            std::path::Path::new(r"C:\Program Files\Cluser\resources\noname-mcp-server.exe")
        } else {
            std::path::Path::new("/Applications/Cluser.app/Contents/Resources/noname-mcp-server")
        };
        let candidates = resolve_cluser_app_candidates(Some(fake_exe));
        assert!(!candidates.is_empty());
        assert!(candidates.iter().any(|p| {
            let s = p.to_string_lossy();
            s.contains("Cluser")
        }));
    }
}
