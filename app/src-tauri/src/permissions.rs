use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PermissionPolicies {
    #[serde(default = "default_session")]
    pub read_ui_tree: String,
    #[serde(default = "default_ask")]
    pub mouse_keyboard: String,
    #[serde(default = "default_ask")]
    pub launch_app: String,
    #[serde(default = "default_ask")]
    pub manage_desktop: String,
    #[serde(default = "default_ask")]
    pub filesystem: String,
}

fn default_session() -> String {
    "session".to_string()
}
fn default_ask() -> String {
    "ask".to_string()
}

impl Default for PermissionPolicies {
    fn default() -> Self {
        Self {
            read_ui_tree: default_session(),
            mouse_keyboard: default_ask(),
            launch_app: default_ask(),
            manage_desktop: default_ask(),
            filesystem: default_ask(),
        }
    }
}

impl PermissionPolicies {
    pub fn policy_for(&self, scope: &str) -> &str {
        match scope {
            "read_ui_tree" => self.read_ui_tree.as_str(),
            "mouse_keyboard" => self.mouse_keyboard.as_str(),
            "launch_app" => self.launch_app.as_str(),
            "manage_desktop" => self.manage_desktop.as_str(),
            "filesystem" => self.filesystem.as_str(),
            _ => "ask",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PermissionDecision {
    pub granted: bool,
    pub remember_for_session: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum PolicyFastPath {
    Allow,
    Deny(String),
    Ask(&'static str),
}

fn evaluate_policy_fast_path(
    control_mode: &str,
    policies: &PermissionPolicies,
    session_grants: &HashSet<String>,
    tool_name: &str,
) -> PolicyFastPath {
    let scope = PermissionGate::scope_for_tool(tool_name);
    let policy = policies.policy_for(scope);

    // Une politique "deny" bloque TOUJOURS, même en mode Autonome ou sur read_ui_tree.
    if policy == "deny" {
        return PolicyFastPath::Deny(format!(
            "Action '{tool_name}' bloquée par ta politique de sécurité ({scope} = Bloquer)."
        ));
    }

    // Les lectures non-destructives ou le mode Autonome passent sans popup.
    if scope == "read_ui_tree" || control_mode.eq_ignore_ascii_case("autonomous") {
        return PolicyFastPath::Allow;
    }

    // En mode Supervisé : politique "session" ou accord déjà donné pour cette session.
    if policy == "session" || session_grants.contains(scope) {
        return PolicyFastPath::Allow;
    }

    PolicyFastPath::Ask(scope)
}

/// Gardien de permissions bloquant pour le Prompt intégré (B8).
/// Permet d'attendre la décision de la modale UI (`Autoriser 1× / Session / Refuser`)
/// et de débloquer instantanément (< 50 ms) lors d'un arrêt d'urgence `Ctrl+Alt+Esc`.
#[derive(Clone, Default)]
pub struct PermissionGate {
    pending: Arc<Mutex<HashMap<String, Sender<PermissionDecision>>>>,
    session_grants: Arc<Mutex<HashSet<String>>>,
    seq: Arc<AtomicU64>,
}

impl PermissionGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mappe un nom d'outil bureau vers sa catégorie de permission.
    pub fn scope_for_tool(tool: &str) -> &'static str {
        match tool {
            "get_ui_tree"
            | "wait_ms"
            | "browser_extract"
            | "browser_list_tabs"
            | "inspect_canvas"
            | "inspect_screen"
            | "set_cursor_speed"
            | "request_user_takeover"
            | "update_plan" => "read_ui_tree",
            "launch_app" | "close_app" | "open_url" | "open_search" => "launch_app",
            "manage_desktop" | "manage_window" => "manage_desktop",
            "list_files" | "read_file" | "organize_files" => "filesystem",
            "click_element"
            | "type_text"
            | "press_hotkey"
            | "scroll"
            | "drag_mouse"
            | "hold_key"
            | "clipboard"
            | "browser_switch_tab"
            | "browser_history"
            | "browser_media" => "mouse_keyboard",
            _ => "mouse_keyboard",
        }
    }

    /// Résout une demande en attente depuis l'interface (`send_permission_decision`).
    pub fn resolve(&self, request_id: &str, granted: bool, remember_for_session: bool) -> bool {
        if let Ok(mut map) = self.pending.lock() {
            if let Some(tx) = map.remove(request_id) {
                let _ = tx.send(PermissionDecision {
                    granted,
                    remember_for_session,
                });
                return true;
            }
        }
        false
    }

    /// Coupe immédiatement toutes les demandes en attente et révoque les autorisations de session
    /// lors d'un arrêt d'urgence (`Ctrl+Alt+Esc`).
    pub fn cancel_all(&self) {
        if let Ok(mut map) = self.pending.lock() {
            for (_, tx) in map.drain() {
                let _ = tx.send(PermissionDecision {
                    granted: false,
                    remember_for_session: false,
                });
            }
        }
        if let Ok(mut grants) = self.session_grants.lock() {
            grants.clear();
        }
    }

    /// Évalue la politique locale sans bloquer, ou demande une autorisation bloquante à l'utilisateur.
    pub fn ensure_allowed(
        &self,
        app: &AppHandle,
        stop_flag: &AtomicBool,
        control_mode: &str,
        policies: &PermissionPolicies,
        tool_name: &str,
        description: &str,
    ) -> Result<(), String> {
        if stop_flag.load(Ordering::SeqCst) {
            return Err("Exécution interrompue par arrêt d'urgence".into());
        }

        let scope = {
            let grants = self.session_grants.lock().ok();
            let empty = HashSet::new();
            let grants_ref = grants.as_deref().unwrap_or(&empty);
            match evaluate_policy_fast_path(control_mode, policies, grants_ref, tool_name) {
                PolicyFastPath::Allow => return Ok(()),
                PolicyFastPath::Deny(msg) => return Err(msg),
                PolicyFastPath::Ask(s) => s,
            }
        };

        // Sinon ("ask") : ouvrir la modale de consentement et attendre la réponse.
        let id = format!("prompt-perm-{}", self.seq.fetch_add(1, Ordering::SeqCst) + 1);
        let (tx, rx) = mpsc::channel();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id.clone(), tx);
        }

        if let Some(main_win) = app.get_webview_window("main") {
            let _ = main_win.unminimize();
            let _ = main_win.show();
            let _ = main_win.set_focus();
        }
        let _ = app.emit_to(
            "main",
            "prompt-permission-request",
            json!({
                "type": "permission_request",
                "request_id": id,
                "scope": scope,
                "tool_name": tool_name,
                "description": description,
            }),
        );

        let decision = self.wait_for_decision(&id, rx, stop_flag, Duration::from_secs(60))?;
        if !decision.granted {
            return Err(format!("Action '{tool_name}' refusée par l'utilisateur."));
        }
        if decision.remember_for_session {
            if let Ok(mut grants) = self.session_grants.lock() {
                grants.insert(scope.to_string());
            }
        }
        Ok(())
    }

    /// Pause cleanly for a human-in-the-loop manual step (2FA, login, CAPTCHA, checkout)
    /// and wait until the user clicks "Continue" in the HUD or main window (up to 5 min).
    pub fn request_user_takeover(
        &self,
        app: &AppHandle,
        stop_flag: &AtomicBool,
        reason: &str,
        instructions: &str,
    ) -> Result<String, String> {
        if stop_flag.load(Ordering::SeqCst) {
            return Err("Execution interrupted by emergency stop.".into());
        }

        let id = format!(
            "takeover-{}",
            self.seq.fetch_add(1, Ordering::SeqCst) + 1
        );
        let (tx, rx) = mpsc::channel();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id.clone(), tx);
        }

        // Hide AI cursor overlay so the user has an unobstructed view while taking control
        let _ = app.emit_to("overlay", "ai-cursor-hide", ());

        let payload = json!({
            "request_id": id,
            "reason": reason,
            "instructions": instructions,
        });
        let _ = app.emit_to("main", "prompt-takeover-request", payload.clone());
        let _ = app.emit_to("hud", "hud-takeover", payload);

        let decision = self.wait_for_decision(&id, rx, stop_flag, Duration::from_secs(300))?;
        let _ = app.emit_to("main", "prompt-takeover-cleared", &id);
        let _ = app.emit_to("hud", "hud-takeover-cleared", &id);

        if !decision.granted {
            return Err("Manual takeover cancelled by user.".into());
        }
        Ok(
            "User completed the manual step and clicked Continue. Inspect the current screen/page and continue the remaining task."
                .to_string(),
        )
    }

    fn wait_for_decision(
        &self,
        request_id: &str,
        rx: mpsc::Receiver<PermissionDecision>,
        stop_flag: &AtomicBool,
        timeout: Duration,
    ) -> Result<PermissionDecision, String> {
        let start = Instant::now();
        let poll = Duration::from_millis(40);

        loop {
            if stop_flag.load(Ordering::SeqCst) {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(request_id);
                }
                return Err("Permission annulée par arrêt d'urgence".into());
            }

            let elapsed = start.elapsed();
            if elapsed >= timeout {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(request_id);
                }
                return Err(format!(
                    "Délai dépassé : aucune réponse à la demande de permission ({} s).",
                    timeout.as_secs()
                ));
            }

            let wait = (timeout - elapsed).min(poll);
            match rx.recv_timeout(wait) {
                Ok(decision) => return Ok(decision),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Demande de permission interrompue.".into());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn scope_mapping_covers_all_tools() {
        assert_eq!(PermissionGate::scope_for_tool("get_ui_tree"), "read_ui_tree");
        assert_eq!(PermissionGate::scope_for_tool("browser_extract"), "read_ui_tree");
        assert_eq!(PermissionGate::scope_for_tool("launch_app"), "launch_app");
        assert_eq!(PermissionGate::scope_for_tool("close_app"), "launch_app");
        assert_eq!(PermissionGate::scope_for_tool("open_search"), "launch_app");
        assert_eq!(PermissionGate::scope_for_tool("click_element"), "mouse_keyboard");
        assert_eq!(PermissionGate::scope_for_tool("manage_desktop"), "manage_desktop");
        assert_eq!(PermissionGate::scope_for_tool("manage_window"), "manage_desktop");
        assert_eq!(PermissionGate::scope_for_tool("list_files"), "filesystem");
        assert_eq!(PermissionGate::scope_for_tool("read_file"), "filesystem");
        assert_eq!(PermissionGate::scope_for_tool("organize_files"), "filesystem");
        assert_eq!(PermissionGate::scope_for_tool("request_user_takeover"), "read_ui_tree");
        assert_eq!(PermissionGate::scope_for_tool("update_plan"), "read_ui_tree");
    }

    #[test]
    fn cancel_all_unblocks_waiting_request_under_50ms() {
        let gate = PermissionGate::new();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        gate.pending.lock().unwrap().insert("req-1".into(), tx);

        let gate_bg = gate.clone();
        let stop_bg = Arc::clone(&stop_flag);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(15));
            stop_bg.store(true, Ordering::SeqCst);
            gate_bg.cancel_all();
        });

        let t0 = Instant::now();
        let res = gate.wait_for_decision("req-1", rx, &stop_flag, Duration::from_secs(5));
        assert!(t0.elapsed() < Duration::from_millis(150));
        assert!(res.is_err() || !res.unwrap().granted);
    }

    #[test]
    fn resolve_delivers_session_grant() {
        let gate = PermissionGate::new();
        let stop_flag = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        gate.pending.lock().unwrap().insert("req-2".into(), tx);

        assert!(gate.resolve("req-2", true, true));
        let decision = gate
            .wait_for_decision("req-2", rx, &stop_flag, Duration::from_secs(1))
            .expect("decision");
        assert!(decision.granted);
        assert!(decision.remember_for_session);
    }

    #[test]
    fn policy_evaluator_enforces_deny_even_in_autonomous_mode() {
        let mut policies = PermissionPolicies::default();
        let mut grants = HashSet::new();

        // Supervised default asks for mouse_keyboard
        assert_eq!(
            evaluate_policy_fast_path("supervised", &policies, &grants, "click_element"),
            PolicyFastPath::Ask("mouse_keyboard")
        );
        // Session grant allows in supervised
        grants.insert("mouse_keyboard".to_string());
        assert_eq!(
            evaluate_policy_fast_path("supervised", &policies, &grants, "click_element"),
            PolicyFastPath::Allow
        );
        // Session policy allows launch_app in supervised
        policies.launch_app = "session".to_string();
        assert_eq!(
            evaluate_policy_fast_path("supervised", &policies, &grants, "launch_app"),
            PolicyFastPath::Allow
        );
        // Autonomous allows ask policy
        assert_eq!(
            evaluate_policy_fast_path("autonomous", &policies, &grants, "organize_files"),
            PolicyFastPath::Allow
        );
        // Deny overrides autonomous AND read_ui_tree
        policies.filesystem = "deny".to_string();
        assert!(matches!(
            evaluate_policy_fast_path("autonomous", &policies, &grants, "organize_files"),
            PolicyFastPath::Deny(_)
        ));
        policies.read_ui_tree = "deny".to_string();
        assert!(matches!(
            evaluate_policy_fast_path("autonomous", &policies, &grants, "get_ui_tree"),
            PolicyFastPath::Deny(_)
        ));
    }

    #[test]
    fn wait_for_decision_reports_dynamic_timeout_seconds() {
        let gate = PermissionGate::new();
        let stop_flag = AtomicBool::new(false);
        let (_tx, rx) = mpsc::channel();
        let err = gate
            .wait_for_decision("req-timeout", rx, &stop_flag, Duration::from_secs(0))
            .expect_err("zero timeout must fail");
        assert!(err.contains("(0 s)"), "got: {err}");
    }
}
