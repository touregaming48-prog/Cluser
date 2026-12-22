use crate::browser_bridge::BrowserBridge;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            byte => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedNode {
    pub id: u32,
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    pub bounds: UiRect,
}

pub struct DesktopExecutor {
    app: AppHandle,
    stop_flag: Arc<AtomicBool>,
    browser: BrowserBridge,
    last_nodes: Vec<CachedNode>,
    last_tree_from_browser: bool,
}

impl DesktopExecutor {
    pub fn new(app: AppHandle, stop_flag: Arc<AtomicBool>, browser: BrowserBridge) -> Self {
        Self {
            app,
            stop_flag,
            browser,
            last_nodes: Vec::new(),
            last_tree_from_browser: false,
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stop_flag.load(Ordering::SeqCst)
    }

    fn show_cursor(&self, x: f64, y: f64, label: &str, bounds: Option<UiRect>) {
        if let Some(overlay) = self.app.get_webview_window("overlay") {
            let _ = overlay.set_visible_on_all_workspaces(true);
            let _ = overlay.set_always_on_top(true);
            let _ = overlay.show();
            let _ = overlay.set_ignore_cursor_events(true);
        }
        let _ = self.app.emit_to(
            "overlay",
            "ai-cursor-move",
            json!({
                "x": x,
                "y": y,
                "label": label,
                "target_bounds": bounds,
            }),
        );
        let _ = self.app.emit_to(
            "main",
            "demo-cursor-step",
            json!({
                "x": x.round(),
                "y": y.round(),
                "label": label,
            }),
        );
    }

    fn pulse_click(&self, x: f64, y: f64, double_click: bool) {
        let _ = self.app.emit_to(
            "overlay",
            "ai-cursor-click",
            json!({
                "x": x,
                "y": y,
                "button": "left",
                "double_click": double_click,
            }),
        );
    }

    pub fn execute_tool(&mut self, name: &str, args: &Value) -> Result<String, String> {
        if self.is_stopped() {
            return Err("Exécution interrompue par arrêt d'urgence".into());
        }

        match name {
            "launch_app" => {
                let app_name = args
                    .get("name")
                    .or_else(|| args.get("app_name"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: name".to_string())?;
                self.launch_app(app_name)
            }
            "open_url" => {
                let url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: url".to_string())?;
                let browser = args.get("browser").and_then(Value::as_str);
                self.open_url(url, browser)
            }
            "open_search" => {
                let site = args
                    .get("site")
                    .and_then(Value::as_str)
                    .unwrap_or("google");
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: query".to_string())?;
                let browser = args.get("browser").and_then(Value::as_str);
                self.open_search(site, query, browser)
            }
            "get_ui_tree" => {
                let filter = args.get("filter").and_then(Value::as_str);
                self.get_ui_tree(filter)
            }
            "scroll" => {
                let direction = args
                    .get("direction")
                    .and_then(Value::as_str)
                    .unwrap_or("down");
                let amount = args.get("amount").and_then(Value::as_i64).unwrap_or(6) as i32;
                self.scroll(direction, amount)
            }
            "click_element" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "Paramètre manquant: id".to_string())? as u32;
                let double_click = args
                    .get("double_click")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.click_element(id, double_click)
            }
            "type_text" => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "Paramètre manquant: text".to_string())?;
                let id = args.get("id").and_then(Value::as_u64).map(|v| v as u32);
                let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);
                self.type_text(text, id, submit)
            }
            "press_hotkey" => {
                let keys: Vec<String> = args
                    .get("keys")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "Paramètre manquant: keys".to_string())?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect();
                self.press_hotkey(&keys)
            }
            "wait_ms" => {
                let ms = args
                    .get("ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(250)
                    .min(5000);
                thread::sleep(Duration::from_millis(ms));
                Ok(format!("Attente de {ms} ms terminée"))
            }
            "batch_actions" => {
                let actions = args
                    .get("actions")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "Paramètre manquant: actions".to_string())?;
                let mut results = Vec::new();
                for step in actions {
                    if self.is_stopped() {
                        return Err("Exécution interrompue par arrêt d'urgence".into());
                    }
                    let tool = step.get("tool").and_then(Value::as_str).unwrap_or("");
                    let step_args = step.get("args").cloned().unwrap_or_else(|| json!({}));
                    let res = self.execute_tool(tool, &step_args)?;
                    results.push(res);
                }
                Ok(results.join(" | "))
            }
            other => Err(format!("Outil inconnu: {other}")),
        }
    }

    #[cfg(target_os = "macos")]
    fn launch_app(&mut self, app_name: &str) -> Result<String, String> {
        use std::process::Command;

        self.show_cursor(420.0, 220.0, &format!("Ouverture · {app_name}"), None);

        if app_name.eq_ignore_ascii_case("finder") {
            let script = r#"
                tell application "Finder"
                    activate
                    if (count of windows) is 0 then
                        make new Finder window
                    end if
                end tell
            "#;
            let status = Command::new("osascript")
                .args(["-e", script])
                .status()
                .map_err(|e| format!("Impossible d'ouvrir Finder: {e}"))?;
            if !status.success() {
                return Err("osascript Finder a échoué".into());
            }
        } else {
            let status = Command::new("open")
                .args(["-a", app_name])
                .status()
                .map_err(|e| format!("Impossible de lancer {app_name}: {e}"))?;
            if !status.success() {
                return Err(format!("Application introuvable sur macOS: {app_name}"));
            }
        }

        thread::sleep(Duration::from_millis(280));
        Ok(format!("Application '{app_name}' ouverte et mise au premier plan."))
    }

    #[cfg(not(target_os = "macos"))]
    fn launch_app(&mut self, app_name: &str) -> Result<String, String> {
        Err(format!(
            "launch_app('{app_name}') natif en cours d'intégration sur cet OS (disponible via SYNC 1 Windows)"
        ))
    }

    fn open_search(&mut self, site: &str, query: &str, browser: Option<&str>) -> Result<String, String> {
        let q = percent_encode(query.trim());
        let url = match site.trim().to_lowercase().as_str() {
            "wikipedia" | "wiki" => format!("https://fr.wikipedia.org/w/index.php?search={q}"),
            "amazon" | "amazon.fr" => format!("https://www.amazon.fr/s?k={q}"),
            "youtube" | "yt" => format!("https://www.youtube.com/results?search_query={q}"),
            "github" => format!("https://github.com/search?q={q}"),
            _ => format!("https://www.google.com/search?q={q}"),
        };
        self.open_url(&url, browser)
    }

    #[cfg(target_os = "macos")]
    fn open_url(&mut self, url: &str, browser: Option<&str>) -> Result<String, String> {
        use std::process::Command;

        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("URL invalide : doit commencer par http:// ou https://".into());
        }

        let target_label = browser.unwrap_or("Navigateur");
        self.show_cursor(480.0, 180.0, &format!("URL · {target_label}"), None);

        // Si l'extension Browser Bridge est connectée et aucun navigateur différent n'est forcé,
        // on navigue dans le MÊME onglet actif (0 onglet dupliqué !).
        if self.browser.is_connected() && browser.is_none() {
            if let Ok(res) = self.browser.call("navigate", json!({ "url": url })) {
                thread::sleep(Duration::from_millis(900));
                let msg = res
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("Navigation effectuée dans l'onglet actif");
                return Ok(msg.to_string());
            }
        }

        let mut cmd = Command::new("open");
        if let Some(b) = browser.filter(|s| !s.trim().is_empty()) {
            let normalized = match b.trim().to_lowercase().as_str() {
                "chrome" | "google chrome" => "Google Chrome",
                "safari" => "Safari",
                "firefox" => "Firefox",
                "brave" => "Brave Browser",
                "arc" => "Arc",
                _ => b.trim(),
            };
            cmd.args(["-a", normalized, url]);
        } else {
            cmd.arg(url);
        }

        let status = cmd
            .status()
            .map_err(|e| format!("Impossible d'ouvrir l'URL : {e}"))?;
        if !status.success() {
            return Err(format!("Échec d'ouverture de {url}"));
        }
        thread::sleep(Duration::from_millis(650));
        Ok(format!("URL ouverte dans {target_label} : {url}"))
    }

    #[cfg(not(target_os = "macos"))]
    fn open_url(&mut self, url: &str, _browser: Option<&str>) -> Result<String, String> {
        Err(format!("open_url('{url}') non branché sur cet OS"))
    }

    #[cfg(target_os = "macos")]
    fn get_ui_tree(&mut self, filter: Option<&str>) -> Result<String, String> {
        use std::process::Command;

        // Niveau 1 (Adaptive App Driver) : si l'extension navigateur est connectée,
        // on lit le vrai DOM en ~5 ms au lieu de 7 000 ms !
        if self.browser.is_connected() {
            if let Ok(res) = self.browser.call("snapshot", json!({ "filter": filter.unwrap_or("") })) {
                let title = res.get("title").and_then(Value::as_str).unwrap_or("Page web");
                let url = res.get("url").and_then(Value::as_str).unwrap_or("");
                let nodes: Vec<CachedNode> = res
                    .get("nodes")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();

                self.last_nodes = nodes.clone();
                self.last_tree_from_browser = true;

                let mut compact = format!("WEB-DOM \"{title}\" ({url})\n");
                if nodes.is_empty() {
                    compact.push_str("(0 élément DOM trouvé — essaie scroll(direction=\"down\") ou un autre filtre)\n");
                } else {
                    for n in &nodes {
                        if let Some(val) = &n.value {
                            compact.push_str(&format!("[{}] {} \"{}\" val=\"{}\"\n", n.id, n.role, n.name, val));
                        } else {
                            compact.push_str(&format!("[{}] {} \"{}\"\n", n.id, n.role, n.name));
                        }
                    }
                }
                return Ok(compact);
            }
        }

        self.last_tree_from_browser = false;
        let jxa = r#"
ObjC.import("stdlib");
const rawFilter = $.getenv("NONAME_UI_FILTER");
const filterStr = rawFilter ? ObjC.unwrap(rawFilter).trim().toLowerCase() : "";

const se = Application("System Events");
const procs = se.applicationProcesses.whose({ frontmost: true });
if (procs.length === 0) {
  JSON.stringify({ app: "", title: "", web: false, nodes: [] });
} else {
  const proc = procs[0];
  const appName = proc.name();
  let winTitle = "";
  let winX = 0, winY = 0, winW = 1600, winH = 1000;
  let usedWebArea = false;
  const nodes = [];
  const maxNodes = filterStr ? 25 : 45;
  const keepRoles = new Set([
    "AXButton", "AXTextField", "AXSearchField", "AXTextArea",
    "AXPopUpButton", "AXCheckBox", "AXRadioButton", "AXTabButton",
    "AXMenuButton", "AXLink", "AXComboBox", "AXHeading"
  ]);

  function shortRole(r) {
    if (r === "AXButton" || r === "AXMenuButton" || r === "AXPopUpButton") return "btn";
    if (r === "AXTextField" || r === "AXSearchField" || r === "AXComboBox") return "input";
    if (r === "AXTextArea") return "edit";
    if (r === "AXCheckBox") return "chk";
    if (r === "AXRadioButton") return "radio";
    if (r === "AXTabButton") return "tab";
    if (r === "AXLink" || r === "AXHeading") return "link";
    return "other";
  }

  function findWebArea(el, depth) {
    if (depth > 10) return null;
    let role = "";
    try { role = el.role(); } catch (e) { return null; }
    if (role === "AXWebArea") return el;
    let children = [];
    try { children = el.uiElements(); } catch (e) { return null; }
    for (let i = 0; i < children.length; i++) {
      const found = findWebArea(children[i], depth + 1);
      if (found) return found;
    }
    return null;
  }

  function readLabel(el) {
    let label = "";
    try { label = el.title() || ""; } catch (e) {}
    if (!label) { try { label = el.description() || ""; } catch (e) {} }
    if (!label) { try { label = el.help() || ""; } catch (e) {} }
    if (!label) {
      try {
        const v = el.value();
        if (typeof v === "string") label = v;
      } catch (e) {}
    }
    return String(label).replace(/\s+/g, " ").trim();
  }

  function walk(el, depth) {
    if (depth > 22 || nodes.length >= maxNodes) return;
    let role = "";
    try { role = el.role(); } catch (e) { return; }

    if (keepRoles.has(role)) {
      try {
        const pos = el.position();
        const sz = el.size();
        if (sz[0] > 4 && sz[1] > 4) {
          const label = readLabel(el);
          const inViewport =
            pos[0] + sz[0] > winX &&
            pos[0] < winX + winW &&
            pos[1] + sz[1] > winY + 70 &&
            pos[1] < winY + winH;

          const matchesFilter = !filterStr || label.toLowerCase().includes(filterStr);

          if (matchesFilter && (inViewport || filterStr)) {
            let val = null;
            if (role === "AXTextField" || role === "AXSearchField" || role === "AXTextArea") {
              try {
                const v = el.value();
                if (typeof v === "string") val = v.slice(0, 100);
              } catch (e) {}
            }
            if (label || val !== null || role === "AXTextField" || role === "AXSearchField") {
              nodes.push({
                id: nodes.length + 1,
                role: shortRole(role),
                name: (label + (inViewport ? "" : " (offscreen)")).slice(0, 72),
                value: val,
                bounds: { x: pos[0], y: pos[1], w: sz[0], h: sz[1] }
              });
            }
          }
        }
      } catch (e) {}
    }

    let children = [];
    try { children = el.uiElements(); } catch (e) { return; }
    for (let i = 0; i < children.length && nodes.length < maxNodes; i++) {
      walk(children[i], depth + 1);
    }
  }

  try {
    const wins = proc.windows();
    if (wins.length > 0) {
      const win = wins[0];
      try { winTitle = win.name() || ""; } catch (e) {}
      try {
        const wp = win.position();
        const ws = win.size();
        winX = wp[0]; winY = wp[1]; winW = ws[0]; winH = ws[1];
      } catch (e) {}
      const webArea = findWebArea(win, 0);
      if (webArea) {
        usedWebArea = true;
        walk(webArea, 0);
      } else {
        walk(win, 0);
      }
    }
  } catch (e) {}
  JSON.stringify({ app: appName, title: winTitle, web: usedWebArea, nodes });
}
"#;

        let mut cmd = Command::new("osascript");
        cmd.args(["-l", "JavaScript", "-e", jxa]);
        cmd.env("NONAME_UI_FILTER", filter.unwrap_or(""));

        let output = cmd
            .output()
            .map_err(|e| format!("Impossible de lire l'arbre UI macOS: {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Accès Accessibilité macOS requis (Réglages Système → Confidentialité et sécurité → Accessibilité). Détail: {}",
                err.trim()
            ));
        }

        let raw = String::from_utf8_lossy(&output.stdout);
        let parsed: Value = serde_json::from_str(raw.trim())
            .map_err(|e| format!("Arbre UI invalide: {e}"))?;

        let app_name = parsed.get("app").and_then(Value::as_str).unwrap_or("macOS");
        let win_title = parsed.get("title").and_then(Value::as_str).unwrap_or("");
        let is_web = parsed.get("web").and_then(Value::as_bool).unwrap_or(false);
        let nodes: Vec<CachedNode> = parsed
            .get("nodes")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        self.last_nodes = nodes.clone();

        let scope_tag = if is_web { "WEB" } else { "WIN" };
        let filter_tag = filter
            .filter(|s| !s.trim().is_empty())
            .map(|f| format!(" filter=\"{f}\""))
            .unwrap_or_default();
        let mut compact = format!("{scope_tag} \"{app_name} — {win_title}\"{filter_tag}\n");
        if nodes.is_empty() {
            compact.push_str("(0 élément trouvé — essaie scroll(direction=\"down\") ou un autre filtre)\n");
        } else {
            for n in &nodes {
                if let Some(val) = &n.value {
                    compact.push_str(&format!("[{}] {} \"{}\" val=\"{}\"\n", n.id, n.role, n.name, val));
                } else {
                    compact.push_str(&format!("[{}] {} \"{}\"\n", n.id, n.role, n.name));
                }
            }
        }
        Ok(compact)
    }

    #[cfg(not(target_os = "macos"))]
    fn get_ui_tree(&mut self, _filter: Option<&str>) -> Result<String, String> {
        Err("get_ui_tree natif en cours d'intégration sur cet OS (disponible via SYNC 1 Windows)".into())
    }

    #[cfg(target_os = "macos")]
    fn scroll(&mut self, direction: &str, amount: i32) -> Result<String, String> {
        let dir = direction.trim().to_lowercase();
        if self.last_tree_from_browser && self.browser.is_connected() {
            self.show_cursor(640.0, 420.0, &format!("Scroll DOM · {dir}"), None);
            if self.browser.call("scroll", json!({ "direction": dir })).is_ok() {
                thread::sleep(Duration::from_millis(320));
                return Ok(format!("Défilement page web ({dir}) effectué"));
            }
        }
        let lines = amount.clamp(1, 20);
        let delta = if dir == "up" { lines } else { -lines };
        self.show_cursor(640.0, 420.0, &format!("Scroll · {dir}"), None);
        macos_cg::scroll_vertical(640.0, 420.0, delta);
        thread::sleep(Duration::from_millis(240));
        Ok(format!("Défilement {dir} ({lines} crans) effectué"))
    }

    #[cfg(not(target_os = "macos"))]
    fn scroll(&mut self, _direction: &str, _amount: i32) -> Result<String, String> {
        Err("scroll non branché sur cet OS".into())
    }

    #[cfg(target_os = "macos")]
    fn click_element(&mut self, id: u32, double_click: bool) -> Result<String, String> {
        if self.last_tree_from_browser && self.browser.is_connected() {
            let res = self.browser.call("click", json!({ "id": id }))?;
            let clicked = res.get("clicked").and_then(Value::as_str).unwrap_or("élément");
            if let Some(b) = res.get("bounds").cloned().and_then(|v| serde_json::from_value::<UiRect>(v).ok()) {
                let cx = b.x + b.w / 2.0;
                let cy = b.y + b.h / 2.0;
                self.show_cursor(cx, cy, &format!("Clic DOM · {clicked}"), Some(b));
                thread::sleep(Duration::from_millis(160));
                self.pulse_click(cx, cy, double_click);
            }
            thread::sleep(Duration::from_millis(320));
            return Ok(format!("Clic DOM effectué sur [{id}] \"{clicked}\""));
        }

        let node = self
            .last_nodes
            .iter()
            .find(|n| n.id == id)
            .cloned()
            .ok_or_else(|| format!("Élément [{id}] introuvable (appelle get_ui_tree d'abord)"))?;

        let cx = node.bounds.x + node.bounds.w / 2.0;
        let cy = node.bounds.y + node.bounds.h / 2.0;

        self.show_cursor(
            cx,
            cy,
            &format!("Clic · {}", if node.name.is_empty() { &node.role } else { &node.name }),
            Some(node.bounds.clone()),
        );
        thread::sleep(Duration::from_millis(220));
        if self.is_stopped() {
            return Err("Arrêt d'urgence".into());
        }

        self.pulse_click(cx, cy, double_click);
        macos_cg::click_at(cx, cy, double_click);
        thread::sleep(Duration::from_millis(90));

        Ok(format!(
            "Clic effectué sur [{id}] \"{}\" à ({:.0}, {:.0})",
            node.name, cx, cy
        ))
    }

    #[cfg(not(target_os = "macos"))]
    fn click_element(&mut self, id: u32, _double_click: bool) -> Result<String, String> {
        Err(format!("click_element({id}) non branché sur cet OS"))
    }

    #[cfg(target_os = "macos")]
    fn type_text(&mut self, text: &str, id: Option<u32>, submit: bool) -> Result<String, String> {
        if let Some(target_id) = id {
            if self.last_tree_from_browser && self.browser.is_connected() {
                let res = self.browser.call(
                    "type",
                    json!({ "id": target_id, "text": text, "submit": submit }),
                )?;
                if let Some(b) = res.get("bounds").cloned().and_then(|v| serde_json::from_value::<UiRect>(v).ok()) {
                    let cx = b.x + b.w / 2.0;
                    let cy = b.y + b.h / 2.0;
                    self.show_cursor(cx, cy, &format!("Saisie DOM · {}", &text.chars().take(22).collect::<String>()), Some(b));
                }
                thread::sleep(Duration::from_millis(240));
                return Ok(format!("Texte saisi dans champ DOM [{target_id}] : \"{text}\" (submit={submit})"));
            }
            let _ = self.click_element(target_id, false)?;
        }
        self.show_cursor(520.0, 260.0, &format!("Clavier · {}", &text.chars().take(24).collect::<String>()), None);
        macos_cg::type_unicode(text);
        if submit {
            thread::sleep(Duration::from_millis(60));
            let _ = self.press_hotkey(&["return".to_string()]);
        }
        thread::sleep(Duration::from_millis(80));
        Ok(format!("Texte saisi : \"{text}\" (submit={submit})"))
    }

    #[cfg(not(target_os = "macos"))]
    fn type_text(&mut self, _text: &str, _id: Option<u32>, _submit: bool) -> Result<String, String> {
        Err("type_text non branché sur cet OS".into())
    }

    #[cfg(target_os = "macos")]
    fn press_hotkey(&mut self, keys: &[String]) -> Result<String, String> {
        use std::process::Command;

        if keys.is_empty() {
            return Err("Liste keys vide".into());
        }

        let label = format!("Raccourci · {}", keys.join("+"));
        self.show_cursor(480.0, 240.0, &label, None);

        let mut modifiers = Vec::new();
        let mut main_key: Option<String> = None;

        for k in keys {
            let lower = k.trim().to_lowercase();
            match lower.as_str() {
                "cmd" | "command" | "meta" | "super" => modifiers.push("command down"),
                "ctrl" | "control" => modifiers.push("control down"),
                "alt" | "option" => modifiers.push("option down"),
                "shift" => modifiers.push("shift down"),
                _ => main_key = Some(lower),
            }
        }

        let using_clause = if modifiers.is_empty() {
            String::new()
        } else {
            format!(" using {{{}}}", modifiers.join(", "))
        };

        let action_line = match main_key.as_deref() {
            Some("return" | "enter") => format!("key code 36{using_clause}"),
            Some("escape" | "esc") => format!("key code 53{using_clause}"),
            Some("tab") => format!("key code 48{using_clause}"),
            Some("space") => format!("key code 49{using_clause}"),
            Some("backspace" | "delete") => format!("key code 51{using_clause}"),
            Some("up") => format!("key code 126{using_clause}"),
            Some("down") => format!("key code 125{using_clause}"),
            Some("left") => format!("key code 123{using_clause}"),
            Some("right") => format!("key code 124{using_clause}"),
            Some(ch) => {
                let safe = ch.replace('\\', "\\\\").replace('"', "\\\"");
                format!("keystroke \"{safe}\"{using_clause}")
            }
            None => return Err("Aucune touche principale dans press_hotkey".into()),
        };

        let script = format!("tell application \"System Events\" to {action_line}");
        let output = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Erreur raccourci macOS: {e}"))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Impossible d'envoyer le raccourci (vérifie Accessibilité macOS): {}",
                err.trim()
            ));
        }

        thread::sleep(Duration::from_millis(140));
        Ok(format!("Raccourci exécuté : {}", keys.join("+")))
    }

    #[cfg(not(target_os = "macos"))]
    fn press_hotkey(&mut self, _keys: &[String]) -> Result<String, String> {
        Err("press_hotkey non branché sur cet OS".into())
    }
}

#[cfg(target_os = "macos")]
mod macos_cg {
    use std::ffi::c_void;
    use std::thread;
    use std::time::Duration;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    const CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
    const CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
    const CG_EVENT_MOUSE_MOVED: u32 = 5;
    const CG_MOUSE_BUTTON_LEFT: u32 = 0;
    const CG_HID_EVENT_TAP: u32 = 0;
    const CG_MOUSE_EVENT_CLICK_STATE: u32 = 1;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateMouseEvent(
            source: *const c_void,
            mouse_type: u32,
            mouse_cursor_position: CGPoint,
            mouse_button: u32,
        ) -> *mut c_void;
        fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
        fn CGEventCreateKeyboardEvent(
            source: *const c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> *mut c_void;
        fn CGEventKeyboardSetUnicodeString(
            event: *mut c_void,
            string_length: usize,
            unicode_string: *const u16,
        );
        fn CGEventCreateScrollWheelEvent(
            source: *const c_void,
            units: u32,
            wheel_count: u32,
            wheel1: i32,
        ) -> *mut c_void;
        fn CGEventPost(tap: u32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    pub fn click_at(x: f64, y: f64, double_click: bool) {
        let pt = CGPoint { x, y };
        unsafe {
            let mv = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_MOUSE_MOVED, pt, CG_MOUSE_BUTTON_LEFT);
            if !mv.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, mv);
                CFRelease(mv);
            }
            thread::sleep(Duration::from_millis(30));

            let clicks = if double_click { 2 } else { 1 };
            for i in 1..=clicks {
                let down = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_LEFT_MOUSE_DOWN, pt, CG_MOUSE_BUTTON_LEFT);
                let up = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_LEFT_MOUSE_UP, pt, CG_MOUSE_BUTTON_LEFT);
                if !down.is_null() {
                    CGEventSetIntegerValueField(down, CG_MOUSE_EVENT_CLICK_STATE, i);
                    CGEventPost(CG_HID_EVENT_TAP, down);
                    CFRelease(down);
                }
                thread::sleep(Duration::from_millis(25));
                if !up.is_null() {
                    CGEventSetIntegerValueField(up, CG_MOUSE_EVENT_CLICK_STATE, i);
                    CGEventPost(CG_HID_EVENT_TAP, up);
                    CFRelease(up);
                }
                if double_click && i == 1 {
                    thread::sleep(Duration::from_millis(55));
                }
            }
        }
    }

    pub fn type_unicode(text: &str) {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        for chunk in utf16.chunks(16) {
            unsafe {
                let down = CGEventCreateKeyboardEvent(std::ptr::null(), 0, true);
                let up = CGEventCreateKeyboardEvent(std::ptr::null(), 0, false);
                if !down.is_null() {
                    CGEventKeyboardSetUnicodeString(down, chunk.len(), chunk.as_ptr());
                    CGEventPost(CG_HID_EVENT_TAP, down);
                    CFRelease(down);
                }
                thread::sleep(Duration::from_millis(5));
                if !up.is_null() {
                    CGEventKeyboardSetUnicodeString(up, chunk.len(), chunk.as_ptr());
                    CGEventPost(CG_HID_EVENT_TAP, up);
                    CFRelease(up);
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
    }

    pub fn scroll_vertical(x: f64, y: f64, delta_lines: i32) {
        let pt = CGPoint { x, y };
        unsafe {
            let mv = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_MOUSE_MOVED, pt, CG_MOUSE_BUTTON_LEFT);
            if !mv.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, mv);
                CFRelease(mv);
            }
            thread::sleep(Duration::from_millis(20));
            // units = 1 (kCGScrollEventUnitLine)
            let ev = CGEventCreateScrollWheelEvent(std::ptr::null(), 1, 1, delta_lines);
            if !ev.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, ev);
                CFRelease(ev);
            }
        }
    }
}
