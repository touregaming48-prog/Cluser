mod ipc;
mod security;

use ipc::{IpcClient, DEFAULT_IPC_URL, DEFAULT_PERMISSION_TIMEOUT};
use noname_os_adapter::mock::MockAdapter;
use noname_os_adapter::{
    format_window_list, DesktopAction, MouseButton, OsAdapter, ScrollDirection,
};
use noname_protocol::{
    estimate_tokens, estimate_tokens_saved, format_compact, format_delta, stabilize_ids, Rect,
    UiSnapshot, SCREENSHOT_BASELINE_TOKENS,
};
use security::{check_critical_click, check_sensitive_input_field, LoopBreaker};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::thread;
use std::time::Duration;

const TOOLS_CONTRACT: &str = include_str!("../../../protocol/mcp-tools.json");

struct ServerState {
    adapter: Box<dyn OsAdapter>,
    last_snapshot: Option<UiSnapshot>,
    ipc: IpcClient,
    loop_breaker: LoopBreaker,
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
            loop_breaker: LoopBreaker::default(),
        }
    }

    fn ensure_not_sensitive_target(&mut self, id: Option<u32>) -> Result<(), String> {
        let snap = match &self.last_snapshot {
            Some(s) => s.clone(),
            None => self.adapter.snapshot_active_window(8)?,
        };
        let target = match id {
            Some(target_id) => snap.nodes.iter().find(|n| n.id == target_id),
            None => snap.nodes.iter().find(|n| n.focused),
        };
        if let Some(node) = target {
            if let Some(reason) = check_sensitive_input_field(&node.name) {
                return Err(format!(
                    "Saisie bloquée par sécurité ({reason}) sur le champ [{}] \"{}\". Saisis toi-même tes identifiants ou coordonnées bancaires.",
                    node.id, node.name
                ));
            }
        }
        Ok(())
    }

    fn execute_click(
        &mut self,
        id: u32,
        button: MouseButton,
        button_str: &str,
        double_click: bool,
    ) -> Result<String, String> {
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
        self.ipc.check_execution_allowed()?;
        self.ipc.emit_cursor_click(cx, cy, button_str, double_click);

        self.adapter.click_point(cx, cy, button, double_click)?;
        let summary = format!("Clicked [{id}] \"{}\" at ({cx}, {cy})", node.name);
        Ok(summary)
    }

    fn execute_type_text(
        &mut self,
        id: Option<u32>,
        text: &str,
        clear_first: bool,
        submit: bool,
    ) -> Result<String, String> {
        let count = text.chars().count();
        if let Some(target_id) = id {
            let _ = self.execute_click(target_id, MouseButton::Left, "left", false)?;
            thread::sleep(Duration::from_millis(30));
        }
        self.ipc.check_execution_allowed()?;
        if clear_first {
            self.adapter.press_hotkey(&["Ctrl".into(), "A".into()])?;
            self.adapter.press_hotkey(&["Backspace".into()])?;
        }
        self.ipc
            .emit_keyboard_activity(&format!("Saisie ({count} caractères)"));
        self.adapter.type_text(text, submit)?;
        Ok(format!("Typed {count} chars (submit={submit})"))
    }

    fn execute_scroll(
        &mut self,
        id: Option<u32>,
        dir_str: &str,
        direction: ScrollDirection,
        amount: u32,
    ) -> Result<String, String> {
        let target = if let Some(target_id) = id {
            let snap = match &self.last_snapshot {
                Some(s) => s.clone(),
                None => self.adapter.snapshot_active_window(8)?,
            };
            let node = snap
                .nodes
                .iter()
                .find(|n| n.id == target_id)
                .ok_or_else(|| format!("Element id={target_id} not found in current UI tree"))?;
            Some(node.bounds)
        } else {
            None
        };
        if let Some(bounds) = target {
            let (cx, cy) = bounds.center();
            self.ipc
                .emit_cursor_move(cx, cy, Some(bounds), Some(&format!("Scroll : {dir_str}")));
        }
        self.adapter.scroll(target, direction, amount)?;
        Ok(format!("Scrolled {dir_str} by {amount}"))
    }

    fn execute_hotkey(&mut self, keys: &[String]) -> Result<String, String> {
        let joined = keys.join("+");
        self.ipc
            .emit_keyboard_activity(&format!("Raccourci : {joined}"));
        self.adapter.press_hotkey(keys)?;
        Ok(format!("Pressed hotkey: {joined}"))
    }

    fn execute_wait_ms(&self, ms: u64) -> Result<String, String> {
        let capped = ms.min(10_000);
        let step = Duration::from_millis(20);
        let mut remaining = Duration::from_millis(capped);
        while !remaining.is_zero() {
            self.ipc.check_execution_allowed()?;
            let slice = remaining.min(step);
            thread::sleep(slice);
            remaining = remaining.saturating_sub(slice);
        }
        self.ipc.check_execution_allowed()?;
        Ok(format!("Waited {capped}ms"))
    }

    fn parse_scroll_direction(dir_str: &str) -> Result<ScrollDirection, String> {
        match dir_str {
            "up" => Ok(ScrollDirection::Up),
            "down" => Ok(ScrollDirection::Down),
            "left" => Ok(ScrollDirection::Left),
            "right" => Ok(ScrollDirection::Right),
            other => Err(format!(
                "Invalid scroll direction '{other}' (expected up|down|left|right)"
            )),
        }
    }

    fn parse_button(args: &Value) -> (MouseButton, &'static str) {
        match args.get("button").and_then(Value::as_str).unwrap_or("left") {
            "right" => (MouseButton::Right, "right"),
            "middle" => (MouseButton::Middle, "middle"),
            _ => (MouseButton::Left, "left"),
        }
    }

    fn handle_tool_call(&mut self, name: &str, args: &Value) -> Result<String, String> {
        self.ipc.check_execution_allowed()?;
        self.loop_breaker.record_and_check(name, args)?;

        match name {
            "list_windows" => {
                let windows = self.adapter.list_windows()?;
                let rendered = format_window_list(&windows);
                let est = estimate_tokens(&rendered);
                let summary = format!("Liste de {} fenêtres visibles", windows.len());
                self.ipc.emit_action_log("list_windows", &summary, est);
                Ok(format!("{rendered}\n[tokens≈{est}]"))
            }
            "get_ui_tree" => {
                let diff_only = args
                    .get("diff_only")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let max_depth = args.get("max_depth").and_then(Value::as_u64).unwrap_or(8) as usize;
                let window_id = args
                    .get("window_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let filter = args
                    .get("filter")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let mut snap = match window_id {
                    Some(wid) => self.adapter.snapshot_window(wid, max_depth)?,
                    None => self.adapter.snapshot_active_window(max_depth)?,
                };
                if let Some(prev) = &self.last_snapshot {
                    if prev.window_id == snap.window_id {
                        stabilize_ids(prev, &mut snap);
                    }
                }
                let rendered = if let Some(q) = filter {
                    let ql = q.to_lowercase();
                    let filtered = UiSnapshot {
                        window_id: snap.window_id.clone(),
                        window_title: snap.window_title.clone(),
                        bounds: snap.bounds,
                        nodes: snap
                            .nodes
                            .iter()
                            .filter(|n| {
                                n.focused
                                    || n.name.to_lowercase().contains(&ql)
                                    || n.value
                                        .as_deref()
                                        .is_some_and(|v| v.to_lowercase().contains(&ql))
                                    || n.role.as_short().contains(&ql)
                            })
                            .cloned()
                            .collect(),
                    };
                    format!("FILTER \"{q}\"\n{}", format_compact(&filtered))
                } else {
                    match (&self.last_snapshot, diff_only) {
                        (Some(prev), true) => format_delta(prev, &snap),
                        _ => format_compact(&snap),
                    }
                };
                let est = estimate_tokens(&rendered);
                let saved = estimate_tokens_saved(est);
                let summary = match filter {
                    Some(q) => format!(
                        "Snapshot filtré \"{q}\" sur \"{}\" ({} nœuds)",
                        snap.window_title,
                        snap.nodes.len()
                    ),
                    None => format!(
                        "Snapshot \"{}\" ({} nœuds)",
                        snap.window_title,
                        snap.nodes.len()
                    ),
                };
                self.ipc.emit_action_log("get_ui_tree", &summary, est);
                self.last_snapshot = Some(snap);
                Ok(format!("{rendered}\n[tokens≈{est}, saved≈{saved}]"))
            }
            "get_region_screenshot" => {
                let region =
                    if let Some(id) = args.get("id").and_then(Value::as_u64) {
                        let id = id as u32;
                        let snap = match &self.last_snapshot {
                            Some(s) => s.clone(),
                            None => self.adapter.snapshot_active_window(8)?,
                        };
                        let node = snap.nodes.iter().find(|n| n.id == id).ok_or_else(|| {
                            format!("Element id={id} not found in current UI tree")
                        })?;
                        node.bounds
                    } else {
                        let x = args.get("x").and_then(Value::as_i64).ok_or_else(|| {
                            "Missing required field: id or (x, y, w, h)".to_string()
                        })? as i32;
                        let y = args
                            .get("y")
                            .and_then(Value::as_i64)
                            .ok_or_else(|| "Missing required integer field: y".to_string())?
                            as i32;
                        let w = args
                            .get("w")
                            .and_then(Value::as_u64)
                            .ok_or_else(|| "Missing required integer field: w".to_string())?
                            as u32;
                        let h = args
                            .get("h")
                            .and_then(Value::as_u64)
                            .ok_or_else(|| "Missing required integer field: h".to_string())?
                            as u32;
                        Rect { x, y, w, h }
                    };
                let cap = self.adapter.capture_region(region)?;
                let summary = format!(
                    "Capture zone {}x{} ({},{})",
                    cap.width, cap.height, region.x, region.y
                );
                self.ipc
                    .emit_action_log("get_region_screenshot", &summary, 250);
                Ok(format!(
                    "REGION {}x{} {}\ndata:{};base64,{}",
                    cap.width, cap.height, cap.mime_type, cap.mime_type, cap.base64_data
                ))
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
                let (button, button_str) = Self::parse_button(args);

                let snap = match &self.last_snapshot {
                    Some(s) => s.clone(),
                    None => self.adapter.snapshot_active_window(8)?,
                };
                let node = snap
                    .nodes
                    .iter()
                    .find(|n| n.id == id)
                    .ok_or_else(|| format!("Element id={id} not found in current UI tree"))?;
                if let Some(reason) = check_critical_click(&node.role, &node.name) {
                    let desc = format!(
                        "⚠️ Action critique ({reason}) : cliquer sur [{id}] \"{}\"",
                        node.name
                    );
                    self.ipc.request_explicit_confirmation(
                        "mouse_keyboard",
                        "click_element",
                        &desc,
                        DEFAULT_PERMISSION_TIMEOUT,
                    )?;
                } else {
                    let desc = format!("Cliquer sur [{id}] \"{}\"", node.name);
                    self.ipc.request_permission(
                        "mouse_keyboard",
                        "click_element",
                        &desc,
                        DEFAULT_PERMISSION_TIMEOUT,
                    )?;
                }
                let summary = self.execute_click(id, button, button_str, double_click)?;
                self.ipc.emit_action_log("click_element", &summary, 18);
                Ok(summary)
            }
            "type_text" => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing required string field: text".to_string())?;
                let id = args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);
                let clear_first = args
                    .get("clear_first")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.ensure_not_sensitive_target(id)?;
                let count = text.chars().count();
                let desc = format!("Saisir {count} caractères (submit={submit})");
                self.ipc.request_permission(
                    "mouse_keyboard",
                    "type_text",
                    &desc,
                    DEFAULT_PERMISSION_TIMEOUT,
                )?;
                let summary = self.execute_type_text(id, text, clear_first, submit)?;
                self.ipc.emit_action_log("type_text", &summary, 16);
                Ok(summary)
            }
            "scroll_element" => {
                let dir_str = args
                    .get("direction")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing required string field: direction".to_string())?;
                let direction = Self::parse_scroll_direction(dir_str)?;
                let amount = args.get("amount").and_then(Value::as_u64).unwrap_or(3) as u32;
                let id = args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                let desc = format!("Défiler {dir_str} (×{amount})");
                self.ipc.request_permission(
                    "mouse_keyboard",
                    "scroll_element",
                    &desc,
                    DEFAULT_PERMISSION_TIMEOUT,
                )?;
                let summary = self.execute_scroll(id, dir_str, direction, amount)?;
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
                let desc = format!("Exécuter le raccourci {joined}");
                self.ipc.request_permission(
                    "mouse_keyboard",
                    "press_hotkey",
                    &desc,
                    DEFAULT_PERMISSION_TIMEOUT,
                )?;
                let summary = self.execute_hotkey(&keys)?;
                self.ipc.emit_action_log("press_hotkey", &summary, 12);
                Ok(summary)
            }
            "batch_actions" => {
                let actions = args
                    .get("actions")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "Missing required array field: actions".to_string())?;
                if actions.is_empty() || actions.len() > 10 {
                    return Err(format!(
                        "batch_actions expects 1..=10 actions (got {})",
                        actions.len()
                    ));
                }

                let mut parsed: Vec<(&str, Value)> = Vec::with_capacity(actions.len());
                let mut needs_input_perm = false;
                let mut tool_names: Vec<&str> = Vec::with_capacity(actions.len());
                let mut simulated_focus_id: Option<u32> = None;
                for item in actions {
                    let tool = item
                        .get("tool")
                        .and_then(Value::as_str)
                        .ok_or_else(|| "Each batch item requires string field: tool".to_string())?;
                    let sub_args = item.get("args").cloned().unwrap_or_else(|| json!({}));
                    match tool {
                        "click_element" => {
                            needs_input_perm = true;
                            if let Some(id) = sub_args.get("id").and_then(Value::as_u64) {
                                let id = id as u32;
                                simulated_focus_id = Some(id);
                                if let Some(node) = self
                                    .last_snapshot
                                    .as_ref()
                                    .and_then(|s| s.nodes.iter().find(|n| n.id == id))
                                {
                                    if check_critical_click(&node.role, &node.name).is_some() {
                                        return Err("Action critique détectée dans batch_actions : exécute ce clic séparément pour confirmation explicite.".into());
                                    }
                                }
                            }
                        }
                        "type_text" => {
                            needs_input_perm = true;
                            let target_id = sub_args
                                .get("id")
                                .and_then(Value::as_u64)
                                .map(|v| v as u32)
                                .or(simulated_focus_id);
                            self.ensure_not_sensitive_target(target_id)?;
                        }
                        "press_hotkey" | "scroll_element" => {
                            needs_input_perm = true;
                        }
                        "wait_ms" => {}
                        other => {
                            return Err(format!("Unsupported tool '{other}' inside batch_actions"));
                        }
                    }
                    tool_names.push(tool);
                    parsed.push((tool, sub_args));
                }

                if needs_input_perm {
                    let desc = format!(
                        "Lot de {} actions ({})",
                        parsed.len(),
                        tool_names.join(" → ")
                    );
                    self.ipc.request_permission(
                        "mouse_keyboard",
                        "batch_actions",
                        &desc,
                        DEFAULT_PERMISSION_TIMEOUT,
                    )?;
                }

                let mut step_logs = Vec::with_capacity(parsed.len());
                for (tool, sub_args) in &parsed {
                    self.ipc.check_execution_allowed()?;
                    let line = match *tool {
                        "click_element" => {
                            let id =
                                sub_args.get("id").and_then(Value::as_u64).ok_or_else(|| {
                                    "Missing required integer field: id".to_string()
                                })? as u32;
                            let double_click = sub_args
                                .get("double_click")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let (button, button_str) = Self::parse_button(sub_args);
                            self.execute_click(id, button, button_str, double_click)?
                        }
                        "type_text" => {
                            let text = sub_args
                                .get("text")
                                .and_then(Value::as_str)
                                .ok_or_else(|| "Missing required string field: text".to_string())?;
                            let id = sub_args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                            let submit = sub_args
                                .get("submit")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let clear_first = sub_args
                                .get("clear_first")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            self.execute_type_text(id, text, clear_first, submit)?
                        }
                        "scroll_element" => {
                            let dir_str = sub_args
                                .get("direction")
                                .and_then(Value::as_str)
                                .ok_or_else(|| {
                                    "Missing required string field: direction".to_string()
                                })?;
                            let direction = Self::parse_scroll_direction(dir_str)?;
                            let amount =
                                sub_args.get("amount").and_then(Value::as_u64).unwrap_or(3) as u32;
                            let id = sub_args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                            self.execute_scroll(id, dir_str, direction, amount)?
                        }
                        "press_hotkey" => {
                            let keys: Vec<String> = sub_args
                                .get("keys")
                                .and_then(Value::as_array)
                                .ok_or_else(|| "Missing required array field: keys".to_string())?
                                .iter()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect();
                            self.execute_hotkey(&keys)?
                        }
                        "wait_ms" => {
                            let ms = sub_args.get("ms").and_then(Value::as_u64).unwrap_or(100);
                            self.execute_wait_ms(ms)?
                        }
                        _ => unreachable!(),
                    };
                    step_logs.push(line);
                }

                let mut snap = self.adapter.snapshot_active_window(8)?;
                if let Some(prev) = &self.last_snapshot {
                    stabilize_ids(prev, &mut snap);
                }
                let diff = match &self.last_snapshot {
                    Some(prev) => format_delta(prev, &snap),
                    None => format_compact(&snap),
                };
                self.last_snapshot = Some(snap);

                let body = format!(
                    "BATCH ({} ok): {}\n{diff}",
                    step_logs.len(),
                    step_logs.join(" | ")
                );
                let est = estimate_tokens(&body);
                let saved = (step_logs.len() * SCREENSHOT_BASELINE_TOKENS).saturating_sub(est);
                self.ipc.emit_action_log(
                    "batch_actions",
                    &format!("{} actions exécutées", step_logs.len()),
                    est,
                );
                Ok(format!("{body}\n[tokens≈{est}, saved≈{saved}]"))
            }
            "manage_desktop" => {
                let action_str = args
                    .get("action")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Missing required string field: action".to_string())?;
                let action = match action_str {
                    "create" => DesktopAction::Create,
                    "list" => DesktopAction::List,
                    "switch" => DesktopAction::Switch,
                    "close" => DesktopAction::Close,
                    other => {
                        return Err(format!(
                            "Invalid manage_desktop action '{other}' (expected create|list|switch|close)"
                        ))
                    }
                };
                let desktop_id = args.get("desktop_id").and_then(Value::as_str);
                if action != DesktopAction::List {
                    let desc = match desktop_id {
                        Some(id) => format!("Gérer le bureau dédié ({action_str}: {id})"),
                        None => format!("Gérer le bureau dédié ({action_str})"),
                    };
                    self.ipc.request_permission(
                        "manage_desktop",
                        "manage_desktop",
                        &desc,
                        DEFAULT_PERMISSION_TIMEOUT,
                    )?;
                }
                let out = self.adapter.manage_desktop(action, desktop_id)?;
                let est = estimate_tokens(&out);
                let summary = match desktop_id {
                    Some(id) => format!("manage_desktop {action_str} ({id})"),
                    None => format!("manage_desktop {action_str}"),
                };
                self.ipc.emit_action_log("manage_desktop", &summary, est);
                Ok(format!("{out}\n[tokens≈{est}]"))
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
                let desc = format!("Lancer l'application \"{app_name}\"");
                self.ipc.request_permission(
                    "launch_app",
                    "launch_app",
                    &desc,
                    DEFAULT_PERMISSION_TIMEOUT,
                )?;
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
            // get_ui_tree (1) + permission_request (1) + click_element (3) + type_text (2) + press_hotkey (2) = 9 events
            for _ in 0..9 {
                let Message::Text(txt) = ws.read().expect("read event") else {
                    panic!("expected text frame");
                };
                let val: Value = serde_json::from_str(&txt).expect("valid json");
                let ev_type = val["type"].as_str().unwrap().to_string();
                if ev_type == "permission_request" {
                    ws.send(Message::Text(
                        json!({
                            "type": "permission_response",
                            "request_id": val["request_id"],
                            "granted": true,
                            "remember_for_session": true
                        })
                        .to_string(),
                    ))
                    .expect("send permission_response");
                }
                types.push(ev_type);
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
                "permission_request",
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

    #[test]
    fn denied_permission_and_pause_block_tool_execution() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut ws = accept(stream).expect("ws handshake");

            // Pause agent
            ws.send(Message::Text(
                json!({ "type": "set_paused", "paused": true }).to_string(),
            ))
            .unwrap();
            thread::sleep(Duration::from_millis(80));

            // Resume agent
            ws.send(Message::Text(
                json!({ "type": "set_paused", "paused": false }).to_string(),
            ))
            .unwrap();

            // Expect get_ui_tree action_log, then permission_request for click_element -> deny
            let Message::Text(log_txt) = ws.read().expect("read action_log") else {
                panic!("expected text");
            };
            let log_val: Value = serde_json::from_str(&log_txt).unwrap();
            assert_eq!(log_val["type"], "action_log");

            let Message::Text(perm_txt) = ws.read().expect("read permission_request") else {
                panic!("expected text");
            };
            let perm_val: Value = serde_json::from_str(&perm_txt).unwrap();
            assert_eq!(perm_val["type"], "permission_request");
            ws.send(Message::Text(
                json!({
                    "type": "permission_response",
                    "request_id": perm_val["request_id"],
                    "granted": false,
                    "remember_for_session": false
                })
                .to_string(),
            ))
            .unwrap();
        });

        let ipc = IpcClient::start(ws_url);
        let start = Instant::now();
        while !ipc.is_connected() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ipc.is_connected());

        let mut state = ServerState::new(true, ipc);
        let start = Instant::now();
        while !state.ipc.is_paused() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .is_err());

        let start = Instant::now();
        while state.ipc.is_paused() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .is_ok());

        let err = state
            .handle_tool_call("click_element", &json!({ "id": 2 }))
            .expect_err("denied permission must block click");
        assert!(err.contains("refusée"));

        server.join().expect("server thread");
    }

    #[test]
    fn five_action_batch_scenario_uses_under_400_tokens() {
        let mut state = ServerState::new(true, IpcClient::disabled());
        let snap = state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .expect("initial snapshot");
        let batch = state
            .handle_tool_call(
                "batch_actions",
                &json!({
                    "actions": [
                        { "tool": "click_element", "args": { "id": 1 } },
                        { "tool": "type_text", "args": { "text": "Salut" } },
                        { "tool": "wait_ms", "args": { "ms": 10 } },
                        { "tool": "click_element", "args": { "id": 2 } },
                        { "tool": "press_hotkey", "args": { "keys": ["Ctrl", "S"] } }
                    ]
                }),
            )
            .expect("batch_actions");
        assert!(batch.contains("BATCH (5 ok)"));
        assert!(batch.contains("Fichier enregistré"));
        let total_tokens = estimate_tokens(&snap) + estimate_tokens(&batch);
        assert!(
            total_tokens < 400,
            "expected < 400 tokens for 5-action scenario, got {total_tokens}"
        );
    }

    #[test]
    fn batch_actions_rejects_empty_too_many_or_unknown_tools() {
        let mut state = ServerState::new(true, IpcClient::disabled());
        assert!(state
            .handle_tool_call("batch_actions", &json!({ "actions": [] }))
            .is_err());
        let eleven: Vec<Value> = (0..11)
            .map(|_| json!({ "tool": "wait_ms", "args": { "ms": 1 } }))
            .collect();
        assert!(state
            .handle_tool_call("batch_actions", &json!({ "actions": eleven }))
            .is_err());
        assert!(state
            .handle_tool_call(
                "batch_actions",
                &json!({ "actions": [{ "tool": "launch_app", "args": { "name": "calc" } }] })
            )
            .is_err());
    }

    #[test]
    fn batch_actions_aborts_on_emergency_stop_during_wait() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut ws = accept(stream).expect("ws handshake");
            let Message::Text(txt) = ws.read().expect("read permission_request") else {
                panic!("expected text");
            };
            let v: Value = serde_json::from_str(&txt).unwrap();
            assert_eq!(v["type"], "permission_request");
            assert_eq!(v["tool_name"], "batch_actions");
            ws.send(Message::Text(
                json!({
                    "type": "permission_response",
                    "request_id": v["request_id"],
                    "granted": true,
                    "remember_for_session": false
                })
                .to_string(),
            ))
            .unwrap();
            thread::sleep(Duration::from_millis(25));
            ws.send(Message::Text(
                json!({ "type": "emergency_stop", "reason": "Ctrl+Alt+Esc" }).to_string(),
            ))
            .unwrap();
            thread::sleep(Duration::from_millis(60));
        });

        let ipc = IpcClient::start(ws_url);
        let start = Instant::now();
        while !ipc.is_connected() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ipc.is_connected());

        let mut state = ServerState::new(true, ipc);
        let t0 = Instant::now();
        let err = state
            .handle_tool_call(
                "batch_actions",
                &json!({
                    "actions": [
                        { "tool": "wait_ms", "args": { "ms": 2000 } },
                        { "tool": "click_element", "args": { "id": 2 } }
                    ]
                }),
            )
            .expect_err("batch must abort on emergency_stop");
        let elapsed = t0.elapsed();
        assert!(err.contains("arrêt d'urgence"));
        assert!(
            elapsed < Duration::from_millis(300),
            "batch took {elapsed:?} to abort"
        );
        server.join().expect("server thread");
    }

    #[test]
    fn manage_desktop_lifecycle_works_and_protects_last_desktop() {
        let mut state = ServerState::new(true, IpcClient::disabled());
        let listed = state
            .handle_tool_call("manage_desktop", &json!({ "action": "list" }))
            .expect("list");
        assert!(listed.contains("DESKTOPS (1)"));
        assert!(listed.contains("desktop-1"));

        let created = state
            .handle_tool_call("manage_desktop", &json!({ "action": "create" }))
            .expect("create");
        assert!(created.contains("DESKTOPS (2)"));
        assert!(created.contains("(desktop-2) *"));

        let switched = state
            .handle_tool_call(
                "manage_desktop",
                &json!({ "action": "switch", "desktop_id": "desktop-1" }),
            )
            .expect("switch");
        assert!(switched.contains("(desktop-1) *"));

        let closed = state
            .handle_tool_call(
                "manage_desktop",
                &json!({ "action": "close", "desktop_id": "desktop-2" }),
            )
            .expect("close");
        assert!(closed.contains("DESKTOPS (1)"));

        let err = state
            .handle_tool_call("manage_desktop", &json!({ "action": "close" }))
            .expect_err("must not close last desktop");
        assert!(err.contains("dernier bureau"));
    }

    #[test]
    fn manage_desktop_requires_permission_for_mutating_actions_but_allows_list() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut ws = accept(stream).expect("ws handshake");

            // list -> only action_log (no permission_request)
            let Message::Text(log_txt) = ws.read().expect("read action_log") else {
                panic!("expected text");
            };
            let log_val: Value = serde_json::from_str(&log_txt).unwrap();
            assert_eq!(log_val["type"], "action_log");
            assert_eq!(log_val["tool"], "manage_desktop");

            // create -> permission_request with scope "manage_desktop" -> deny
            let Message::Text(perm_txt) = ws.read().expect("read permission_request") else {
                panic!("expected text");
            };
            let perm_val: Value = serde_json::from_str(&perm_txt).unwrap();
            assert_eq!(perm_val["type"], "permission_request");
            assert_eq!(perm_val["scope"], "manage_desktop");
            ws.send(Message::Text(
                json!({
                    "type": "permission_response",
                    "request_id": perm_val["request_id"],
                    "granted": false,
                    "remember_for_session": false
                })
                .to_string(),
            ))
            .unwrap();
        });

        let ipc = IpcClient::start(ws_url);
        let start = Instant::now();
        while !ipc.is_connected() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ipc.is_connected());

        let mut state = ServerState::new(true, ipc);
        assert!(state
            .handle_tool_call("manage_desktop", &json!({ "action": "list" }))
            .is_ok());

        let err = state
            .handle_tool_call("manage_desktop", &json!({ "action": "create" }))
            .expect_err("create must be denied");
        assert!(err.contains("refusée"));

        server.join().expect("server thread");
    }

    #[test]
    fn get_ui_tree_filter_reduces_output_while_keeping_clickable_ids() {
        let mut state = ServerState::new(true, IpcClient::disabled());
        let filtered = state
            .handle_tool_call("get_ui_tree", &json!({ "filter": "enregistrer" }))
            .expect("filtered snapshot");
        assert!(filtered.contains("FILTER \"enregistrer\""));
        assert!(filtered.contains("[2] btn \"Enregistrer\""));

        // Clicking id=2 must still work because full snapshot is preserved in last_snapshot.
        let clicked = state
            .handle_tool_call("click_element", &json!({ "id": 2 }))
            .expect("click filtered id");
        assert!(clicked.contains("Clicked [2] \"Enregistrer\""));
    }

    #[test]
    fn get_region_screenshot_captures_node_and_rejects_oversized() {
        let mut state = ServerState::new(true, IpcClient::disabled());
        state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .expect("snapshot");
        let cap = state
            .handle_tool_call("get_region_screenshot", &json!({ "id": 2 }))
            .expect("capture node");
        assert!(cap.contains("REGION 100x32 image/bmp"));
        assert!(cap.contains("data:image/bmp;base64,"));

        let err = state
            .handle_tool_call(
                "get_region_screenshot",
                &json!({ "x": 0, "y": 0, "w": 1920, "h": 1080 }),
            )
            .expect_err("full screen capture must be rejected");
        assert!(err.contains("Zone trop grande"));
    }

    struct SecurityMockAdapter {
        focused_id: u32,
    }

    impl OsAdapter for SecurityMockAdapter {
        fn snapshot_active_window(&mut self, _max_depth: usize) -> Result<UiSnapshot, String> {
            use noname_protocol::{UiNode, UiRole};
            Ok(UiSnapshot {
                window_id: "sec-checkout".into(),
                window_title: "Paiement sécurisé".into(),
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 1024,
                    h: 768,
                },
                nodes: vec![
                    UiNode {
                        id: 1,
                        role: UiRole::Input,
                        name: "Mot de passe".into(),
                        value: None,
                        enabled: true,
                        focused: self.focused_id == 1,
                        bounds: Rect {
                            x: 100,
                            y: 100,
                            w: 220,
                            h: 32,
                        },
                    },
                    UiNode {
                        id: 2,
                        role: UiRole::Input,
                        name: "Numéro de carte".into(),
                        value: None,
                        enabled: true,
                        focused: self.focused_id == 2,
                        bounds: Rect {
                            x: 100,
                            y: 150,
                            w: 220,
                            h: 32,
                        },
                    },
                    UiNode {
                        id: 3,
                        role: UiRole::Btn,
                        name: "Payer maintenant".into(),
                        value: None,
                        enabled: true,
                        focused: false,
                        bounds: Rect {
                            x: 100,
                            y: 220,
                            w: 160,
                            h: 40,
                        },
                    },
                    UiNode {
                        id: 4,
                        role: UiRole::Btn,
                        name: "Continuer".into(),
                        value: None,
                        enabled: true,
                        focused: false,
                        bounds: Rect {
                            x: 280,
                            y: 220,
                            w: 120,
                            h: 40,
                        },
                    },
                ],
            })
        }

        fn click_point(
            &mut self,
            _x: i32,
            _y: i32,
            _button: MouseButton,
            _double_click: bool,
        ) -> Result<(), String> {
            Ok(())
        }

        fn type_text(&mut self, _text: &str, _submit: bool) -> Result<(), String> {
            Ok(())
        }

        fn press_hotkey(&mut self, _keys: &[String]) -> Result<(), String> {
            Ok(())
        }

        fn scroll(
            &mut self,
            _target: Option<Rect>,
            _direction: ScrollDirection,
            _amount: u32,
        ) -> Result<(), String> {
            Ok(())
        }

        fn launch_app(&mut self, _name: &str, _args: &[String]) -> Result<(), String> {
            Ok(())
        }
    }

    fn security_state(focused_id: u32, ipc: IpcClient) -> ServerState {
        ServerState {
            adapter: Box::new(SecurityMockAdapter { focused_id }),
            last_snapshot: None,
            ipc,
            loop_breaker: LoopBreaker::default(),
        }
    }

    #[test]
    fn blocks_typing_into_password_and_card_fields() {
        let mut state = security_state(1, IpcClient::disabled());
        state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .unwrap();

        // Explicit id -> password field
        let err1 = state
            .handle_tool_call("type_text", &json!({ "id": 1, "text": "hunter2" }))
            .expect_err("password field must be blocked");
        assert!(err1.contains("Saisie bloquée"));
        assert!(!err1.contains("hunter2"));

        // Implicit focused field (id=1)
        let err2 = state
            .handle_tool_call("type_text", &json!({ "text": "hunter2" }))
            .expect_err("focused password field must be blocked");
        assert!(err2.contains("Saisie bloquée"));

        // Inside batch_actions -> card number field
        let err3 = state
            .handle_tool_call(
                "batch_actions",
                &json!({
                    "actions": [
                        { "tool": "click_element", "args": { "id": 2 } },
                        { "tool": "type_text", "args": { "text": "4242" } }
                    ]
                }),
            )
            .expect_err("batch typing into card field must be blocked");
        assert!(err3.contains("Saisie bloquée"));
        assert!(!err3.contains("4242"));
    }

    #[test]
    fn batch_actions_rejects_critical_click() {
        let mut state = security_state(4, IpcClient::disabled());
        state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .unwrap();
        let err = state
            .handle_tool_call(
                "batch_actions",
                &json!({
                    "actions": [
                        { "tool": "click_element", "args": { "id": 3 } }
                    ]
                }),
            )
            .expect_err("critical click in batch must be rejected");
        assert!(err.contains("Action critique"));
    }

    #[test]
    fn critical_click_bypasses_session_grant_and_requires_fresh_confirmation() {
        // Also verify --no-ipc blocks critical clicks outright.
        let mut no_ipc_state = security_state(4, IpcClient::disabled());
        no_ipc_state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .unwrap();
        assert!(no_ipc_state
            .handle_tool_call("click_element", &json!({ "id": 3 }))
            .expect_err("--no-ipc must refuse critical click")
            .contains("confirmation utilisateur interactive"));

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut ws = accept(stream).expect("ws handshake");

            // action_log from get_ui_tree
            let _ = ws.read().unwrap();

            // 1st click ("Continuer") -> grant for session
            let Message::Text(t1) = ws.read().unwrap() else {
                panic!("expected text");
            };
            let v1: Value = serde_json::from_str(&t1).unwrap();
            assert_eq!(v1["type"], "permission_request");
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

            // cursor_move, cursor_click, action_log
            for _ in 0..3 {
                let _ = ws.read().unwrap();
            }

            // 2nd click ("Payer maintenant") MUST prompt again despite session grant!
            let Message::Text(t2) = ws.read().unwrap() else {
                panic!("expected fresh permission_request");
            };
            let v2: Value = serde_json::from_str(&t2).unwrap();
            assert_eq!(v2["type"], "permission_request");
            assert!(v2["description"]
                .as_str()
                .unwrap()
                .contains("Action critique"));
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

        let ipc = IpcClient::start(ws_url);
        let start = Instant::now();
        while !ipc.is_connected() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ipc.is_connected());

        let mut state = security_state(4, ipc);
        state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .unwrap();
        assert!(state
            .handle_tool_call("click_element", &json!({ "id": 4 }))
            .is_ok());
        let err = state
            .handle_tool_call("click_element", &json!({ "id": 3 }))
            .expect_err("denied critical click must fail");
        assert!(err.contains("refusée"));

        server.join().unwrap();
    }

    #[test]
    fn loop_breaker_blocks_fourth_identical_call() {
        let mut state = ServerState::new(true, IpcClient::disabled());
        for _ in 0..3 {
            assert!(state
                .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
                .is_ok());
        }
        let err = state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .expect_err("4th identical call must trip loop breaker");
        assert!(err.contains("Coupe-circuit anti-boucle"));
    }

    #[test]
    fn type_text_never_leaks_secret_in_ipc_or_response() {
        let secret = "SuperSecret_99!";
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let ws_url = format!("ws://127.0.0.1:{port}");

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut ws = accept(stream).expect("ws handshake");
            let mut frames = Vec::new();
            // permission_request, keyboard_activity, action_log
            for _ in 0..3 {
                let Message::Text(txt) = ws.read().unwrap() else {
                    panic!("expected text");
                };
                let v: Value = serde_json::from_str(&txt).unwrap();
                if v["type"] == "permission_request" {
                    ws.send(Message::Text(
                        json!({
                            "type": "permission_response",
                            "request_id": v["request_id"],
                            "granted": true,
                            "remember_for_session": false
                        })
                        .to_string(),
                    ))
                    .unwrap();
                }
                frames.push(txt);
            }
            frames
        });

        let ipc = IpcClient::start(ws_url);
        let start = Instant::now();
        while !ipc.is_connected() && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ipc.is_connected());

        let mut state = ServerState::new(true, ipc);
        let resp = state
            .handle_tool_call("type_text", &json!({ "text": secret }))
            .expect("type_text ok");
        assert!(!resp.contains(secret));

        let frames = server.join().unwrap();
        for frame in frames {
            assert!(
                !frame.contains(secret),
                "secret leaked in IPC frame: {frame}"
            );
        }
    }

    #[test]
    fn list_windows_and_targeted_window_id_snapshot_work() {
        let mut state = ServerState::new(true, IpcClient::disabled());
        let list = state
            .handle_tool_call("list_windows", &json!({}))
            .expect("list_windows ok");
        assert!(list.contains("WINDOWS (2)"));
        assert!(list.contains("[mock-notepad] \"Notepad (Mock)\" (0,0,1280x720) *"));
        assert!(list.contains("[mock-browser] \"Docs - Mock Browser\" (-1280,0,1280x720)"));

        let browser_snap = state
            .handle_tool_call(
                "get_ui_tree",
                &json!({ "window_id": "mock-browser", "diff_only": false }),
            )
            .expect("targeted window snapshot ok");
        assert!(browser_snap.contains("Docs - Mock Browser"));
        assert!(browser_snap.contains("Barre d'adresse"));

        let active_snap = state
            .handle_tool_call("get_ui_tree", &json!({ "diff_only": false }))
            .expect("active window snapshot ok");
        assert!(active_snap.contains("Notepad (Mock)"));

        assert!(state
            .handle_tool_call(
                "get_ui_tree",
                &json!({ "window_id": "nonexistent-window", "diff_only": false }),
            )
            .is_err());
    }
}
