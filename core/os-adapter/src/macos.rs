//! Implémentation macOS (A11) — Accessibility API (via JXA / System Events) + `CoreGraphics` (`CGEvent`).
//!
//! Porte le cœur éprouvé dans `app/src-tauri/src/macos_exec.rs` afin que `core/mcp-server`
//! puisse piloter nativement macOS sans `--mock` (parité complète avec `windows.rs`).

use crate::{
    encode_base64, DesktopAction, MouseButton, OsAdapter, RegionCapture, ScrollDirection,
    WindowInfo, MAX_REGION_CAPTURE_DIM,
};
use noname_protocol::{Rect, UiNode, UiRole, UiSnapshot};
use serde_json::Value;
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_NODES: usize = 300;
const MAX_NAME_CHARS: usize = 80;
const MAX_VALUE_CHARS: usize = 200;

#[derive(Default)]
pub struct MacosAdapter;

fn truncate_chars(s: &str, max: usize) -> String {
    let cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= max {
        cleaned
    } else {
        let mut out: String = cleaned.chars().take(max).collect();
        out.push('…');
        out
    }
}

/// Correspondance rôle macOS Accessibility (`AX*` ou rôle court) → rôle compact du protocole.
pub(crate) fn map_ax_role(short_or_ax: &str) -> UiRole {
    match short_or_ax.trim() {
        "btn" | "AXButton" | "AXMenuButton" | "AXPopUpButton" => UiRole::Btn,
        "input" | "AXTextField" | "AXSearchField" | "AXComboBox" | "AXSecureTextField" => {
            UiRole::Input
        }
        "edit" | "AXTextArea" => UiRole::Edit,
        "link" | "AXLink" | "AXHeading" => UiRole::Link,
        "menu" | "AXMenuItem" => UiRole::Menu,
        "tab" | "AXTabButton" => UiRole::Tab,
        "chk" | "AXCheckBox" => UiRole::Chk,
        "radio" | "AXRadioButton" => UiRole::Radio,
        "list" | "AXList" | "AXTable" | "AXOutline" => UiRole::List,
        "item" | "AXRow" | "AXCell" => UiRole::Item,
        "dialog" | "AXSheet" | "AXDialog" => UiRole::Dialog,
        "text" | "AXStaticText" => UiRole::Text,
        _ => UiRole::Other,
    }
}

/// Normalise un alias d'application lisible (FR/EN) en nom d'application macOS.
pub(crate) fn normalize_macos_app_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Nom d'application vide dans launch_app".into());
    }
    let normalized = match trimmed.to_ascii_lowercase().as_str() {
        "word" | "ms word" | "microsoft word" => "Microsoft Word",
        "excel" | "ms excel" | "microsoft excel" => "Microsoft Excel",
        "powerpoint" | "ms powerpoint" | "microsoft powerpoint" => "Microsoft PowerPoint",
        "outlook" | "microsoft outlook" => "Microsoft Outlook",
        "onenote" | "microsoft onenote" => "Microsoft OneNote",
        "chrome" | "google chrome" => "Google Chrome",
        "edge" | "msedge" | "microsoft edge" => "Microsoft Edge",
        "firefox" => "Firefox",
        "brave" => "Brave Browser",
        "vscode" | "vs code" | "code" => "Visual Studio Code",
        "notepad" | "bloc-notes" | "bloc notes" => "TextEdit",
        "calc" | "calculator" | "calculatrice" => "Calculator",
        "terminal" => "Terminal",
        "finder" | "explorer" | "explorateur" | "files" => "Finder",
        _ => trimmed,
    };
    Ok(normalized.to_string())
}

/// Construit une commande AppleScript `System Events` pour un raccourci clavier macOS.
pub(crate) fn build_applescript_hotkey(keys: &[String]) -> Result<String, String> {
    if keys.is_empty() {
        return Err("Liste de touches vide dans press_hotkey".into());
    }

    let mut modifiers = Vec::new();
    let mut main_key: Option<String> = None;

    for k in keys {
        let lower = k.trim().to_ascii_lowercase();
        if lower.is_empty() && k == " " {
            main_key = Some("space".into());
            continue;
        }
        match lower.as_str() {
            "cmd" | "command" | "meta" | "super" | "win" | "windows" => {
                modifiers.push("command down")
            }
            "ctrl" | "control" => modifiers.push("control down"),
            "alt" | "option" => modifiers.push("option down"),
            "shift" => modifiers.push("shift down"),
            "" => return Err("Touche vide dans press_hotkey".into()),
            _ => main_key = Some(lower),
        }
    }

    let Some(key) = main_key else {
        return Err("Aucune touche principale dans press_hotkey".into());
    };

    let using_clause = if modifiers.is_empty() {
        String::new()
    } else {
        format!(" using {{{}}}", modifiers.join(", "))
    };

    let action_line = match key.as_str() {
        "return" | "enter" => format!("key code 36{using_clause}"),
        "escape" | "esc" => format!("key code 53{using_clause}"),
        "tab" => format!("key code 48{using_clause}"),
        "space" => format!("key code 49{using_clause}"),
        "backspace" | "back" => format!("key code 51{using_clause}"),
        "delete" | "del" => format!("key code 117{using_clause}"),
        "up" => format!("key code 126{using_clause}"),
        "down" => format!("key code 125{using_clause}"),
        "left" => format!("key code 123{using_clause}"),
        "right" => format!("key code 124{using_clause}"),
        "home" => format!("key code 115{using_clause}"),
        "end" => format!("key code 119{using_clause}"),
        "pageup" | "pgup" => format!("key code 116{using_clause}"),
        "pagedown" | "pgdn" => format!("key code 121{using_clause}"),
        "f1" => format!("key code 122{using_clause}"),
        "f2" => format!("key code 120{using_clause}"),
        "f3" => format!("key code 99{using_clause}"),
        "f4" => format!("key code 118{using_clause}"),
        "f5" => format!("key code 96{using_clause}"),
        "f6" => format!("key code 97{using_clause}"),
        "f7" => format!("key code 98{using_clause}"),
        "f8" => format!("key code 100{using_clause}"),
        "f9" => format!("key code 101{using_clause}"),
        "f10" => format!("key code 109{using_clause}"),
        "f11" => format!("key code 103{using_clause}"),
        "f12" => format!("key code 111{using_clause}"),
        s if s.chars().count() == 1 => {
            let safe = s.replace('\\', "\\\\").replace('"', "\\\"");
            format!("keystroke \"{safe}\"{using_clause}")
        }
        other => return Err(format!("Touche inconnue dans press_hotkey : '{other}'")),
    };

    Ok(format!(
        "tell application \"System Events\" to {action_line}"
    ))
}

fn parse_rect(val: Option<&Value>) -> Rect {
    let Some(obj) = val else {
        return Rect {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        };
    };
    Rect {
        x: obj.get("x").and_then(Value::as_f64).unwrap_or(0.0).round() as i32,
        y: obj.get("y").and_then(Value::as_f64).unwrap_or(0.0).round() as i32,
        w: obj
            .get("w")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .max(0.0)
            .round() as u32,
        h: obj
            .get("h")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            .max(0.0)
            .round() as u32,
    }
}

/// Convertit la sortie JSON du script JXA Accessibility en `UiSnapshot`.
pub(crate) fn parse_jxa_snapshot_json(raw: &str) -> Result<UiSnapshot, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Réponse JXA vide lors de la lecture de l'arbre UI macOS".into());
    }
    let parsed: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Arbre UI macOS invalide : {e}"))?;
    if let Some(err) = parsed.get("error").and_then(Value::as_str) {
        return Err(err.to_string());
    }

    let app = parsed.get("app").and_then(Value::as_str).unwrap_or("macOS");
    let title = parsed.get("title").and_then(Value::as_str).unwrap_or("");
    let window_id = parsed
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("mac-active")
        .to_string();
    let window_title = if title.trim().is_empty() {
        truncate_chars(app, MAX_NAME_CHARS)
    } else {
        truncate_chars(&format!("{app} — {title}"), MAX_NAME_CHARS)
    };
    let bounds = parse_rect(parsed.get("bounds"));

    let mut nodes = Vec::new();
    if let Some(arr) = parsed.get("nodes").and_then(Value::as_array) {
        for (idx, item) in arr.iter().take(MAX_NODES).enumerate() {
            let role_str = item.get("role").and_then(Value::as_str).unwrap_or("other");
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s, MAX_NAME_CHARS))
                .unwrap_or_default();
            let value = item
                .get("value")
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s, MAX_VALUE_CHARS));
            let enabled = item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            let focused = item
                .get("focused")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let id = item
                .get("id")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .unwrap_or(idx as u32 + 1);
            let node_bounds = parse_rect(item.get("bounds"));
            nodes.push(UiNode {
                id,
                role: map_ax_role(role_str),
                name,
                value,
                enabled,
                focused,
                bounds: node_bounds,
            });
        }
    }

    Ok(UiSnapshot {
        window_id,
        window_title,
        bounds,
        nodes,
    })
}

/// Convertit la sortie JSON de `list_windows` JXA en `Vec<WindowInfo>`.
pub(crate) fn parse_jxa_windows_json(raw: &str) -> Result<Vec<WindowInfo>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let arr: Vec<Value> = serde_json::from_str(trimmed)
        .map_err(|e| format!("Liste des fenêtres macOS invalide : {e}"))?;
    let mut windows = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .map(|s| truncate_chars(s, MAX_NAME_CHARS))
            .unwrap_or_default();
        let bounds = parse_rect(item.get("bounds"));
        let is_foreground = item
            .get("is_foreground")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        windows.push(WindowInfo {
            id: id.to_string(),
            title,
            bounds,
            is_foreground,
        });
    }
    Ok(windows)
}

/// Valide les bornes d'une capture de zone ciblée (anti-screenshot plein écran).
pub(crate) fn validate_capture_region(region: Rect) -> Result<(), String> {
    if region.w == 0 || region.h == 0 {
        return Err("Zone de capture invalide (largeur/hauteur nulle)".into());
    }
    if region.w > MAX_REGION_CAPTURE_DIM || region.h > MAX_REGION_CAPTURE_DIM {
        return Err(format!(
            "Zone trop grande ({}x{}) : max {}x{} px (pas de screenshot plein écran)",
            region.w, region.h, MAX_REGION_CAPTURE_DIM, MAX_REGION_CAPTURE_DIM
        ));
    }
    Ok(())
}

fn run_jxa_snapshot(target_window: Option<&str>, max_depth: usize) -> Result<UiSnapshot, String> {
    let jxa = r#"
ObjC.import("stdlib");
const rawTarget = $.getenv("NONAME_MAC_WINDOW_ID");
const targetWin = rawTarget ? ObjC.unwrap(rawTarget).trim().toLowerCase() : "";
const rawDepth = $.getenv("NONAME_MAC_MAX_DEPTH");
const maxDepth = Math.max(1, Math.min(24, parseInt(rawDepth ? ObjC.unwrap(rawDepth) : "8", 10) || 8));

const se = Application("System Events");
const procs = se.applicationProcesses.whose({ visible: true });

function readLabel(el) {
  let label = "";
  try { label = el.title() || ""; } catch (e) {}
  if (!label) { try { label = el.description() || ""; } catch (e) {} }
  if (!label) { try { label = el.help() || ""; } catch (e) {} }
  if (!label) {
    try {
      const r = el.role();
      if (r !== "AXSecureTextField") {
        const v = el.value();
        if (typeof v === "string") label = v;
      }
    } catch (e) {}
  }
  return String(label).replace(/\s+/g, " ").trim();
}

const keepRoles = new Set([
  "AXButton", "AXTextField", "AXSearchField", "AXTextArea", "AXSecureTextField",
  "AXPopUpButton", "AXCheckBox", "AXRadioButton", "AXTabButton",
  "AXMenuButton", "AXMenuItem", "AXLink", "AXComboBox", "AXHeading",
  "AXStaticText", "AXList", "AXSheet", "AXDialog"
]);

function pickWindow() {
  if (!targetWin) {
    const front = se.applicationProcesses.whose({ frontmost: true });
    if (front.length === 0) return null;
    const p = front[0];
    const wins = p.windows();
    if (wins.length === 0) return null;
    return { proc: p, app: p.name(), win: wins[0], id: "mac-" + String(p.name()).toLowerCase().replace(/\s+/g, "_") + "-0" };
  }
  for (let i = 0; i < procs.length; i++) {
    const p = procs[i];
    let appName = "";
    try { appName = p.name() || ""; } catch (e) { continue; }
    let wins = [];
    try { wins = p.windows(); } catch (e) { continue; }
    for (let j = 0; j < wins.length; j++) {
      const w = wins[j];
      let wt = "";
      try { wt = w.name() || ""; } catch (e) {}
      const wid = "mac-" + appName.toLowerCase().replace(/\s+/g, "_") + "-" + j;
      if (wid === targetWin || appName.toLowerCase().includes(targetWin) || wt.toLowerCase().includes(targetWin)) {
        return { proc: p, app: appName, win: w, id: wid };
      }
    }
  }
  return null;
}

const chosen = pickWindow();
if (!chosen) {
  JSON.stringify({ error: targetWin ? ("Fenêtre introuvable : '" + targetWin + "'") : "Aucune fenêtre active sur macOS" });
} else {
  let winTitle = "";
  let winX = 0, winY = 0, winW = 1280, winH = 720;
  try { winTitle = chosen.win.name() || ""; } catch (e) {}
  try {
    const wp = chosen.win.position();
    const ws = chosen.win.size();
    winX = wp[0]; winY = wp[1]; winW = ws[0]; winH = ws[1];
  } catch (e) {}

  const nodes = [];
  function walk(el, depth) {
    if (depth > maxDepth || nodes.length >= 300) return;
    let role = "";
    try { role = el.role(); } catch (e) { return; }
    if (keepRoles.has(role)) {
      try {
        const pos = el.position();
        const sz = el.size();
        if (sz[0] > 0 && sz[1] > 0) {
          const label = readLabel(el);
          let val = null;
          // Ne jamais lire la valeur d'un champ mot de passe (AXSecureTextField)
          if (role === "AXTextField" || role === "AXSearchField" || role === "AXTextArea") {
            try {
              const v = el.value();
              if (typeof v === "string") val = v.slice(0, 200);
            } catch (e) {}
          }
          let enabled = true;
          try { enabled = Boolean(el.enabled()); } catch (e) {}
          let focused = false;
          try { focused = Boolean(el.focused()); } catch (e) {}
          if (label || val !== null || role === "AXTextField" || role === "AXSearchField" || role === "AXSecureTextField") {
            nodes.push({
              id: nodes.length + 1,
              role: role,
              name: label.slice(0, 80),
              value: val,
              enabled: enabled,
              focused: focused,
              bounds: { x: pos[0], y: pos[1], w: sz[0], h: sz[1] }
            });
          }
        }
      } catch (e) {}
    }
    let children = [];
    try { children = el.uiElements(); } catch (e) { return; }
    for (let i = 0; i < children.length && nodes.length < 300; i++) {
      walk(children[i], depth + 1);
    }
  }
  walk(chosen.win, 1);
  JSON.stringify({
    id: chosen.id,
    app: chosen.app,
    title: winTitle,
    bounds: { x: winX, y: winY, w: winW, h: winH },
    nodes: nodes
  });
}
"#;

    let mut cmd = Command::new("osascript");
    cmd.args(["-l", "JavaScript", "-e", jxa]);
    cmd.env("NONAME_MAC_MAX_DEPTH", max_depth.to_string());
    cmd.env("NONAME_MAC_WINDOW_ID", target_window.unwrap_or(""));

    let output = cmd
        .output()
        .map_err(|e| format!("Impossible de lire l'arbre UI macOS : {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Accès Accessibilité macOS requis (Réglages Système → Confidentialité et sécurité → Accessibilité). Détail : {}",
            err.trim()
        ));
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    parse_jxa_snapshot_json(&raw)
}

impl OsAdapter for MacosAdapter {
    fn snapshot_active_window(&mut self, max_depth: usize) -> Result<UiSnapshot, String> {
        run_jxa_snapshot(None, max_depth)
    }

    fn snapshot_window(&mut self, window_id: &str, max_depth: usize) -> Result<UiSnapshot, String> {
        let trimmed = window_id.trim();
        if trimmed.is_empty() {
            return self.snapshot_active_window(max_depth);
        }
        run_jxa_snapshot(Some(trimmed), max_depth)
    }

    fn list_windows(&mut self) -> Result<Vec<WindowInfo>, String> {
        let jxa = r#"
const se = Application("System Events");
const front = se.applicationProcesses.whose({ frontmost: true });
const frontName = front.length > 0 ? String(front[0].name()) : "";
const procs = se.applicationProcesses.whose({ visible: true });
const out = [];
for (let i = 0; i < procs.length && out.length < 64; i++) {
  const p = procs[i];
  let appName = "";
  try { appName = p.name() || ""; } catch (e) { continue; }
  let wins = [];
  try { wins = p.windows(); } catch (e) { continue; }
  for (let j = 0; j < wins.length && out.length < 64; j++) {
    const w = wins[j];
    try {
      const wp = w.position();
      const ws = w.size();
      if (ws[0] <= 0 || ws[1] <= 0) continue;
      let wt = "";
      try { wt = w.name() || ""; } catch (e) {}
      const title = wt ? (appName + " — " + wt) : appName;
      out.push({
        id: "mac-" + appName.toLowerCase().replace(/\s+/g, "_") + "-" + j,
        title: title.slice(0, 80),
        bounds: { x: wp[0], y: wp[1], w: ws[0], h: ws[1] },
        is_foreground: appName === frontName && j === 0
      });
    } catch (e) {}
  }
}
JSON.stringify(out);
"#;

        let output = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", jxa])
            .output()
            .map_err(|e| format!("Impossible de lister les fenêtres macOS : {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Accès Accessibilité macOS requis pour list_windows : {}",
                err.trim()
            ));
        }

        let raw = String::from_utf8_lossy(&output.stdout);
        parse_jxa_windows_json(&raw)
    }

    fn click_point(
        &mut self,
        x: i32,
        y: i32,
        button: MouseButton,
        double_click: bool,
    ) -> Result<(), String> {
        cg::click_at(x as f64, y as f64, button, double_click);
        Ok(())
    }

    fn type_text(&mut self, text: &str, submit: bool) -> Result<(), String> {
        cg::type_unicode(text);
        if submit {
            thread::sleep(Duration::from_millis(50));
            cg::post_return();
        }
        Ok(())
    }

    fn press_hotkey(&mut self, keys: &[String]) -> Result<(), String> {
        let script = build_applescript_hotkey(keys)?;
        let output = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Erreur raccourci macOS : {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Impossible d'envoyer le raccourci (vérifie Accessibilité macOS) : {}",
                err.trim()
            ));
        }
        thread::sleep(Duration::from_millis(120));
        Ok(())
    }

    fn scroll(
        &mut self,
        target: Option<Rect>,
        direction: ScrollDirection,
        amount: u32,
    ) -> Result<(), String> {
        let pt = target.map(|r| {
            let (cx, cy) = r.center();
            (cx as f64, cy as f64)
        });
        cg::scroll(pt, direction, amount);
        Ok(())
    }

    fn launch_app(&mut self, name: &str, args: &[String]) -> Result<(), String> {
        let normalized = normalize_macos_app_name(name)?;
        if normalized.eq_ignore_ascii_case("finder") {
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
                .map_err(|e| format!("Impossible d'ouvrir Finder : {e}"))?;
            if !status.success() {
                return Err("osascript Finder a échoué".into());
            }
            return Ok(());
        }

        let mut cmd = Command::new("open");
        cmd.args(["-a", &normalized]);
        if !args.is_empty() {
            cmd.arg("--args");
            cmd.args(args);
        }
        let status = cmd
            .status()
            .map_err(|e| format!("Impossible de lancer {normalized} : {e}"))?;
        if !status.success() {
            return Err(format!("Application introuvable sur macOS : {normalized}"));
        }

        if normalized == "Microsoft Word" {
            thread::sleep(Duration::from_millis(600));
            let script = r#"
                tell application "Microsoft Word"
                    activate
                    if (count of documents) is 0 then
                        make new document
                    end if
                end tell
            "#;
            let _ = Command::new("osascript").args(["-e", script]).output();
        } else if normalized == "TextEdit" {
            thread::sleep(Duration::from_millis(350));
            let script = r#"
                tell application "TextEdit"
                    activate
                    if (count of documents) is 0 then
                        make new document
                    end if
                end tell
            "#;
            let _ = Command::new("osascript").args(["-e", script]).output();
        }
        Ok(())
    }

    fn manage_desktop(
        &mut self,
        action: DesktopAction,
        desktop_id: Option<&str>,
    ) -> Result<String, String> {
        match action {
            DesktopAction::List => {
                let script = r#"
                    tell application "System Events"
                        set appNames to name of every application process whose visible is true
                    end tell
                    set AppleScript's text item delimiters to ", "
                    return appNames as text
                "#;
                let apps_out = Command::new("osascript")
                    .args(["-e", script])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_default();

                let spaces_plist = Command::new("defaults")
                    .args(["read", "com.apple.spaces", "SpacesDisplayConfiguration"])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                    .unwrap_or_default();
                let space_count = spaces_plist.matches("ManagedSpaceID").count().max(1);

                Ok(format!(
                    "MACOS SPACES ({space_count} bureau(x) détecté(s))\nApps visibles : {apps_out}"
                ))
            }
            DesktopAction::Create => {
                let _ = Command::new("open")
                    .args(["-a", "Mission Control"])
                    .status()
                    .map_err(|e| format!("Impossible d'ouvrir Mission Control : {e}"))?;
                thread::sleep(Duration::from_millis(550));

                let script = r#"
                    tell application "System Events"
                        tell process "Dock"
                            set clickedAdd to false
                            try
                                repeat with g in groups of group 1
                                    repeat with b in buttons of g
                                        set d to (description of b) as text
                                        if d contains "add desktop" or d contains "ajouter un bureau" or d contains "Add Desktop" then
                                            click b
                                            set clickedAdd to true
                                            exit repeat
                                        end if
                                    end repeat
                                    if clickedAdd then exit repeat
                                end repeat
                            end try
                            return clickedAdd
                        end tell
                    end tell
                "#;
                let out = Command::new("osascript").args(["-e", script]).output();
                let clicked = out
                    .as_ref()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
                    .unwrap_or(false);

                thread::sleep(Duration::from_millis(350));
                let _ = self.press_hotkey(&["escape".to_string()]);
                thread::sleep(Duration::from_millis(300));
                if clicked {
                    let _ = self.press_hotkey(&["ctrl".to_string(), "right".to_string()]);
                    Ok("Nouveau bureau macOS (Space) créé via Mission Control et activé.".into())
                } else {
                    Ok("Mission Control ouvert (si macOS demande l'accès Accessibilité pour le Dock, clique '+' en haut à droite ou utilise switch).".into())
                }
            }
            DesktopAction::Switch => {
                let target = desktop_id.unwrap_or("next").trim().to_ascii_lowercase();
                let dir_key = if target == "prev" || target == "left" || target == "1" {
                    "left"
                } else {
                    "right"
                };
                self.press_hotkey(&["ctrl".to_string(), dir_key.to_string()])?;
                thread::sleep(Duration::from_millis(350));
                Ok(format!(
                    "Basculement de bureau macOS (Space) vers {dir_key} effectué."
                ))
            }
            DesktopAction::Close => {
                self.press_hotkey(&["ctrl".to_string(), "left".to_string()])?;
                thread::sleep(Duration::from_millis(350));
                Ok("Retour sur le bureau principal macOS effectué (fenêtres préservées).".into())
            }
        }
    }

    fn capture_region(&mut self, region: Rect) -> Result<RegionCapture, String> {
        validate_capture_region(region)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_path =
            std::env::temp_dir().join(format!("noname_capture_{}_{nanos}.png", std::process::id()));
        let rect_arg = format!("{},{},{},{}", region.x, region.y, region.w, region.h);

        let status = Command::new("screencapture")
            .args(["-x", "-t", "png", "-R", &rect_arg])
            .arg(&tmp_path)
            .status()
            .map_err(|e| format!("Impossible d'exécuter screencapture : {e}"))?;

        let bytes = std::fs::read(&tmp_path);
        let _ = std::fs::remove_file(&tmp_path);

        if !status.success() {
            return Err(
                "screencapture a échoué (vérifie l'autorisation Enregistrement de l'écran sur macOS)"
                    .into(),
            );
        }
        let png = bytes.map_err(|e| format!("Impossible de lire la capture PNG : {e}"))?;
        if png.is_empty() {
            return Err("Capture de zone macOS vide".into());
        }
        Ok(RegionCapture {
            mime_type: "image/png".into(),
            width: region.w,
            height: region.h,
            base64_data: encode_base64(&png),
        })
    }
}

mod cg {
    use crate::{MouseButton, ScrollDirection};
    use std::ffi::c_void;
    use std::sync::Mutex;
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
    const CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
    const CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
    const CG_EVENT_MOUSE_MOVED: u32 = 5;
    const CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
    const CG_EVENT_OTHER_MOUSE_UP: u32 = 26;

    const CG_MOUSE_BUTTON_LEFT: u32 = 0;
    const CG_MOUSE_BUTTON_RIGHT: u32 = 1;
    const CG_MOUSE_BUTTON_CENTER: u32 = 2;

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
        fn CGEventCreateScrollWheelEvent2(
            source: *const c_void,
            units: u32,
            wheel_count: u32,
            wheel1: i32,
            wheel2: i32,
            wheel3: i32,
        ) -> *mut c_void;
        fn CGEventPost(tap: u32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    fn move_smooth(x: f64, y: f64) {
        static LAST_POS: Mutex<Option<(f64, f64)>> = Mutex::new(None);
        let (start_x, start_y) = {
            LAST_POS
                .lock()
                .ok()
                .and_then(|g| *g)
                .unwrap_or(((x - 90.0).max(20.0), (y + 60.0).max(20.0)))
        };

        let dx = x - start_x;
        let dy = y - start_y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 4.0 {
            let steps = ((dist / 35.0).round() as usize).clamp(6, 18);
            let arc = (dist * 0.14).clamp(12.0, 60.0);
            let ctrl_x = (start_x + x) * 0.5 - (dy / dist) * arc;
            let ctrl_y = (start_y + y) * 0.5 + (dx / dist) * arc;

            for i in 1..=steps {
                let raw_t = i as f64 / steps as f64;
                let t = if raw_t < 0.5 {
                    4.0 * raw_t * raw_t * raw_t
                } else {
                    1.0 - (-2.0 * raw_t + 2.0).powi(3) / 2.0
                };
                let inv = 1.0 - t;
                let px = inv * inv * start_x + 2.0 * inv * t * ctrl_x + t * t * x;
                let py = inv * inv * start_y + 2.0 * inv * t * ctrl_y + t * t * y;
                unsafe {
                    let mv = CGEventCreateMouseEvent(
                        std::ptr::null(),
                        CG_EVENT_MOUSE_MOVED,
                        CGPoint { x: px, y: py },
                        CG_MOUSE_BUTTON_LEFT,
                    );
                    if !mv.is_null() {
                        CGEventPost(CG_HID_EVENT_TAP, mv);
                        CFRelease(mv);
                    }
                }
                thread::sleep(Duration::from_millis(8));
            }
        }
        if let Ok(mut g) = LAST_POS.lock() {
            *g = Some((x, y));
        }
    }

    pub fn click_at(x: f64, y: f64, button: MouseButton, double_click: bool) {
        move_smooth(x, y);
        let (down_type, up_type, cg_btn) = match button {
            MouseButton::Left => (
                CG_EVENT_LEFT_MOUSE_DOWN,
                CG_EVENT_LEFT_MOUSE_UP,
                CG_MOUSE_BUTTON_LEFT,
            ),
            MouseButton::Right => (
                CG_EVENT_RIGHT_MOUSE_DOWN,
                CG_EVENT_RIGHT_MOUSE_UP,
                CG_MOUSE_BUTTON_RIGHT,
            ),
            MouseButton::Middle => (
                CG_EVENT_OTHER_MOUSE_DOWN,
                CG_EVENT_OTHER_MOUSE_UP,
                CG_MOUSE_BUTTON_CENTER,
            ),
        };
        let pt = CGPoint { x, y };
        unsafe {
            let mv = CGEventCreateMouseEvent(std::ptr::null(), CG_EVENT_MOUSE_MOVED, pt, cg_btn);
            if !mv.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, mv);
                CFRelease(mv);
            }
            thread::sleep(Duration::from_millis(20));

            let clicks = if double_click { 2 } else { 1 };
            for i in 1..=clicks {
                let down = CGEventCreateMouseEvent(std::ptr::null(), down_type, pt, cg_btn);
                let up = CGEventCreateMouseEvent(std::ptr::null(), up_type, pt, cg_btn);
                if !down.is_null() {
                    CGEventSetIntegerValueField(down, CG_MOUSE_EVENT_CLICK_STATE, i);
                    CGEventPost(CG_HID_EVENT_TAP, down);
                    CFRelease(down);
                }
                thread::sleep(Duration::from_millis(20));
                if !up.is_null() {
                    CGEventSetIntegerValueField(up, CG_MOUSE_EVENT_CLICK_STATE, i);
                    CGEventPost(CG_HID_EVENT_TAP, up);
                    CFRelease(up);
                }
                if double_click && i == 1 {
                    thread::sleep(Duration::from_millis(45));
                }
            }
        }
    }

    fn post_virtual_key(code: u16) {
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), code, true);
            let up = CGEventCreateKeyboardEvent(std::ptr::null(), code, false);
            if !down.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
            thread::sleep(Duration::from_millis(10));
            if !up.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }
        }
        thread::sleep(Duration::from_millis(15));
    }

    pub fn post_return() {
        post_virtual_key(36);
    }

    pub fn type_unicode(text: &str) {
        let normalized = text.replace("\r\n", "\n");
        let mut buf = String::new();
        let flush = |chunk_text: &str| {
            if chunk_text.is_empty() {
                return;
            }
            let utf16: Vec<u16> = chunk_text.encode_utf16().collect();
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
        };

        for ch in normalized.chars() {
            match ch {
                '\n' => {
                    flush(&buf);
                    buf.clear();
                    post_virtual_key(36);
                }
                '\t' => {
                    flush(&buf);
                    buf.clear();
                    post_virtual_key(48);
                }
                other => buf.push(other),
            }
        }
        flush(&buf);
    }

    pub fn scroll(target: Option<(f64, f64)>, direction: ScrollDirection, amount: u32) {
        if let Some((x, y)) = target {
            let pt = CGPoint { x, y };
            unsafe {
                let mv = CGEventCreateMouseEvent(
                    std::ptr::null(),
                    CG_EVENT_MOUSE_MOVED,
                    pt,
                    CG_MOUSE_BUTTON_LEFT,
                );
                if !mv.is_null() {
                    CGEventPost(CG_HID_EVENT_TAP, mv);
                    CFRelease(mv);
                }
                thread::sleep(Duration::from_millis(15));
            }
        }
        let lines = amount.clamp(1, 20) as i32;
        let (dy, dx) = match direction {
            ScrollDirection::Up => (lines, 0),
            ScrollDirection::Down => (-lines, 0),
            ScrollDirection::Left => (0, lines),
            ScrollDirection::Right => (0, -lines),
        };
        unsafe {
            // units = 1 (kCGScrollEventUnitLine), 2 axes (vertical + horizontal)
            let ev = CGEventCreateScrollWheelEvent2(std::ptr::null(), 1, 2, dy, dx, 0);
            if !ev.is_null() {
                CGEventPost(CG_HID_EVENT_TAP, ev);
                CFRelease(ev);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_ax_role_maps_known_and_unknown_roles() {
        assert_eq!(map_ax_role("AXButton"), UiRole::Btn);
        assert_eq!(map_ax_role("AXSearchField"), UiRole::Input);
        assert_eq!(map_ax_role("AXTextArea"), UiRole::Edit);
        assert_eq!(map_ax_role("AXTabButton"), UiRole::Tab);
        assert_eq!(map_ax_role("AXCheckBox"), UiRole::Chk);
        assert_eq!(map_ax_role("AXLink"), UiRole::Link);
        assert_eq!(map_ax_role("AXStaticText"), UiRole::Text);
        assert_eq!(map_ax_role("AXUnknown"), UiRole::Other);
    }

    #[test]
    fn normalize_macos_app_name_maps_aliases_and_rejects_empty() {
        assert!(normalize_macos_app_name("   ").is_err());
        assert_eq!(normalize_macos_app_name("Bloc-notes").unwrap(), "TextEdit");
        assert_eq!(normalize_macos_app_name("word").unwrap(), "Microsoft Word");
        assert_eq!(normalize_macos_app_name("chrome").unwrap(), "Google Chrome");
        assert_eq!(
            normalize_macos_app_name("vscode").unwrap(),
            "Visual Studio Code"
        );
        assert_eq!(normalize_macos_app_name("explorer").unwrap(), "Finder");
        assert_eq!(normalize_macos_app_name("Notes").unwrap(), "Notes");
    }

    #[test]
    fn build_applescript_hotkey_handles_modifiers_special_keys_and_errors() {
        assert_eq!(
            build_applescript_hotkey(&["Cmd".into(), "s".into()]).unwrap(),
            "tell application \"System Events\" to keystroke \"s\" using {command down}"
        );
        assert_eq!(
            build_applescript_hotkey(&["Ctrl".into(), "Right".into()]).unwrap(),
            "tell application \"System Events\" to key code 124 using {control down}"
        );
        assert_eq!(
            build_applescript_hotkey(&["Enter".into()]).unwrap(),
            "tell application \"System Events\" to key code 36"
        );
        assert_eq!(
            build_applescript_hotkey(&["F5".into()]).unwrap(),
            "tell application \"System Events\" to key code 96"
        );
        assert!(build_applescript_hotkey(&[]).is_err());
        assert!(build_applescript_hotkey(&["Cmd".into()]).is_err());
        assert!(build_applescript_hotkey(&["unknownkey".into()]).is_err());
    }

    #[test]
    fn parse_jxa_snapshot_json_builds_valid_snapshot() {
        let raw = r#"{
            "id": "mac-textedit-0",
            "app": "TextEdit",
            "title": "Sans titre",
            "bounds": { "x": 100, "y": 80, "w": 800, "h": 600 },
            "nodes": [
                {
                    "id": 1,
                    "role": "AXTextArea",
                    "name": "Document",
                    "value": "Bonjour",
                    "enabled": true,
                    "focused": true,
                    "bounds": { "x": 120.4, "y": 140.6, "w": 760, "h": 500 }
                }
            ]
        }"#;
        let snap = parse_jxa_snapshot_json(raw).expect("valid snapshot");
        assert_eq!(snap.window_id, "mac-textedit-0");
        assert_eq!(snap.window_title, "TextEdit — Sans titre");
        assert_eq!(snap.nodes.len(), 1);
        assert_eq!(snap.nodes[0].role, UiRole::Edit);
        assert_eq!(snap.nodes[0].value.as_deref(), Some("Bonjour"));
        assert!(snap.nodes[0].focused);
        assert_eq!(snap.nodes[0].bounds.x, 120);
        assert_eq!(snap.nodes[0].bounds.y, 141);
    }

    #[test]
    fn parse_jxa_windows_json_parses_foreground_and_bounds() {
        let raw = r#"[
            {
                "id": "mac-finder-0",
                "title": "Finder — Téléchargements",
                "bounds": { "x": 0, "y": 25, "w": 1200, "h": 700 },
                "is_foreground": true
            },
            {
                "id": "mac-safari-0",
                "title": "Safari — GitHub",
                "bounds": { "x": -1280, "y": 0, "w": 1280, "h": 800 },
                "is_foreground": false
            }
        ]"#;
        let list = parse_jxa_windows_json(raw).expect("valid windows list");
        assert_eq!(list.len(), 2);
        assert!(list[0].is_foreground);
        assert_eq!(list[1].bounds.x, -1280);
    }

    #[test]
    fn validate_capture_region_rejects_empty_and_oversized() {
        assert!(validate_capture_region(Rect {
            x: 0,
            y: 0,
            w: 0,
            h: 10
        })
        .is_err());
        assert!(validate_capture_region(Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080
        })
        .is_err());
        assert!(validate_capture_region(Rect {
            x: 10,
            y: 10,
            w: 320,
            h: 240
        })
        .is_ok());
    }
}
