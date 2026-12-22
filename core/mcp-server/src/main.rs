use noname_os_adapter::mock::MockAdapter;
use noname_os_adapter::{MouseButton, OsAdapter, ScrollDirection};
use noname_protocol::{estimate_tokens, format_compact, format_delta, UiSnapshot};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

const TOOLS_CONTRACT: &str = include_str!("../../../protocol/mcp-tools.json");

struct ServerState {
    adapter: Box<dyn OsAdapter>,
    last_snapshot: Option<UiSnapshot>,
}

impl ServerState {
    fn new(use_mock: bool) -> Self {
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
                let button = match args.get("button").and_then(Value::as_str).unwrap_or("left") {
                    "right" => MouseButton::Right,
                    "middle" => MouseButton::Middle,
                    _ => MouseButton::Left,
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

                // TODO(IPC): émettre `cursor_move` + `cursor_click` vers `app/` (overlay curseur visible)
                self.adapter.click_point(cx, cy, button, double_click)?;
                Ok(format!("Clicked [{id}] \"{}\" at ({cx}, {cy})", node.name))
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
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                if clear_first {
                    self.adapter.press_hotkey(&["Ctrl".into(), "A".into()])?;
                    self.adapter.press_hotkey(&["Backspace".into()])?;
                }
                self.adapter.type_text(text, submit)?;
                Ok(format!(
                    "Typed {} chars (submit={submit})",
                    text.chars().count()
                ))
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
                self.adapter.scroll(target, direction, amount)?;
                Ok(format!("Scrolled {dir_str} by {amount}"))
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
                self.adapter.press_hotkey(&keys)?;
                Ok(format!("Pressed hotkey: {}", keys.join("+")))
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
                Ok(format!("Launched app: {app_name}"))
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

fn main() {
    let use_mock = std::env::args().any(|a| a == "--mock");
    let mut state = ServerState::new(use_mock);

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
