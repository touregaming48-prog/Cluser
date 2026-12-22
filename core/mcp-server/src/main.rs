mod ipc;

use ipc::{IpcClient, DEFAULT_IPC_URL};
use noname_os_adapter::mock::MockAdapter;
use noname_os_adapter::{MouseButton, OsAdapter, ScrollDirection};
use noname_protocol::{estimate_tokens, format_compact, format_delta, UiSnapshot};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::thread;
use std::time::Duration;

const TOOLS_CONTRACT: &str = include_str!("../../../protocol/mcp-tools.json");

struct ServerState {
    adapter: Box<dyn OsAdapter>,
    last_snapshot: Option<UiSnapshot>,
    ipc: IpcClient,
}

impl ServerState {
    fn new(use_mock: bool, ipc: IpcClient) -> Self {
        let adapter: Box<dyn OsAdapter> = if use_mock {
            Box::new(MockAdapter::default())
        } else {
            #[cfg(target_os = "windows")]
            {
                Box::new(noname_os_adapter::windows::WindowsAdapter::default())
            }
            #[cfg(target_os = "macos")]
            {
                Box::new(noname_os_adapter::macos::MacosAdapter::default())
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                Box::new(MockAdapter::default())
            }
        };

        Self {
            adapter,
            last_snapshot: None,
            ipc,
        }
    }

    fn handle_tool_call(&mut self, name: &str, args: &Value) -> Result<String, String> {
        match name {
            "get_ui_tree" => {
                let diff_only = args
                    .get("diff_only")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let max_depth = args.get("max_depth").and_then(Value::as_u64).unwrap_or(8) as usize;
                let snap = self.adapter.snapshot_active_window(max_depth)?;
                let rendered = match (&self.last_snapshot, diff_only) {
                    (Some(prev), true) => format_delta(prev, &snap),
                    _ => format_compact(&snap),
                };
                let est = estimate_tokens(&rendered);
                let summary = format!(
                    "Snapshot \"{}\" ({} nœuds)",
                    snap.window_title,
                    snap.nodes.len()
                );
                self.ipc.emit_action_log("get_ui_tree", &summary, est);
                self.last_snapshot = Some(snap);
                Ok(format!("{rendered}\n[tokens≈{est}]"))
            }
            "click_element" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "Missing required integer field: id".to_string())?
                    as u32;
                let double_click = args
                    .get("double_click")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let (button, button_str) =
                    match args.get("button").and_then(Value::as_str).unwrap_or("left") {
                        "right" => (MouseButton::Right, "right"),
                        "middle" => (MouseButton::Middle, "middle"),
                        _ => (MouseButton::Left, "left"),
                    };

                let snap = match &self.last_snapshot {
                    Some(s) => s.clone(),
                    None => self.adapter.snapshot_active_window(8)?,
                };
                let node = snap
                    .nodes
                    .iter()
                    .find(|n| n.id == id)
                    .ok_or_else(|| format!("Element id={id} not found in current UI tree"))?;
                let (cx, cy) = node.bounds.center();

                let label = format!("Clic : {}", node.name);
                self.ipc
                    .emit_cursor_move(cx, cy, Some(node.bounds), Some(&label));
                if self.ipc.is_connected() {
                    thread::sleep(Duration::from_millis(40));
                }
                self.ipc.emit_cursor_click(cx, cy, button_str, double_click);

                self.adapter.click_point(cx, cy, button, double_click)?;
                let summary = format!("Clicked [{id}] \"{}\" at ({cx}, {cy})", node.name);
                self.ipc.emit_action_log("click_element", &summary, 18);
                Ok(summary)
            }
            "type_text" => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing required string field: text".to_string())?;
                let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);
                let clear_first = args
                    .get("clear_first")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(id) = args.get("id").and_then(Value::as_u64) {
                    let _ = self.handle_tool_call("click_element", &json!({ "id": id }))?;
                    thread::sleep(Duration::from_millis(30));
                }
                if clear_first {
                    self.adapter.press_hotkey(&["Ctrl".into(), "A".into()])?;
                    self.adapter.press_hotkey(&["Backspace".into()])?;
                }
                let count = text.chars().count();
                self.ipc
                    .emit_keyboard_activity(&format!("Saisie ({count} caractères)"));
                self.adapter.type_text(text, submit)?;
                let summary = format!("Typed {count} chars (submit={submit})");
                self.ipc.emit_action_log("type_text", &summary, 16);
                Ok(summary)
            }
            "scroll_element" => {
                let dir_str = args
                    .get("direction")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing required string field: direction".to_string())?;
                let direction = match dir_str {
                    "up" => ScrollDirection::Up,
                    "down" => ScrollDirection::Down,
                    "left" => ScrollDirection::Left,
                    "right" => ScrollDirection::Right,
                    other => {
                        return Err(format!(
                            "Invalid scroll direction '{other}' (expected up|down|left|right)"
                        ))
                    }
                };
                let amount = args.get("amount").and_then(Value::as_u64).unwrap_or(3) as u32;
                let target = if let Some(id) = args.get("id").and_then(Value::as_u64) {
                    let id = id as u32;
                    let snap = match &self.last_snapshot {
                        Some(s) => s.clone(),
                        None => self.adapter.snapshot_active_window(8)?,
                    };
                    let node =
                        snap.nodes.iter().find(|n| n.id == id).ok_or_else(|| {
                            format!("Element id={id} not found in current UI tree")
                        })?;
                    Some(node.bounds)
                } else {
                    None
                };
                if let Some(bounds) = target {
                    let (cx, cy) = bounds.center();
                    self.ipc.emit_cursor_move(
                        cx,
                        cy,
                        Some(bounds),
                        Some(&format!("Scroll : {dir_str}")),
                    );
                }
                self.adapter.scroll(target, direction, amount)?;
                let summary = format!("Scrolled {dir_str} by {amount}");
                self.ipc.emit_action_log("scroll_element", &summary, 14);
                Ok(summary)
            }
            "press_hotkey" => {
                let keys: Vec<String> = args
                    .get("keys")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "Missing required array field: keys".to_string())?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect();
                let joined = keys.join("+");
                self.ipc
                    .emit_keyboard_activity(&format!("Raccourci : {joined}"));
                self.adapter.press_hotkey(&keys)?;
                let summary = format!("Pressed hotkey: {joined}");
                self.ipc.emit_action_log("press_hotkey", &summary, 12);
                Ok(summary)
            }
            "launch_app" => {
                let app_name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing required string field: name".to_string())?;
                let app_args: Vec<String> = args
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default();
                self.adapter.launch_app(app_name, &app_args)?;
                let summary = format!("Launched app: {app_name}");
                self.ipc.emit_action_log("launch_app", &summary, 15);
                Ok(summary)
            }
            other => Err(format!(
                "Tool '{other}' is declared in contract but not wired yet"
            )),
        }
    }
}

fn tools_list_value() -> Value {
    let parsed: Value =
        serde_json::from_str(TOOLS_CONTRACT).expect("valid protocol/mcp-tools.json");
    parsed.get("tools").cloned().unwrap_or_else(|| json!([]))
}

fn parse_ipc_client_from_args(args: &[String]) -> IpcClient {
    if args.iter().any(|a| a == "--no-ipc") {
        return IpcClient::disabled();
    }
    let mut url = std::env::var("NONAME_IPC_URL").unwrap_or_else(|_| DEFAULT_IPC_URL.to_string());
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--ipc" {
            if let Some(val) = iter.next() {
                url = val.clone();
            }
        }
    }
    IpcClient::start(url)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let use_mock = args.iter().any(|a| a == "--mock");
    let ipc = parse_ipc_client_from_args(&args);
    let mut state = ServerState::new(use_mock, ipc);

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let Ok(raw) = line else { break };
        if raw.trim().is_empty() {
            continue;
        }

        let Ok(req) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notifications JSON-RPC (pas d'id) : aucune réponse attendue
        let Some(req_id) = id else {
            continue;
        };

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "noname-mcp-server",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": { "tools": tools_list_value() }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let tool_args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match state.handle_tool_call(tool_name, &tool_args) {
                    Ok(text) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": text }]
                        }
                    }),
                    Err(err) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "isError": true,
                            "content": [{ "type": "text", "text": err }]
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        let _ = writeln!(stdout, "{}", response);
        let _ = stdout.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Instant;
    use tungstenite::{accept, Message};

    #[test]
    fn mock_server_emits_ipc_events_on_tool_calls() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut ws = accept(stream).expect("ws handshake");
            let mut types = Vec::new();
            // get_ui_tree (1) + click_element (3) + type_text (2) + press_hotkey (2) = 8 events
            for _ in 0..8 {
                let Message::Text(txt) = ws.read().expect("read event") else {
                    panic!("expected text frame");
                };
                let val: Value = serde_json::from_str(&txt).expect("valid json");
                types.push(val["type"].as_str().unwrap().to_string());
            }
            types
        });

        let ipc = IpcClient::start(ws_url);
        let start = Instant::now();
        while !ipc.is_connected() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ipc.is_connected());

        let mut state = ServerState::new(true, ipc);
        state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .expect("get_ui_tree");
        state
            .handle_tool_call("click_element", &json!({ "id": 2 }))
            .expect("click_element");
        state
            .handle_tool_call("type_text", &json!({ "text": "hello" }))
            .expect("type_text");
        state
            .handle_tool_call("press_hotkey", &json!({ "keys": ["Ctrl", "S"] }))
            .expect("press_hotkey");

        let types = server.join().expect("server thread");
        assert_eq!(
            types,
            vec![
                "action_log",
                "cursor_move",
                "cursor_click",
                "action_log",
                "keyboard_activity",
                "action_log",
                "keyboard_activity",
                "action_log",
            ]
        );
    }
}
