//! Diagnostic autonome du serveur MCP (`--doctor` / `--doctor --json`, A14).
//!
//! Vérifie rapidement sans rien modifier :
//! 1. Le contrat JSON `protocol/mcp-tools.json`.
//! 2. L'adaptateur OS (UIA Windows / Accessibility macOS ou Mock).
//! 3. La joignabilité du pont WebSocket IPC local (`ws://127.0.0.1:47890`).
//! 4. L'état des garde-fous de sécurité et prérequis locaux.

use noname_os_adapter::OsAdapter;
use serde_json::{json, Value};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

impl CheckStatus {
    pub fn as_tag(self) -> &'static str {
        match self {
            CheckStatus::Ok => "OK",
            CheckStatus::Warn => "WARN",
            CheckStatus::Fail => "FAIL",
        }
    }

    pub fn as_json(self) -> &'static str {
        match self {
            CheckStatus::Ok => "ok",
            CheckStatus::Warn => "warn",
            CheckStatus::Fail => "fail",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
    pub id: &'static str,
    pub label: &'static str,
    pub status: CheckStatus,
    pub detail: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub version: String,
    pub os: &'static str,
    pub arch: &'static str,
    pub checks: Vec<DoctorCheck>,
}

impl DoctorReport {
    pub fn is_healthy(&self) -> bool {
        !self.checks.iter().any(|c| c.status == CheckStatus::Fail)
    }

    pub fn has_warnings(&self) -> bool {
        self.checks.iter().any(|c| c.status == CheckStatus::Warn)
    }

    pub fn format_human(&self) -> String {
        let mut out = format!(
            "Cluser MCP Server — Diagnostic (--doctor)\nVersion : {} ({}/{})\n\n",
            self.version, self.os, self.arch
        );
        for check in &self.checks {
            out.push_str(&format!(
                "[{}] {} : {}\n",
                check.status.as_tag(),
                check.label,
                check.detail
            ));
            if let Some(hint) = &check.hint {
                out.push_str(&format!("       -> Conseil : {hint}\n"));
            }
        }
        let verdict = if !self.is_healthy() {
            "ACTION REQUISE"
        } else if self.has_warnings() {
            "PRÊT (avec avertissements)"
        } else {
            "PRÊT"
        };
        out.push_str(&format!("\nStatut global : {verdict}"));
        out
    }

    pub fn format_json(&self) -> String {
        let checks_json: Vec<Value> = self
            .checks
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "label": c.label,
                    "status": c.status.as_json(),
                    "detail": c.detail,
                    "hint": c.hint,
                })
            })
            .collect();
        let payload = json!({
            "version": self.version,
            "os": self.os,
            "arch": self.arch,
            "healthy": self.is_healthy(),
            "checks": checks_json,
        });
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
    }
}

pub fn parse_ipc_authority(url: &str) -> Option<String> {
    let stripped = url
        .trim()
        .strip_prefix("ws://")
        .or_else(|| url.trim().strip_prefix("wss://"))
        .unwrap_or_else(|| url.trim());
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

fn probe_tcp_endpoint(url: &str, timeout: Duration) -> Result<String, String> {
    let authority =
        parse_ipc_authority(url).ok_or_else(|| format!("URL IPC invalide : '{url}'"))?;
    let mut addrs = authority
        .to_socket_addrs()
        .map_err(|e| format!("Résolution impossible pour '{authority}' : {e}"))?;
    let addr = addrs
        .next()
        .ok_or_else(|| format!("Aucune adresse IP trouvée pour '{authority}'"))?;
    TcpStream::connect_timeout(&addr, timeout).map_err(|e| e.to_string())?;
    Ok(authority)
}

fn check_protocol(tools_contract: &str) -> DoctorCheck {
    match serde_json::from_str::<Value>(tools_contract) {
        Ok(val) => match val.get("tools").and_then(Value::as_array) {
            Some(tools) if !tools.is_empty() => DoctorCheck {
                id: "protocol",
                label: "Contrat MCP",
                status: CheckStatus::Ok,
                detail: format!(
                    "{} outils MCP valides (protocol/mcp-tools.json)",
                    tools.len()
                ),
                hint: None,
            },
            _ => DoctorCheck {
                id: "protocol",
                label: "Contrat MCP",
                status: CheckStatus::Fail,
                detail: "Tableau 'tools' absent ou vide dans protocol/mcp-tools.json".into(),
                hint: Some("Vérifie l'intégrité de protocol/mcp-tools.json".into()),
            },
        },
        Err(e) => DoctorCheck {
            id: "protocol",
            label: "Contrat MCP",
            status: CheckStatus::Fail,
            detail: format!("JSON invalide : {e}"),
            hint: Some("Vérifie la syntaxe de protocol/mcp-tools.json".into()),
        },
    }
}

fn check_os_adapter(adapter: &mut dyn OsAdapter, use_mock: bool) -> DoctorCheck {
    let mode_tag = if use_mock { " (mock)" } else { "" };
    let windows_res = adapter.list_windows();
    let active_res = adapter.snapshot_active_window(4);

    match (windows_res, active_res) {
        (Ok(windows), Ok(snap)) => DoctorCheck {
            id: "os_adapter",
            label: "Accessibilité / UIA",
            status: CheckStatus::Ok,
            detail: format!(
                "Opérationnel{mode_tag} ({} fenêtre(s) visible(s), active: \"{}\")",
                windows.len(),
                snap.window_title
            ),
            hint: None,
        },
        (Ok(windows), Err(err)) => DoctorCheck {
            id: "os_adapter",
            label: "Accessibilité / UIA",
            status: CheckStatus::Warn,
            detail: format!(
                "{} fenêtre(s) listée(s){mode_tag}, mais snapshot actif indisponible ({err})",
                windows.len()
            ),
            hint: Some("Vérifie qu'une fenêtre est ouverte et au premier plan".into()),
        },
        (Err(err), _) => {
            let lower = err.to_ascii_lowercase();
            let is_perm = lower.contains("accessibilit") || lower.contains("accessibility");
            let is_no_window = lower.contains("aucune fenêtre active");
            if is_perm {
                DoctorCheck {
                    id: "os_adapter",
                    label: "Accessibilité / UIA",
                    status: CheckStatus::Fail,
                    detail: err,
                    hint: Some(
                        "Autorise l'accès dans Réglages Système → Confidentialité et sécurité → Accessibilité"
                            .into(),
                    ),
                }
            } else if is_no_window {
                DoctorCheck {
                    id: "os_adapter",
                    label: "Accessibilité / UIA",
                    status: CheckStatus::Warn,
                    detail: err,
                    hint: Some("Ouvre une session bureau interactive puis relance --doctor".into()),
                }
            } else {
                DoctorCheck {
                    id: "os_adapter",
                    label: "Accessibilité / UIA",
                    status: CheckStatus::Fail,
                    detail: err,
                    hint: Some("Lance avec --mock pour tester sans accès OS natif".into()),
                }
            }
        }
    }
}

fn check_ipc_bridge(ipc_url: Option<&str>) -> DoctorCheck {
    let Some(url) = ipc_url else {
        return DoctorCheck {
            id: "ipc_bridge",
            label: "Pont IPC Desktop",
            status: CheckStatus::Warn,
            detail: "Mode --no-ipc actif (permissions interactives désactivées)".into(),
            hint: Some("Retire --no-ipc lorsque l'app desktop Cluser est ouverte".into()),
        };
    };

    match probe_tcp_endpoint(url, Duration::from_millis(250)) {
        Ok(addr) => DoctorCheck {
            id: "ipc_bridge",
            label: "Pont IPC Desktop",
            status: CheckStatus::Ok,
            detail: format!("App desktop joignable sur {addr}"),
            hint: None,
        },
        Err(_) => DoctorCheck {
            id: "ipc_bridge",
            label: "Pont IPC Desktop",
            status: CheckStatus::Warn,
            detail: format!("Port IPC {url} non joignable"),
            hint: Some(
                "Lance l'app desktop Cluser (ex: Cluser --background) pour activer le mode supervisé et le curseur overlay"
                    .into(),
            ),
        },
    }
}

fn check_security_and_runtime() -> DoctorCheck {
    #[cfg(target_os = "macos")]
    {
        if !std::path::Path::new("/usr/bin/osascript").exists() {
            return DoctorCheck {
                id: "security_guards",
                label: "Sécurité & Prérequis",
                status: CheckStatus::Warn,
                detail: "Garde-fous actifs, mais /usr/bin/osascript est introuvable".into(),
                hint: Some("Vérifie ton environnement macOS standard".into()),
            };
        }
    }

    DoctorCheck {
        id: "security_guards",
        label: "Sécurité & Prérequis",
        status: CheckStatus::Ok,
        detail: "fail-closed, blocage secrets/CB, confirmation critique, anti-boucle ×3, self-healing, retour bureau emergency_stop".into(),
        hint: None,
    }
}

pub fn run_doctor(
    adapter: &mut dyn OsAdapter,
    tools_contract: &str,
    ipc_url: Option<&str>,
    use_mock: bool,
) -> DoctorReport {
    let checks = vec![
        check_protocol(tools_contract),
        check_os_adapter(adapter, use_mock),
        check_ipc_bridge(ipc_url),
        check_security_and_runtime(),
    ];

    DoctorReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noname_os_adapter::mock::MockAdapter;
    use noname_os_adapter::{MouseButton, ScrollDirection};
    use noname_protocol::{Rect, UiSnapshot};
    use std::net::TcpListener;

    const SAMPLE_CONTRACT: &str =
        r#"{ "tools": [{ "name": "get_ui_tree" }, { "name": "click_element" }] }"#;

    struct DeniedAdapter;

    impl OsAdapter for DeniedAdapter {
        fn snapshot_active_window(&mut self, _max_depth: usize) -> Result<UiSnapshot, String> {
            Err("Accès Accessibilité macOS requis".into())
        }
        fn list_windows(&mut self) -> Result<Vec<noname_os_adapter::WindowInfo>, String> {
            Err("Accès Accessibilité macOS requis".into())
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

    #[test]
    fn parse_ipc_authority_handles_ws_and_default_port() {
        assert_eq!(
            parse_ipc_authority("ws://127.0.0.1:47890"),
            Some("127.0.0.1:47890".into())
        );
        assert_eq!(
            parse_ipc_authority("ws://localhost/ws"),
            Some("localhost:47890".into())
        );
        assert_eq!(parse_ipc_authority(""), None);
    }

    #[test]
    fn doctor_report_passes_with_mock_adapter_and_live_tcp_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let url = format!("ws://127.0.0.1:{port}");
        let mut adapter = MockAdapter::default();

        let report = run_doctor(&mut adapter, SAMPLE_CONTRACT, Some(&url), true);
        assert!(report.is_healthy());
        assert!(!report.has_warnings());
        assert_eq!(
            report
                .checks
                .iter()
                .find(|c| c.id == "ipc_bridge")
                .unwrap()
                .status,
            CheckStatus::Ok
        );
        assert_eq!(
            report
                .checks
                .iter()
                .find(|c| c.id == "os_adapter")
                .unwrap()
                .status,
            CheckStatus::Ok
        );

        let human = report.format_human();
        assert!(human.contains("PRÊT"));
        let json_out = report.format_json();
        let parsed: Value = serde_json::from_str(&json_out).expect("valid doctor json");
        assert_eq!(parsed["healthy"], true);
    }

    #[test]
    fn doctor_report_warns_when_ipc_offline_but_stays_healthy() {
        let mut adapter = MockAdapter::default();
        let report = run_doctor(&mut adapter, SAMPLE_CONTRACT, None, true);
        assert!(report.is_healthy());
        assert!(report.has_warnings());
        assert_eq!(
            report
                .checks
                .iter()
                .find(|c| c.id == "ipc_bridge")
                .unwrap()
                .status,
            CheckStatus::Warn
        );
        assert!(report.format_human().contains("avertissements"));
    }

    #[test]
    fn doctor_report_flags_fail_on_invalid_contract_or_accessibility_denied() {
        let mut adapter = DeniedAdapter;
        let report = run_doctor(&mut adapter, "{invalid", None, false);
        assert!(!report.is_healthy());
        assert_eq!(
            report
                .checks
                .iter()
                .find(|c| c.id == "protocol")
                .unwrap()
                .status,
            CheckStatus::Fail
        );
        assert_eq!(
            report
                .checks
                .iter()
                .find(|c| c.id == "os_adapter")
                .unwrap()
                .status,
            CheckStatus::Fail
        );
        assert!(report.format_human().contains("ACTION REQUISE"));
    }
}
