mod ai;
mod browser_bridge;
mod fs_tools;
mod ipc;
mod keychain;
mod macos_exec;
mod permissions;
mod skills;

use ai::{call_provider, transcribe_audio, AiPromptRequest, AiPromptResponse, AudioTranscribeRequest, ReplayStep};
use browser_bridge::{BrowserBridge, BROWSER_BRIDGE_ADDR};
use ipc::{IpcBridge, IPC_ADDR};
use permissions::PermissionGate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

struct SharedState {
    stop_flag: Arc<AtomicBool>,
    ipc: IpcBridge,
    browser: BrowserBridge,
    perm_gate: PermissionGate,
    mic_recorder: Mutex<Option<(Child, std::path::PathBuf)>>,
    tts_child: Arc<Mutex<Option<Child>>>,
    tts_gen: Arc<AtomicU64>,
}

#[derive(Serialize)]
struct AppStatus {
    app_version: String,
    platform: String,
    mcp_mode: String,
    ipc_endpoint: String,
    ipc_connected: bool,
    browser_endpoint: String,
    browser_connected: bool,
    emergency_shortcut: String,
    invoke_shortcut: String,
    voice_shortcut: String,
}

const GITHUB_RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/touregaming48-prog/Cluser/releases/latest";
const GITHUB_RELEASES_FALLBACK_URL: &str =
    "https://github.com/touregaming48-prog/Cluser/releases";

#[derive(Debug, Clone, Serialize)]
struct UpdateCheckResult {
    current_version: String,
    latest_version: String,
    update_available: bool,
    release_url: String,
    asset_download_url: Option<String>,
    release_notes_preview: String,
}

fn parse_semver_triplet(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let major = parts[0].parse::<u64>().ok()?;
    let minor = parts[1].parse::<u64>().ok()?;
    let patch = if parts.len() == 3 {
        parts[2].parse::<u64>().ok()?
    } else {
        0
    };
    Some((major, minor, patch))
}

fn has_prerelease_suffix(raw: &str) -> bool {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let before_build = trimmed.split('+').next().unwrap_or(trimmed);
    before_build.contains('-')
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_semver_triplet(current), parse_semver_triplet(latest))
    else {
        return false;
    };
    if lat != cur {
        return lat > cur;
    }
    has_prerelease_suffix(current) && !has_prerelease_suffix(latest)
}

fn validate_external_https_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") || trimmed.len() <= "https://".len() {
        return Err("Only valid https:// URLs are allowed.".to_string());
    }
    if trimmed.chars().any(|c| {
        c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | '|' | '`')
    }) {
        return Err("URL contains invalid characters.".to_string());
    }
    Ok(trimmed)
}

const MAX_UPDATE_DOWNLOAD_BYTES: u64 = 150 * 1024 * 1024;

fn validate_github_download_url(url: &str) -> Result<&str, String> {
    let safe = validate_external_https_url(url)?;
    let rest = &safe["https://".len()..];
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    const ALLOWED_HOSTS: &[&str] = &[
        "github.com",
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com",
        "github-releases.githubusercontent.com",
    ];
    if ALLOWED_HOSTS.contains(&host.as_str()) {
        Ok(safe)
    } else {
        Err("Download URL must point to GitHub Releases.".to_string())
    }
}

fn sanitize_installer_filename(url: &str, platform: &str) -> String {
    let fallback = match platform {
        "windows" => "Cluser-update-setup.exe",
        "macos" => "Cluser-update.dmg",
        _ => "Cluser-update.bin",
    };
    let clean_path = url.split(['?', '#']).next().unwrap_or("");
    let raw_name = clean_path.rsplit('/').next().unwrap_or("");
    let sanitized: String = raw_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if sanitized.is_empty() || sanitized.contains("..") {
        return fallback.to_string();
    }
    let lower = sanitized.to_ascii_lowercase();
    let valid_ext = match platform {
        "windows" => lower.ends_with(".exe") || lower.ends_with(".msi"),
        "macos" => lower.ends_with(".dmg"),
        _ => true,
    };
    if valid_ext {
        sanitized
    } else {
        fallback.to_string()
    }
}

fn pick_platform_release_asset(assets: &[serde_json::Value], platform: &str) -> Option<String> {
    let valid_assets: Vec<(String, String)> = assets
        .iter()
        .filter_map(|asset| {
            let name = asset.get("name")?.as_str()?.trim().to_ascii_lowercase();
            let raw_url = asset.get("browser_download_url")?.as_str()?;
            let safe_url = validate_external_https_url(raw_url).ok()?;
            Some((name, safe_url.to_string()))
        })
        .collect();

    match platform {
        "windows" => valid_assets
            .iter()
            .find(|(name, _)| name.ends_with("-setup.exe"))
            .or_else(|| {
                valid_assets
                    .iter()
                    .find(|(name, _)| name.ends_with(".exe") && !name.contains("mcp-server"))
            })
            .or_else(|| valid_assets.iter().find(|(name, _)| name.ends_with(".msi")))
            .map(|(_, url)| url.clone()),
        "macos" => valid_assets
            .iter()
            .find(|(name, _)| name.ends_with(".dmg"))
            .map(|(_, url)| url.clone()),
        _ => None,
    }
}

fn summarize_release_notes(body: &str) -> String {
    let collapsed = body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = collapsed.chars();
    let preview: String = chars.by_ref().take(240).collect();
    if chars.next().is_some() {
        format!("{preview}…")
    } else {
        preview
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RectPayload {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorMovePayload {
    pub x: f64,
    pub y: f64,
    pub label: Option<String>,
    pub target_bounds: Option<RectPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorClickPayload {
    pub x: f64,
    pub y: f64,
    pub button: String,
    pub double_click: bool,
}

#[derive(Debug, Clone, Serialize)]
struct ScreenSize {
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Serialize)]
struct OpenWindowDto {
    id: String,
    title: String,
    is_foreground: bool,
    width: u32,
    height: u32,
}

#[derive(Debug, Clone, Serialize)]
struct McpBinaryInfo {
    found: bool,
    path: String,
    source: String,
}

fn position_and_show_hud(app: &AppHandle, status_text: &str) {
    if let Some(hud) = app.get_webview_window("hud") {
        if let Ok(Some(monitor)) = hud.primary_monitor() {
            let pos = monitor.position();
            let size = monitor.size();
            let scale = monitor.scale_factor();
            let hud_w = (360.0 * scale).round() as i32;
            let x = pos.x + ((size.width as i32) - hud_w) / 2;
            let y = pos.y + (18.0 * scale).round() as i32;
            let _ = hud.set_position(PhysicalPosition::new(x, y));
        }
        let _ = hud.set_visible_on_all_workspaces(true);
        let _ = hud.set_always_on_top(true);
        let _ = hud.show();
    }
    let _ = app.emit_to("hud", "hud-status", status_text);
}

fn hide_hud(app: &AppHandle) {
    if let Some(hud) = app.get_webview_window("hud") {
        let _ = hud.hide();
    }
}

fn resolve_mcp_binary_info(app: &AppHandle) -> McpBinaryInfo {
    let exe_name = if cfg!(target_os = "windows") {
        "noname-mcp-server.exe"
    } else {
        "noname-mcp-server"
    };

    // 1) Sidecar / ressource embarquée dans le bundle de l'installateur (Release V1)
    if let Ok(res_dir) = app.path().resource_dir() {
        for candidate in [
            res_dir.join(exe_name),
            res_dir.join("resources").join(exe_name),
            res_dir.join("binaries").join(exe_name),
        ] {
            if candidate.is_file() {
                return McpBinaryInfo {
                    found: true,
                    path: candidate.to_string_lossy().to_string(),
                    source: "bundle".to_string(),
                };
            }
        }
    }

    // 2) À côté de l'exécutable courant
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            let beside = dir.join(exe_name);
            if beside.is_file() {
                return McpBinaryInfo {
                    found: true,
                    path: beside.to_string_lossy().to_string(),
                    source: "sidecar".to_string(),
                };
            }
        }
    }

    // 3) Workspace dev local (target/release puis target/debug)
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(repo_root) = manifest_dir.parent().and_then(|p| p.parent()) {
        for (profile, label) in [("release", "dev-release"), ("debug", "dev-debug")] {
            let dev_bin = repo_root.join("target").join(profile).join(exe_name);
            if dev_bin.is_file() {
                return McpBinaryInfo {
                    found: true,
                    path: dev_bin.to_string_lossy().to_string(),
                    source: label.to_string(),
                };
            }
        }
    }

    McpBinaryInfo {
        found: false,
        path: if cfg!(target_os = "windows") {
            "C:\\Program Files\\Cluser\\noname-mcp-server.exe".to_string()
        } else {
            "/Applications/Cluser.app/Contents/Resources/noname-mcp-server".to_string()
        },
        source: "fallback".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorDto {
    pub index: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub is_primary: bool,
}

pub fn collect_monitors(app: &AppHandle) -> Vec<MonitorDto> {
    let win = app
        .get_webview_window("overlay")
        .or_else(|| app.get_webview_window("main"));
    let Some(win) = win else {
        return Vec::new();
    };
    let primary_pos = win.primary_monitor().ok().flatten().map(|m| *m.position());
    let Ok(monitors) = win.available_monitors() else {
        return Vec::new();
    };
    monitors
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let pos = m.position();
            let size = m.size();
            let scale = m.scale_factor().max(0.5);
            let is_primary = primary_pos
                .map(|p| p.x == pos.x && p.y == pos.y)
                .unwrap_or(i == 0);
            let raw_name = m
                .name()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Display {}", i + 1));
            MonitorDto {
                index: i + 1,
                name: raw_name,
                x: (pos.x as f64 / scale).round() as i32,
                y: (pos.y as f64 / scale).round() as i32,
                width: (size.width as f64 / scale).round().max(1.0) as u32,
                height: (size.height as f64 / scale).round().max(1.0) as u32,
                scale_factor: scale,
                is_primary,
            }
        })
        .collect()
}

pub fn find_monitor_for_point(monitors: &[MonitorDto], gx: f64, gy: f64) -> Option<MonitorDto> {
    monitors
        .iter()
        .find(|m| {
            let x0 = m.x as f64;
            let y0 = m.y as f64;
            gx >= x0 && gx <= x0 + m.width as f64 && gy >= y0 && gy <= y0 + m.height as f64
        })
        .cloned()
        .or_else(|| monitors.iter().find(|m| m.is_primary).cloned())
        .or_else(|| monitors.first().cloned())
}

/// Moves the transparent click-through overlay onto the monitor containing `(gx, gy)`
/// and returns `(local_x, local_y, origin_x, origin_y, monitor_index)`.
pub fn move_overlay_to_monitor_for_point(
    app: &AppHandle,
    gx: f64,
    gy: f64,
) -> (f64, f64, f64, f64, usize) {
    let monitors = collect_monitors(app);
    let Some(target) = find_monitor_for_point(&monitors, gx, gy) else {
        return (gx, gy, 0.0, 0.0, 1);
    };

    if let Some(overlay) = app.get_webview_window("overlay") {
        let phys_x = (target.x as f64 * target.scale_factor).round() as i32;
        let phys_y = (target.y as f64 * target.scale_factor).round() as i32;
        let phys_w = (target.width as f64 * target.scale_factor).round().max(1.0) as u32;
        let phys_h = (target.height as f64 * target.scale_factor).round().max(1.0) as u32;

        let needs_move = overlay
            .outer_position()
            .map(|p| (p.x - phys_x).abs() > 4 || (p.y - phys_y).abs() > 4)
            .unwrap_or(true);
        if needs_move {
            let _ = overlay.set_position(PhysicalPosition::new(phys_x, phys_y));
            let _ = overlay.set_size(PhysicalSize::new(phys_w, phys_h));
        }
        let _ = overlay.set_visible_on_all_workspaces(true);
        let _ = overlay.set_always_on_top(true);
        let _ = overlay.show();
        let _ = overlay.set_ignore_cursor_events(true);
    }

    let ox = target.x as f64;
    let oy = target.y as f64;
    (gx - ox, gy - oy, ox, oy, target.index)
}

#[tauri::command]
fn list_monitors(app: AppHandle) -> Vec<MonitorDto> {
    collect_monitors(&app)
}

fn configure_overlay_window(app: &AppHandle) -> Result<ScreenSize, String> {
    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| "Overlay window not found".to_string())?;

    let mut logical_w = 1440.0;
    let mut logical_h = 900.0;

    if let Ok(Some(monitor)) = overlay.primary_monitor() {
        let pos = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let _ = overlay.set_position(PhysicalPosition::new(pos.x, pos.y));
        let _ = overlay.set_size(PhysicalSize::new(size.width, size.height));
        logical_w = (size.width as f64) / scale;
        logical_h = (size.height as f64) / scale;
    }

    let _ = overlay.set_visible_on_all_workspaces(true);
    let _ = overlay.set_always_on_top(true);
    let _ = overlay.set_ignore_cursor_events(true);
    // Garder la fenêtre overlay transparente montée (0 % opaque, 100 % click-through) :
    // évite le délai de réveil WebKit sur macOS lorsque le curseur IA s'anime.
    let _ = overlay.show();
    let _ = overlay.set_ignore_cursor_events(true);

    Ok(ScreenSize {
        width: logical_w,
        height: logical_h,
    })
}

fn execute_emergency_stop(app: &AppHandle, state: &SharedState, reason: &str) {
    state.stop_flag.store(true, Ordering::SeqCst);
    state.perm_gate.cancel_all();
    hide_hud(app);
    let _ = app.emit_to("overlay", "ai-cursor-hide", ());
    state.ipc.send_command(&json!({
        "type": "emergency_stop",
        "reason": reason
    }));
    let _ = app.emit_to("main", "emergency-stop-triggered", reason);
}

#[tauri::command]
async fn transcribe_voice_audio(request: AudioTranscribeRequest) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || transcribe_audio(request))
        .await
        .map_err(|e| format!("Transcription task error: {e}"))?
}

#[derive(Deserialize)]
struct ReplayMacroRequest {
    steps: Vec<ReplayStep>,
    #[serde(default = "default_replay_mode")]
    control_mode: String,
    #[serde(default)]
    policies: permissions::PermissionPolicies,
    #[serde(default)]
    allowed_monitors: Vec<usize>,
    #[serde(default = "default_replay_true")]
    show_active_border: bool,
}

fn default_replay_mode() -> String {
    "supervised".to_string()
}

fn default_replay_true() -> bool {
    true
}

const MAX_REPLAY_MACRO_STEPS: usize = 50;

fn validate_replay_steps(steps: &[ReplayStep]) -> Result<(), String> {
    if steps.is_empty() {
        return Err("Empty macro: no replayable steps.".into());
    }
    if steps.len() > MAX_REPLAY_MACRO_STEPS {
        return Err(format!(
            "Macro exceeds maximum limit of {MAX_REPLAY_MACRO_STEPS} steps."
        ));
    }
    for (idx, step) in steps.iter().enumerate() {
        let tool = step.tool.trim();
        if tool.is_empty() {
            return Err(format!("Macro step {} has an empty tool name.", idx + 1));
        }
        if matches!(
            tool,
            "batch_actions"
                | "update_plan"
                | "request_user_takeover"
                | "inspect_canvas"
                | "inspect_screen"
        ) {
            return Err(format!(
                "Macro step {} uses non-replayable meta tool '{tool}'.",
                idx + 1
            ));
        }
    }
    Ok(())
}

fn summarize_macro_step_output(out: &str) -> String {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join(" · ")
        .chars()
        .take(220)
        .collect()
}

/// Deterministic 0-token action replay engine (inspired by zavora-ai/computer-use-mcp & Stagehand):
/// executes a saved sequence of tool steps directly in Rust with ZERO LLM API calls while keeping
/// full Permission Gate, Focus Guard, auto-foreground visibility, and emergency stop protection.
#[tauri::command]
async fn replay_macro(
    app: AppHandle,
    state: State<'_, SharedState>,
    request: ReplayMacroRequest,
) -> Result<Vec<String>, String> {
    validate_replay_steps(&request.steps)?;
    state.stop_flag.store(false, Ordering::SeqCst);
    position_and_show_hud(&app, "Replay macro (0 token)...");
    let stop_flag = Arc::clone(&state.stop_flag);
    let browser = state.browser.clone();
    let perm_gate = state.perm_gate.clone();
    let app_bg = app.clone();

    let res = tauri::async_runtime::spawn_blocking(move || {
        let mut exec = macos_exec::DesktopExecutor::new(
            app_bg.clone(),
            stop_flag,
            browser,
            perm_gate,
            request.control_mode,
            request.policies,
        )
        .with_display_prefs(request.allowed_monitors, request.show_active_border, 1.0);

        let total = request.steps.len();
        let mut log = Vec::with_capacity(total);
        for (idx, step) in request.steps.iter().enumerate() {
            if exec.is_stopped() {
                return Err("Replay stopped by emergency stop.".into());
            }
            let status = format!("Macro {}/{} · {}", idx + 1, total, step.tool);
            let _ = app_bg.emit_to("hud", "hud-status", &status);
            let _ = app_bg.emit_to("main", "agent-status", &status);
            let out = exec.execute_tool(&step.tool, &step.args)?;
            let summary = summarize_macro_step_output(&out);
            let _ = app_bg.emit_to(
                "main",
                "agent-tool-executed",
                json!({ "tool": step.tool, "summary": format!("{} → {summary}", step.tool), "tokens": 0, "ok": true }),
            );
            log.push(format!("{}. {} → {summary}", idx + 1, step.tool));
        }
        Ok(log)
    })
    .await
    .map_err(|e| format!("Macro replay error: {e}"))?;

    hide_hud(&app);
    let app_hide = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(650));
        let _ = app_hide.emit_to("overlay", "ai-cursor-hide", ());
    });
    res
}

#[tauri::command]
fn start_native_mic_record(state: State<'_, SharedState>) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};

        let mut guard = state
            .mic_recorder
            .lock()
            .map_err(|_| "Recorder lock poisoned".to_string())?;
        if let Some((mut old, _)) = guard.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        let wav_path = std::env::temp_dir().join("cluser_native_mic.wav");
        let _ = std::fs::remove_file(&wav_path);

        let swift_rec = r#"
import Foundation
import AVFoundation

let outPath = CommandLine.arguments[1]
let url = URL(fileURLWithPath: outPath)
let settings: [String: Any] = [
    AVFormatIDKey: Int(kAudioFormatLinearPCM),
    AVSampleRateKey: 16000.0,
    AVNumberOfChannelsKey: 1,
    AVLinearPCMBitDepthKey: 16,
    AVLinearPCMIsFloatKey: false,
    AVLinearPCMIsBigEndianKey: false
]
let rec = try AVAudioRecorder(url: url, settings: settings)
rec.prepareToRecord()
guard rec.record() else {
    fputs("Microphone access denied or busy.", stderr)
    exit(2)
}
signal(SIGTERM) { _ in }
signal(SIGINT) { _ in }
// Wait until parent sends newline on stdin (clean stop & flush WAV header!)
_ = readLine()
rec.stop()
exit(0)
"#;
        let child = Command::new("swift")
            .args(["-e", swift_rec])
            .arg(&wav_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start native macOS mic recorder: {e}"))?;
        *guard = Some((child, wav_path));
        Ok("recording".into())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        Err("Native fallback recorder is macOS-only; use browser MediaDevices on Windows.".into())
    }
}

#[cfg(target_os = "macos")]
fn patch_live_wav_header(bytes: &mut [u8]) -> bool {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return false;
    }
    let riff_size = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&riff_size.to_le_bytes());

    // Locate the "data" subchunk dynamically (AVAudioRecorder may insert FLLR/JUNK before data)
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let tag = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        if tag == b"data" {
            let actual_data = (bytes.len() - (pos + 8)) as u32;
            bytes[pos + 4..pos + 8].copy_from_slice(&actual_data.to_le_bytes());
            return actual_data >= 1600;
        }
        let step = 8usize.saturating_add(chunk_size).saturating_add(chunk_size & 1);
        if step == 0 || pos + step > bytes.len() {
            break;
        }
        pos += step;
    }
    false
}

#[tauri::command]
fn peek_native_mic_audio(state: State<'_, SharedState>) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let wav_path = {
            let guard = state
                .mic_recorder
                .lock()
                .map_err(|_| "Recorder lock poisoned".to_string())?;
            guard.as_ref().map(|(_, p)| p.clone())
        };
        let Some(path) = wav_path else {
            return Ok(String::new());
        };
        let Ok(mut bytes) = std::fs::read(&path) else {
            return Ok(String::new());
        };
        if !patch_live_wav_header(&mut bytes) {
            return Ok(String::new());
        }
        Ok(macos_exec::encode_base64_bytes(&bytes))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        Ok(String::new())
    }
}

#[tauri::command]
fn stop_native_mic_record(state: State<'_, SharedState>) -> Result<String, String> {
    use std::io::Write;

    let entry = {
        let mut guard = state
            .mic_recorder
            .lock()
            .map_err(|_| "Recorder lock poisoned".to_string())?;
        guard.take()
    };
    let Some((mut child, wav_path)) = entry else {
        return Err("No active native recording.".into());
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"stop\n");
        let _ = stdin.flush();
    }
    let _ = child.wait();
    if !wav_path.is_file() {
        return Err("No audio captured — check macOS Microphone permission in System Settings.".into());
    }
    let bytes = std::fs::read(&wav_path).map_err(|e| format!("Failed reading recorded WAV: {e}"))?;
    let _ = std::fs::remove_file(&wav_path);
    if bytes.len() < 128 {
        return Err("Recording was too short or silent.".into());
    }
    Ok(macos_exec::encode_base64_bytes(&bytes))
}

#[tauri::command]
async fn send_ai_prompt(
    app: AppHandle,
    state: State<'_, SharedState>,
    request: AiPromptRequest,
) -> Result<AiPromptResponse, String> {
    state.stop_flag.store(false, Ordering::SeqCst);
    position_and_show_hud(&app, "Agent IA en cours...");
    let stop_flag = Arc::clone(&state.stop_flag);
    let browser = state.browser.clone();
    let perm_gate = state.perm_gate.clone();
    let app_for_task = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        call_provider(app_for_task, stop_flag, browser, perm_gate, request)
    })
    .await
    .map_err(|e| format!("Erreur tâche agent: {e}"))?;
    hide_hud(&app);
    // Masquer proprement le curseur IA (sans démonter la fenêtre overlay transparente)
    let app_hide = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(750));
        let _ = app_hide.emit_to("overlay", "ai-cursor-hide", ());
    });
    res
}

#[tauri::command]
async fn desktop_manage(action: String, desktop_id: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use noname_os_adapter::{DesktopAction, OsAdapter};

        let act = match action.trim().to_lowercase().as_str() {
            "create" => DesktopAction::Create,
            "list" => DesktopAction::List,
            "switch" => DesktopAction::Switch,
            "close" => DesktopAction::Close,
            other => return Err(format!("Action bureau inconnue : {other}")),
        };

        #[cfg(target_os = "windows")]
        let mut adapter = noname_os_adapter::windows::WindowsAdapter::default();
        #[cfg(target_os = "macos")]
        let mut adapter = noname_os_adapter::macos::MacosAdapter;
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let mut adapter = noname_os_adapter::mock::MockAdapter::default();

        adapter.manage_desktop(act, desktop_id.as_deref())
    })
    .await
    .map_err(|e| format!("Erreur bureau IA : {e}"))?
}

#[tauri::command]
async fn list_open_windows() -> Result<Vec<OpenWindowDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use noname_os_adapter::OsAdapter;

        #[cfg(target_os = "windows")]
        let mut adapter = noname_os_adapter::windows::WindowsAdapter::default();
        #[cfg(target_os = "macos")]
        let mut adapter = noname_os_adapter::macos::MacosAdapter;
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let mut adapter = noname_os_adapter::mock::MockAdapter::default();

        let wins = adapter.list_windows()?;
        Ok(wins
            .into_iter()
            .take(16)
            .map(|w| OpenWindowDto {
                id: w.id,
                title: w.title,
                is_foreground: w.is_foreground,
                width: w.bounds.w,
                height: w.bounds.h,
            })
            .collect())
    })
    .await
    .map_err(|e| format!("Erreur lecture fenêtres : {e}"))?
}

fn resolve_extension_dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    // En mode dev, toujours privilégier le dossier source extensions/browser-bridge
    #[cfg(debug_assertions)]
    {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        if let Some(repo_root) = manifest_dir.parent().and_then(|p| p.parent()) {
            let dev_ext = repo_root.join("extensions").join("browser-bridge");
            if dev_ext.is_dir() {
                return Some(dev_ext);
            }
        }
    }

    if let Ok(res_dir) = app.path().resource_dir() {
        for bundled in [
            res_dir.join("browser-bridge"),
            res_dir.join("resources").join("browser-bridge"),
        ] {
            if bundled.is_dir() {
                return Some(bundled);
            }
        }
    }

    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(repo_root) = manifest_dir.parent().and_then(|p| p.parent()) {
        let dev_ext = repo_root.join("extensions").join("browser-bridge");
        if dev_ext.is_dir() {
            return Some(dev_ext);
        }
    }
    None
}

#[tauri::command]
fn locate_extension_dir(app: AppHandle) -> String {
    resolve_extension_dir(&app)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "extensions/browser-bridge".to_string())
}

#[tauri::command]
fn open_extension_folder(app: AppHandle) -> Result<String, String> {
    let dir = resolve_extension_dir(&app)
        .ok_or_else(|| "Dossier extensions/browser-bridge introuvable.".to_string())?;
    let path_str = dir.to_string_lossy().to_string();

    // Sélectionner le dossier browser-bridge lui-même (au lieu d'ouvrir ses fichiers .js)
    // pour un glisser-déposer direct dans chrome://extensions
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").args(["-R"]).arg(&dir).status();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path_str))
        .status();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let status = std::process::Command::new("xdg-open").arg(&dir).status();

    match status {
        Ok(_) => Ok(path_str),
        Err(e) => Err(format!("Impossible d'ouvrir le dossier ({path_str}) : {e}")),
    }
}

#[tauri::command]
fn check_accessibility_permission() -> bool {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "ApplicationServices", kind = "framework")]
        extern "C" {
            fn AXIsProcessTrusted() -> bool;
        }
        unsafe { AXIsProcessTrusted() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

#[tauri::command]
fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .status()
            .map_err(|e| format!("Impossible d'ouvrir Réglages Système : {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

#[tauri::command]
async fn list_ollama_models(base_url: Option<String>) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || ai::list_ollama_models(base_url.as_deref()))
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn list_app_extensions() -> Vec<skills::AppExtension> {
    skills::list_all_extensions()
}

#[tauri::command]
fn create_app_extension(
    name: String,
    category: String,
    keywords: String,
    instructions: String,
) -> Result<skills::AppExtension, String> {
    skills::create_user_extension(&name, &category, &keywords, &instructions)
}

#[tauri::command]
fn delete_app_extension(id: String) -> Result<(), String> {
    skills::delete_user_extension(&id)
}

#[tauri::command]
fn open_skills_folder() -> Result<String, String> {
    let dir = skills::resolve_user_skills_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path_str = dir.to_string_lossy().to_string();

    // Sélectionner le dossier browser-bridge lui-même (au lieu d'ouvrir ses fichiers .js)
    // pour un glisser-déposer direct dans chrome://extensions
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").args(["-R"]).arg(&dir).status();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path_str))
        .status();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let status = std::process::Command::new("xdg-open").arg(&dir).status();

    match status {
        Ok(_) => Ok(path_str),
        Err(e) => Err(format!("Impossible d'ouvrir le dossier skills ({path_str}) : {e}")),
    }
}

#[tauri::command]
fn locate_mcp_binary(app: AppHandle) -> McpBinaryInfo {
    resolve_mcp_binary_info(&app)
}

#[tauri::command]
async fn run_mcp_doctor(app: AppHandle) -> Result<String, String> {
    let info = resolve_mcp_binary_info(&app);
    if !info.found {
        return Err(
            "Binaire noname-mcp-server introuvable. Compile-le avec `cargo build --release -p noname-mcp-server` ou utilise l'installateur V1.".into(),
        );
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = std::process::Command::new(&info.path);
        cmd.arg("--doctor");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Impossible d'exécuter {} --doctor : {e}", info.path))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !stdout.is_empty() {
            Ok(stdout)
        } else if !stderr.is_empty() {
            Err(stderr)
        } else {
            Ok("Diagnostic terminé sans sortie.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Erreur diagnostic MCP : {e}"))?
}

#[tauri::command]
fn get_app_status(state: State<SharedState>) -> AppStatus {
    AppStatus {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        mcp_mode: if state.ipc.is_connected() {
            "MCP connecté".to_string()
        } else {
            "MCP local · Prêt".to_string()
        },
        ipc_endpoint: format!("ws://{IPC_ADDR}"),
        ipc_connected: state.ipc.is_connected(),
        browser_endpoint: format!("ws://{BROWSER_BRIDGE_ADDR}"),
        browser_connected: state.browser.is_connected(),
        emergency_shortcut: "Ctrl+Alt+Esc".to_string(),
        invoke_shortcut: if cfg!(target_os = "macos") {
            "⌘⇧Space"
        } else {
            "Ctrl+Shift+Space"
        }
        .to_string(),
        voice_shortcut: if cfg!(target_os = "macos") {
            "⌥⇧Space"
        } else {
            "Ctrl+Alt+Space"
        }
        .to_string(),
    }
}

#[tauri::command]
async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let current = env!("CARGO_PKG_VERSION");
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(4))
            .timeout_read(Duration::from_secs(6))
            .build();
        let response = agent
            .get(GITHUB_RELEASES_LATEST_API)
            .set("Accept", "application/vnd.github+json")
            .set("User-Agent", &format!("Cluser/{current}"))
            .call()
            .map_err(|e| format!("GitHub Releases unreachable: {e}"))?;
        let payload: serde_json::Value = response
            .into_json()
            .map_err(|e| format!("Invalid GitHub Releases response: {e}"))?;
        let tag_name = payload
            .get("tag_name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Missing tag_name in release payload".to_string())?;
        let release_url = payload
            .get("html_url")
            .and_then(|v| v.as_str())
            .and_then(|u| validate_external_https_url(u).ok())
            .unwrap_or(GITHUB_RELEASES_FALLBACK_URL)
            .to_string();
        let body = payload.get("body").and_then(|v| v.as_str()).unwrap_or("");
        let assets = payload
            .get("assets")
            .and_then(|v| v.as_array())
            .map(|v| v.as_slice())
            .unwrap_or(&[]);

        Ok(UpdateCheckResult {
            current_version: current.to_string(),
            latest_version: tag_name.trim_start_matches(['v', 'V']).to_string(),
            update_available: is_newer_version(current, tag_name),
            release_url,
            asset_download_url: pick_platform_release_asset(assets, std::env::consts::OS),
            release_notes_preview: summarize_release_notes(body),
        })
    })
    .await
    .map_err(|e| format!("Update check task failed: {e}"))?
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let safe = validate_external_https_url(&url)?;
    open_external_link(safe);
    Ok(())
}

#[tauri::command]
async fn download_and_launch_update(url: String) -> Result<String, String> {
    let safe_url = validate_github_download_url(&url)?.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::{Read, Write};

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(120))
            .build();
        let response = agent
            .get(&safe_url)
            .set("User-Agent", &format!("Cluser/{}", env!("CARGO_PKG_VERSION")))
            .call()
            .map_err(|e| format!("Failed to download update: {e}"))?;
        let final_url = validate_github_download_url(response.get_url())?.to_string();

        let dir = std::env::temp_dir().join("cluser-updates");
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create update directory: {e}"))?;
        let dest_path = dir.join(sanitize_installer_filename(&final_url, std::env::consts::OS));

        let mut reader = response.into_reader();
        let mut file = std::fs::File::create(&dest_path)
            .map_err(|e| format!("Failed to create installer file: {e}"))?;
        let mut buf = [0u8; 64 * 1024];
        let mut total_bytes: u64 = 0;

        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Download interrupted: {e}"))?;
            if n == 0 {
                break;
            }
            total_bytes = total_bytes.saturating_add(n as u64);
            if total_bytes > MAX_UPDATE_DOWNLOAD_BYTES {
                drop(file);
                let _ = std::fs::remove_file(&dest_path);
                return Err("Installer exceeds 150 MB safety limit.".to_string());
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Failed to write installer: {e}"))?;
        }
        file.flush()
            .map_err(|e| format!("Failed to flush installer: {e}"))?;
        drop(file);

        if total_bytes < 1024 {
            let _ = std::fs::remove_file(&dest_path);
            return Err("Downloaded file is unexpectedly small.".to_string());
        }

        #[cfg(target_os = "windows")]
        {
            std::process::Command::new("explorer")
                .arg(&dest_path)
                .spawn()
                .map_err(|e| format!("Failed to launch installer: {e}"))?;
        }
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&dest_path)
                .spawn()
                .map_err(|e| format!("Failed to open installer: {e}"))?;
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = &dest_path;
        }

        Ok(dest_path.display().to_string())
    })
    .await
    .map_err(|e| format!("Update download task failed: {e}"))?
}

const MAX_TEXT_EXPORT_BYTES: usize = 10 * 1024 * 1024;

fn sanitize_export_filename(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Export filename cannot be empty.".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") {
        return Err("Export filename must not contain path separators or '..'.".to_string());
    }

    let cleaned: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_start_matches('.');
    let lower = cleaned.to_ascii_lowercase();
    let ext_len = if lower.ends_with(".md") {
        3
    } else if lower.ends_with(".json") {
        5
    } else {
        return Err("Only .md and .json export filenames are allowed.".to_string());
    };

    if cleaned.len() <= ext_len {
        return Err("Export filename stem cannot be empty.".to_string());
    }
    if cleaned.len() > 120 {
        return Err("Export filename exceeds 120 characters.".to_string());
    }
    Ok(cleaned.to_string())
}

fn write_text_export_to_dir(
    dir: &std::path::Path,
    filename: &str,
    content: &str,
) -> Result<std::path::PathBuf, String> {
    if content.len() > MAX_TEXT_EXPORT_BYTES {
        return Err("Export content exceeds 10 MB safety limit.".to_string());
    }
    let safe_name = sanitize_export_filename(filename)?;
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create export directory: {e}"))?;
    let dest_path = dir.join(safe_name);
    let tmp_path = dest_path.with_extension(format!(
        "{}.tmp",
        dest_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("txt")
    ));
    std::fs::write(&tmp_path, content.as_bytes())
        .map_err(|e| format!("Failed to write temporary export file: {e}"))?;
    if let Err(err) = std::fs::rename(&tmp_path, &dest_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Failed to finalize export file: {err}"));
    }
    Ok(dest_path)
}

fn resolve_downloads_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(target_os = "windows"))]
    let home = std::env::var_os("HOME");

    if let Some(base) = home {
        let candidate = std::path::PathBuf::from(base).join("Downloads");
        if candidate.is_dir() {
            return candidate;
        }
    }
    std::env::temp_dir().join("cluser-exports")
}

#[tauri::command]
fn save_text_export(filename: String, content: String) -> Result<String, String> {
    let saved = write_text_export_to_dir(&resolve_downloads_dir(), &filename, &content)?;
    Ok(saved.display().to_string())
}

#[tauri::command]
fn read_chat_attachment_path(path: String) -> Result<fs_tools::LoadedChatAttachment, String> {
    fs_tools::load_chat_attachment_from_path(&path)
}

#[tauri::command]
fn read_chat_attachment_bytes(
    name: String,
    bytes: Vec<u8>,
) -> Result<fs_tools::LoadedChatAttachment, String> {
    fs_tools::load_chat_attachment_from_bytes(&name, &bytes)
}

#[tauri::command]
fn trigger_emergency_stop(
    app: AppHandle,
    state: State<SharedState>,
    reason: Option<String>,
) -> Result<(), String> {
    let why = reason.unwrap_or_else(|| "Arrêt demandé par l'utilisateur".to_string());
    execute_emergency_stop(&app, &state, &why);
    Ok(())
}

#[tauri::command]
fn send_permission_decision(
    state: State<SharedState>,
    request_id: String,
    granted: bool,
    remember_for_session: bool,
) -> Result<bool, String> {
    let resolved_local = state
        .perm_gate
        .resolve(&request_id, granted, remember_for_session);
    let sent_ipc = state.ipc.send_command(&json!({
        "type": "permission_response",
        "request_id": request_id,
        "granted": granted,
        "remember_for_session": remember_for_session
    }));
    Ok(resolved_local || sent_ipc)
}

#[tauri::command]
fn resolve_user_takeover(
    state: State<SharedState>,
    request_id: String,
    resume: bool,
) -> Result<bool, String> {
    Ok(state.perm_gate.resolve(&request_id, resume, false))
}

#[tauri::command]
fn save_secure_api_keys(keys: std::collections::HashMap<String, String>) -> Result<String, String> {
    keychain::save_api_keys_secure(&keys)
}

#[tauri::command]
fn load_secure_api_keys() -> Result<Option<std::collections::HashMap<String, String>>, String> {
    keychain::load_api_keys_secure()
}

#[tauri::command]
fn get_keychain_status() -> String {
    keychain::vault_label().to_string()
}

fn extract_gemini_tts_audio_b64(resp: &serde_json::Value) -> Option<String> {
    if let Some(data) = resp
        .get("output_audio")
        .and_then(|o| o.get("data"))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        return Some(data.to_string());
    }
    let steps = resp.get("steps")?.as_array()?;
    let mut last_audio: Option<String> = None;
    for step in steps {
        if step.get("type").and_then(serde_json::Value::as_str) != Some("model_output") {
            continue;
        }
        if let Some(contents) = step.get("content").and_then(serde_json::Value::as_array) {
            for item in contents {
                if item.get("type").and_then(serde_json::Value::as_str) == Some("audio") {
                    if let Some(d) = item
                        .get("data")
                        .and_then(serde_json::Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                    {
                        last_audio = Some(d.to_string());
                    }
                }
            }
        }
    }
    last_audio
}

#[cfg(any(target_os = "macos", test))]
fn pick_best_macos_voice_from_list(list_output: &str, locale: &str) -> Option<String> {
    let lang = locale.trim().to_lowercase();
    let (lang_prefixes, preferred_bases): (&[&str], &[&str]) = match lang.as_str() {
        "fr" => (
            &["fr_FR", "fr_CA", "fr_BE", "fr_CH"],
            &["Audrey", "Aurélie", "Thomas", "Amélie", "Nicolas", "Chantal"],
        ),
        "zh" => (&["zh_CN", "zh_TW", "zh_HK"], &["Tingting", "Meijia", "Sinji"]),
        _ => (
            &["en_US", "en_GB", "en_AU"],
            &["Ava", "Zoe", "Allison", "Samantha", "Daniel", "Serena"],
        ),
    };

    let mut best: Option<(i32, String)> = None;
    for line in list_output.lines() {
        let trimmed = line.trim();
        let Some(hash_idx) = trimmed.find('#') else {
            continue;
        };
        let header = trimmed[..hash_idx].trim();
        let matches_lang = lang_prefixes.iter().any(|p| header.contains(p));
        if !matches_lang {
            continue;
        }
        // Voice name is everything before the locale code (e.g. "Audrey (Premium)    fr_FR")
        let mut voice_name = header.to_string();
        for p in lang_prefixes {
            if let Some(pos) = header.rfind(p) {
                voice_name = header[..pos].trim().to_string();
                break;
            }
        }
        if voice_name.is_empty() {
            continue;
        }
        let low = voice_name.to_lowercase();
        let mut score = 10;
        if low.contains("premium") {
            score += 100;
        } else if low.contains("enhanced") || low.contains("améliorée") {
            score += 70;
        }
        // Prefer natural human voices over Eloquence novelty voices
        if ["grandma", "grandpa", "rocko", "eddy", "flo", "reed", "sandy", "shelley", "jacques"]
            .iter()
            .any(|bad| low.contains(bad))
        {
            score -= 40;
        }
        for (idx, base) in preferred_bases.iter().enumerate() {
            if low.contains(&base.to_lowercase()) {
                score += 40 - (idx as i32 * 4);
                break;
            }
        }
        if best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, voice_name));
        }
    }
    best.map(|(_, name)| name)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn fetch_neural_tts_wav(text: &str, locale: &str) -> Option<Vec<u8>> {
    let keys = keychain::load_api_keys_secure().ok().flatten()?;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(8))
        .build();

    let style_hint = match locale.trim().to_lowercase().as_str() {
        "fr" => "warm, natural, friendly French conversation",
        "zh" => "warm, natural, friendly conversational tone",
        _ => "warm, natural, friendly conversational tone",
    };

    if let Some(gemini_key) = keys.get("gemini").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let body = json!({
            "model": "gemini-3.8-flash-tts",
            "input": [{
                "type": "user_input",
                "content": [{
                    "type": "text",
                    "text": text,
                    "annotations": [{
                        "type": "speech_metadata",
                        "style": style_hint
                    }]
                }]
            }],
            "response_format": { "type": "audio" },
            "generation_config": {
                "speech_config": [{ "voice": "Kore" }]
            }
        });
        if let Ok(resp) = agent
            .post("https://generativelanguage.googleapis.com/v1beta/interactions")
            .set("x-goog-api-key", gemini_key)
            .set("Content-Type", "application/json")
            .send_json(body)
        {
            if let Ok(val) = resp.into_json::<serde_json::Value>() {
                if let Some(b64) = extract_gemini_tts_audio_b64(&val) {
                    if let Ok(bytes) = macos_exec::decode_base64_bytes(&b64) {
                        if bytes.len() > 256 {
                            return Some(bytes);
                        }
                    }
                }
            }
        }
    }

    if let Some(openai_key) = keys.get("openai").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let body = json!({
            "model": "tts-1",
            "voice": "nova",
            "input": text,
            "response_format": "wav"
        });
        if let Ok(resp) = agent
            .post("https://api.openai.com/v1/audio/speech")
            .set("Authorization", &format!("Bearer {openai_key}"))
            .set("Content-Type", "application/json")
            .send_json(body)
        {
            use std::io::Read;
            let mut bytes = Vec::new();
            if resp.into_reader().take(6 * 1024 * 1024).read_to_end(&mut bytes).is_ok()
                && bytes.len() > 256
            {
                return Some(bytes);
            }
        }
    }

    None
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn spawn_local_tts_fallback(clean: &str, locale: &str) -> Option<Child> {
    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};
        let voice = Command::new("say")
            .args(["-v", "?"])
            .output()
            .ok()
            .and_then(|out| {
                let txt = String::from_utf8_lossy(&out.stdout);
                pick_best_macos_voice_from_list(&txt, locale)
            })
            .unwrap_or_else(|| match locale.trim().to_lowercase().as_str() {
                "fr" => "Amélie".to_string(),
                "zh" => "Tingting".to_string(),
                _ => "Samantha".to_string(),
            });
        Command::new("say")
            .args(["-v", &voice, "-r", "174", clean])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .or_else(|_| {
                Command::new("say")
                    .args(["-r", "174", clean])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            })
            .ok()
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let lang_tag = match locale.trim().to_lowercase().as_str() {
            "fr" => "fr-",
            "zh" => "zh-",
            _ => "en-",
        };
        let ps = r#"
Add-Type -AssemblyName System.Speech
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $v = $s.GetInstalledVoices() | Where-Object { $_.Enabled -and $_.VoiceInfo.Culture.Name.ToLower().StartsWith($env:CLUSER_TTS_LOCALE) } | Select-Object -First 1
    if ($v) { $s.SelectVoice($v.VoiceInfo.Name) }
} catch {}
$s.Rate = 0
$s.Speak($env:CLUSER_TTS_TEXT)
"#;
        Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", ps])
            .env("CLUSER_TTS_TEXT", clean)
            .env("CLUSER_TTS_LOCALE", lang_tag)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .ok()
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn cleanup_stale_tts_wavs() {
    let tmp = std::env::temp_dir();
    if let Ok(entries) = std::fs::read_dir(&tmp) {
        let now = std::time::SystemTime::now();
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("cluser_tts_") && s.ends_with(".wav") {
                let is_old = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| now.duration_since(t).ok())
                    .is_some_and(|d| d.as_secs() > 25);
                if is_old {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

#[tauri::command]
fn stop_tts(state: State<SharedState>) -> Result<(), String> {
    state.tts_gen.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut guard) = state.tts_child.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    cleanup_stale_tts_wavs();
    Ok(())
}

#[tauri::command]
fn speak_tts(state: State<SharedState>, text: String, locale: String) -> Result<(), String> {
    let clean: String = text
        .replace(['`', '*', '#', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(500)
        .collect();
    if clean.trim().is_empty() {
        return Ok(());
    }
    let _ = stop_tts(state.clone());
    let my_gen = state.tts_gen.load(Ordering::SeqCst);
    let tts_gen = state.tts_gen.clone();
    let tts_child = state.tts_child.clone();

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        thread::spawn(move || {
            let neural_wav = fetch_neural_tts_wav(&clean, &locale);
            if tts_gen.load(Ordering::SeqCst) != my_gen {
                return;
            }
            let spawned: Option<Child> = if let Some(wav_bytes) = neural_wav {
                let wav_path = std::env::temp_dir().join(format!("cluser_tts_{my_gen}.wav"));
                if std::fs::write(&wav_path, &wav_bytes).is_ok() {
                    #[cfg(target_os = "macos")]
                    {
                        use std::process::{Command, Stdio};
                        Command::new("afplay")
                            .arg(&wav_path)
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                            .ok()
                    }
                    #[cfg(target_os = "windows")]
                    {
                        use std::os::windows::process::CommandExt;
                        use std::process::{Command, Stdio};
                        const CREATE_NO_WINDOW: u32 = 0x08000000;
                        Command::new("powershell")
                            .args([
                                "-NoProfile",
                                "-NonInteractive",
                                "-Command",
                                "$p = New-Object System.Media.SoundPlayer($env:CLUSER_TTS_WAV); $p.PlaySync()",
                            ])
                            .env("CLUSER_TTS_WAV", wav_path.to_string_lossy().to_string())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .creation_flags(CREATE_NO_WINDOW)
                            .spawn()
                            .ok()
                    }
                } else {
                    None
                }
            } else {
                None
            };

            let child_opt = spawned.or_else(|| spawn_local_tts_fallback(&clean, &locale));
            if let Some(child) = child_opt {
                if tts_gen.load(Ordering::SeqCst) != my_gen {
                    let mut c = child;
                    let _ = c.kill();
                    let _ = c.wait();
                    return;
                }
                if let Ok(mut guard) = tts_child.lock() {
                    *guard = Some(child);
                }
            }
        });
        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (my_gen, tts_gen, tts_child, locale);
        Ok(())
    }
}

#[tauri::command]
fn send_pause_state(state: State<SharedState>, paused: bool) -> Result<bool, String> {
    if !paused {
        state.stop_flag.store(false, Ordering::SeqCst);
    }
    let sent = state.ipc.send_command(&json!({
        "type": "set_paused",
        "paused": paused
    }));
    Ok(sent)
}

#[tauri::command]
fn set_overlay_visible(app: AppHandle, visible: bool) -> Result<bool, String> {
    let _ = configure_overlay_window(&app)?;
    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| "Overlay window not found".to_string())?;

    if visible {
        overlay.show().map_err(|e| e.to_string())?;
        let _ = overlay.set_visible_on_all_workspaces(true);
    let _ = overlay.set_always_on_top(true);
    let _ = overlay.set_ignore_cursor_events(true);
    } else {
        let _ = app.emit_to("overlay", "ai-cursor-hide", ());
        overlay.hide().map_err(|e| e.to_string())?;
    }
    Ok(visible)
}

#[tauri::command]
fn emit_cursor_move(app: AppHandle, payload: CursorMovePayload) -> Result<(), String> {
    let _ = configure_overlay_window(&app)?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.show();
        let _ = overlay.set_visible_on_all_workspaces(true);
    let _ = overlay.set_always_on_top(true);
    let _ = overlay.set_ignore_cursor_events(true);
    }
    app.emit_to("overlay", "ai-cursor-move", payload)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn emit_cursor_click(app: AppHandle, payload: CursorClickPayload) -> Result<(), String> {
    app.emit_to("overlay", "ai-cursor-click", payload)
        .map_err(|e| e.to_string())
}

fn demo_step_labels(locale: Option<&str>) -> [&'static str; 4] {
    match locale
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("fr") => [
            "Lecture arbre UI · 58 tok",
            "Clic · Champ recherche",
            "Clic · Bouton Valider",
            "Delta UI · Terminé (19 tok)",
        ],
        Some("zh") => [
            "读取 UI 树 · 58 tok",
            "点击 · 搜索框",
            "点击 · 确认按钮",
            "UI 增量 · 完成 (19 tok)",
        ],
        _ => [
            "Read UI tree · 58 tok",
            "Click · Search input",
            "Click · Submit button",
            "UI delta · Done (19 tok)",
        ],
    }
}

#[tauri::command]
fn run_cursor_demo(
    app: AppHandle,
    state: State<SharedState>,
    locale: Option<String>,
) -> Result<(), String> {
    state.stop_flag.store(false, Ordering::SeqCst);
    let stop_flag = Arc::clone(&state.stop_flag);
    let screen = configure_overlay_window(&app)?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        overlay.show().map_err(|e| e.to_string())?;
        let _ = overlay.set_visible_on_all_workspaces(true);
        let _ = overlay.set_always_on_top(true);
        let _ = overlay.set_ignore_cursor_events(true);
    }

    let w = screen.width;
    let h = screen.height;
    let labels = demo_step_labels(locale.as_deref());

    thread::spawn(move || {
        let steps = vec![
            (
                w * 0.28,
                h * 0.30,
                labels[0],
                Some(RectPayload {
                    x: w * 0.22,
                    y: h * 0.25,
                    w: 220.0,
                    h: 72.0,
                }),
                false,
            ),
            (
                w * 0.56,
                h * 0.36,
                labels[1],
                Some(RectPayload {
                    x: w * 0.48,
                    y: h * 0.33,
                    w: 260.0,
                    h: 44.0,
                }),
                true,
            ),
            (
                w * 0.68,
                h * 0.58,
                labels[2],
                Some(RectPayload {
                    x: w * 0.63,
                    y: h * 0.55,
                    w: 150.0,
                    h: 42.0,
                }),
                true,
            ),
            (w * 0.42, h * 0.66, labels[3], None, false),
        ];

        for (x, y, label, bounds, should_click) in steps {
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            let _ = app.emit_to(
                "overlay",
                "ai-cursor-move",
                CursorMovePayload {
                    x,
                    y,
                    label: Some(label.to_string()),
                    target_bounds: bounds,
                },
            );
            let _ = app.emit_to(
                "main",
                "demo-cursor-step",
                CursorMovePayload {
                    x: x.round(),
                    y: y.round(),
                    label: Some(label.to_string()),
                    target_bounds: None,
                },
            );
            thread::sleep(Duration::from_millis(620));

            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            if should_click {
                let _ = app.emit_to(
                    "overlay",
                    "ai-cursor-click",
                    CursorClickPayload {
                        x,
                        y,
                        button: "left".to_string(),
                        double_click: false,
                    },
                );
                thread::sleep(Duration::from_millis(480));
            }
        }
        thread::sleep(Duration::from_millis(750));
        let _ = app.emit_to("overlay", "ai-cursor-hide", ());
    });

    Ok(())
}

fn show_main_window(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

fn open_external_link(url: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(url).spawn();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = url;
    }
}

fn handle_menu_action(app: &AppHandle, id: &str) {
    match id {
        "tray_open" | "menu_open" => show_main_window(app),
        "tray_new_prompt" | "menu_new_prompt" => {
            show_main_window(app);
            let _ = app.emit_to("main", "tray-navigate", json!({ "tab": "prompt", "new_chat": true }));
        }
        "tray_toggle_pause" | "menu_toggle_pause" => {
            let _ = app.emit_to("main", "tray-toggle-pause", ());
        }
        "tray_stop" | "menu_stop" => {
            let state = app.state::<SharedState>();
            execute_emergency_stop(app, &state, "Emergency stop triggered from menu bar");
        }
        "tray_mode_supervised" | "menu_mode_supervised" => {
            let _ = app.emit_to("main", "tray-set-mode", "supervised");
        }
        "tray_mode_autonomous" | "menu_mode_autonomous" => {
            let _ = app.emit_to("main", "tray-set-mode", "autonomous");
        }
        "tray_nav_prompt" | "menu_nav_prompt" => {
            show_main_window(app);
            let _ = app.emit_to("main", "tray-navigate", json!({ "tab": "prompt" }));
        }
        "tray_nav_activity" | "menu_nav_activity" => {
            show_main_window(app);
            let _ = app.emit_to("main", "tray-navigate", json!({ "tab": "activity" }));
        }
        "tray_nav_desktop" | "menu_nav_desktop" => {
            show_main_window(app);
            let _ = app.emit_to("main", "tray-navigate", json!({ "tab": "desktop" }));
        }
        "tray_nav_extensions" | "menu_nav_extensions" => {
            show_main_window(app);
            let _ = app.emit_to("main", "tray-navigate", json!({ "tab": "extensions" }));
        }
        "tray_nav_permissions" | "menu_nav_permissions" => {
            show_main_window(app);
            let _ = app.emit_to(
                "main",
                "tray-navigate",
                json!({ "tab": "settings", "subtab": "permissions" }),
            );
        }
        "tray_nav_settings" | "menu_settings" => {
            show_main_window(app);
            let _ = app.emit_to(
                "main",
                "tray-navigate",
                json!({ "tab": "settings", "subtab": "general" }),
            );
        }
        "menu_toggle_sidebar" => {
            show_main_window(app);
            let _ = app.emit_to("main", "tray-toggle-sidebar", ());
        }
        "tray_accessibility" | "menu_accessibility" => {
            let _ = open_accessibility_settings();
        }
        "tray_docs" | "menu_docs" => {
            open_external_link("https://github.com/touregaming48-prog/Cluser");
        }
        "menu_security" => {
            open_external_link("https://github.com/touregaming48-prog/Cluser/blob/main/SECURITY.md");
        }
        "menu_issue" => {
            open_external_link("https://github.com/touregaming48-prog/Cluser/issues");
        }
        "tray_quit" => {
            let state = app.state::<SharedState>();
            execute_emergency_stop(app, &state, "Closing Cluser");
            app.exit(0);
        }
        _ => {}
    }
}

fn setup_app_menu(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    // 1. Cluser (Application menu on macOS)
    let settings_item = MenuItem::with_id(app, "menu_settings", "Settings…", true, Some("CmdOrCtrl+,"))?;
    let app_sub = Submenu::with_items(
        app,
        "Cluser",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("About Cluser"), None)?,
            &PredefinedMenuItem::separator(app)?,
            &settings_item,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some("Quit Cluser"))?,
        ],
    )?;

    // 2. File
    let new_prompt = MenuItem::with_id(app, "menu_new_prompt", "New Prompt", true, Some("CmdOrCtrl+N"))?;
    let file_sub = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &new_prompt,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    // 3. Edit (preserves native macOS Cmd+C/V/X/A/Z everywhere)
    let edit_sub = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    // 4. View
    let toggle_sidebar = MenuItem::with_id(app, "menu_toggle_sidebar", "Toggle Sidebar", true, Some("CmdOrCtrl+B"))?;
    let nav_prompt = MenuItem::with_id(app, "menu_nav_prompt", "Prompt", true, Some("CmdOrCtrl+1"))?;
    let nav_activity = MenuItem::with_id(app, "menu_nav_activity", "Activity", true, Some("CmdOrCtrl+2"))?;
    let nav_desktop = MenuItem::with_id(app, "menu_nav_desktop", "AI Desktop", true, Some("CmdOrCtrl+3"))?;
    let nav_ext = MenuItem::with_id(app, "menu_nav_extensions", "Extensions", true, Some("CmdOrCtrl+4"))?;
    let nav_perm = MenuItem::with_id(
        app,
        "menu_nav_permissions",
        "Permissions & Displays",
        true,
        Some("CmdOrCtrl+5"),
    )?;
    let view_sub = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &toggle_sidebar,
            &PredefinedMenuItem::separator(app)?,
            &nav_prompt,
            &nav_activity,
            &nav_desktop,
            &nav_ext,
            &nav_perm,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;

    // 5. Agent (quick control right from the Apple top bar!)
    let mode_sup = MenuItem::with_id(app, "menu_mode_supervised", "Supervised Mode (Ask)", true, None::<&str>)?;
    let mode_auto = MenuItem::with_id(app, "menu_mode_autonomous", "Autonomous Mode", true, None::<&str>)?;
    let toggle_pause = MenuItem::with_id(app, "menu_toggle_pause", "Pause / Resume AI", true, Some("CmdOrCtrl+Shift+P"))?;
    let stop_item = MenuItem::with_id(app, "menu_stop", "Emergency Stop (Ctrl+Alt+Esc)", true, None::<&str>)?;
    let agent_sub = Submenu::with_items(
        app,
        "Agent",
        true,
        &[
            &mode_sup,
            &mode_auto,
            &PredefinedMenuItem::separator(app)?,
            &toggle_pause,
            &stop_item,
        ],
    )?;

    // 6. Window
    let window_sub = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    // 7. Help
    let docs_item = MenuItem::with_id(app, "menu_docs", "Cluser Documentation (GitHub)", true, None::<&str>)?;
    let sec_item = MenuItem::with_id(app, "menu_security", "Security Policy", true, None::<&str>)?;
    let issue_item = MenuItem::with_id(app, "menu_issue", "Report an Issue…", true, None::<&str>)?;
    #[cfg(target_os = "macos")]
    let help_sub = {
        let ax_item = MenuItem::with_id(
            app,
            "menu_accessibility",
            "Open macOS Accessibility Settings…",
            true,
            None::<&str>,
        )?;
        Submenu::with_items(
            app,
            "Help",
            true,
            &[
                &docs_item,
                &sec_item,
                &issue_item,
                &PredefinedMenuItem::separator(app)?,
                &ax_item,
            ],
        )?
    };
    #[cfg(not(target_os = "macos"))]
    let help_sub = Submenu::with_items(app, "Help", true, &[&docs_item, &sec_item, &issue_item])?;

    let menu = Menu::with_items(
        app,
        &[&app_sub, &file_sub, &edit_sub, &view_sub, &agent_sub, &window_sub, &help_sub],
    )?;
    app.set_menu(menu)?;
    app.on_menu_event(|app_handle, event| {
        handle_menu_action(app_handle, event.id.as_ref());
    });
    Ok(())
}

fn setup_system_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let tray_hdr_label = format!("Cluser v{} · Local AI Engine", env!("CARGO_PKG_VERSION"));
    let status_header = MenuItem::with_id(
        app,
        "tray_status_hdr",
        &tray_hdr_label,
        false,
        None::<&str>,
    )?;
    let open_item = MenuItem::with_id(app, "tray_open", "Open Cluser", true, None::<&str>)?;
    let new_prompt = MenuItem::with_id(app, "tray_new_prompt", "New Prompt", true, None::<&str>)?;
    let pause_item = MenuItem::with_id(app, "tray_toggle_pause", "Pause / Resume AI", true, None::<&str>)?;
    let stop_item = MenuItem::with_id(
        app,
        "tray_stop",
        "Emergency Stop (Ctrl+Alt+Esc)",
        true,
        None::<&str>,
    )?;

    let mode_sup = MenuItem::with_id(app, "tray_mode_supervised", "Supervised (Ask)", true, None::<&str>)?;
    let mode_auto = MenuItem::with_id(app, "tray_mode_autonomous", "Autonomous", true, None::<&str>)?;
    let mode_sub = Submenu::with_items(app, "Control Mode", true, &[&mode_sup, &mode_auto])?;

    let nav_desktop = MenuItem::with_id(app, "tray_nav_desktop", "AI Desktop & Cursor", true, None::<&str>)?;
    let nav_ext = MenuItem::with_id(app, "tray_nav_extensions", "Extensions", true, None::<&str>)?;
    let nav_perm = MenuItem::with_id(app, "tray_nav_permissions", "Permissions & Displays", true, None::<&str>)?;
    let nav_settings = MenuItem::with_id(app, "tray_nav_settings", "Settings…", true, None::<&str>)?;
    let docs_item = MenuItem::with_id(app, "tray_docs", "Documentation (GitHub)", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "tray_quit", "Quit Cluser", true, None::<&str>)?;

    #[cfg(target_os = "macos")]
    let menu = {
        let ax_item = MenuItem::with_id(
            app,
            "tray_accessibility",
            "macOS Accessibility Settings…",
            true,
            None::<&str>,
        )?;
        Menu::with_items(
            app,
            &[
                &status_header,
                &PredefinedMenuItem::separator(app)?,
                &open_item,
                &new_prompt,
                &pause_item,
                &stop_item,
                &PredefinedMenuItem::separator(app)?,
                &mode_sub,
                &PredefinedMenuItem::separator(app)?,
                &nav_desktop,
                &nav_ext,
                &nav_perm,
                &nav_settings,
                &PredefinedMenuItem::separator(app)?,
                &ax_item,
                &docs_item,
                &PredefinedMenuItem::separator(app)?,
                &quit_item,
            ],
        )?
    };
    #[cfg(not(target_os = "macos"))]
    let menu = Menu::with_items(
        app,
        &[
            &status_header,
            &PredefinedMenuItem::separator(app)?,
            &open_item,
            &new_prompt,
            &pause_item,
            &stop_item,
            &PredefinedMenuItem::separator(app)?,
            &mode_sub,
            &PredefinedMenuItem::separator(app)?,
            &nav_desktop,
            &nav_ext,
            &nav_perm,
            &nav_settings,
            &PredefinedMenuItem::separator(app)?,
            &docs_item,
            &PredefinedMenuItem::separator(app)?,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("cluser-tray")
        .menu(&menu)
        .tooltip("Cluser — AI Desktop Engine (Ctrl+Alt+Esc to stop)")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            handle_menu_action(app, event.id.as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    #[cfg(target_os = "macos")]
    {
        if let Ok(tpl_icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-icon.png")) {
            builder = builder.icon_templated(tpl_icon);
        } else if let Some(icon) = app.default_window_icon().cloned() {
            builder = builder.icon(icon);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(icon) = app.default_window_icon().cloned() {
            builder = builder.icon(icon);
        }
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let emergency_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Escape);
    #[cfg(target_os = "macos")]
    let invoke_shortcut = Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), Code::Space);
    #[cfg(not(target_os = "macos"))]
    let invoke_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);

    #[cfg(target_os = "macos")]
    let voice_shortcut = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::Space);
    #[cfg(not(target_os = "macos"))]
    let voice_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);

    let start_in_background = std::env::args().any(|a| a == "--background" || a == "--tray");

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if shortcut == &emergency_shortcut {
                        let state = app.state::<SharedState>();
                        execute_emergency_stop(app, &state, "Raccourci global Ctrl+Alt+Esc");
                    } else if shortcut == &invoke_shortcut {
                        show_main_window(app);
                        let _ = app.emit_to("main", "global-quick-invoke", json!({ "voice": false }));
                    } else if shortcut == &voice_shortcut {
                        show_main_window(app);
                        let _ = app.emit_to("main", "global-quick-invoke", json!({ "voice": true }));
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let ipc = IpcBridge::start(app.handle().clone());
            let browser = BrowserBridge::start(app.handle().clone());
            app.manage(SharedState {
                stop_flag: Arc::new(AtomicBool::new(false)),
                ipc,
                browser,
                perm_gate: PermissionGate::new(),
                mic_recorder: Mutex::new(None),
                tts_child: Arc::new(Mutex::new(None)),
                tts_gen: Arc::new(AtomicU64::new(0)),
            });
            let _ = configure_overlay_window(app.handle());
            let _ = setup_app_menu(app);
            let _ = setup_system_tray(app);
            let _ = app.global_shortcut().register(emergency_shortcut);
            let _ = app.global_shortcut().register(invoke_shortcut);
            let _ = app.global_shortcut().register(voice_shortcut);

            // Mode arrière-plan transparent (--background / --tray) :
            // pas de grosse fenêtre au démarrage, mais icône Tray + pont MCP + curseur/HUD prêts.
            if start_in_background {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    let state = window.app_handle().state::<SharedState>();
                    // Si un CLI externe (agy, Claude Code...) est connecté via MCP, masquer dans la barre
                    // de menu plutôt que couper la session en cours.
                    if state.ipc.is_connected() {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            send_ai_prompt,
            get_app_status,
            check_for_updates,
            open_external_url,
            download_and_launch_update,
            save_text_export,
            read_chat_attachment_path,
            read_chat_attachment_bytes,
            trigger_emergency_stop,
            send_permission_decision,
            resolve_user_takeover,
            save_secure_api_keys,
            load_secure_api_keys,
            get_keychain_status,
            speak_tts,
            stop_tts,
            send_pause_state,
            set_overlay_visible,
            emit_cursor_move,
            emit_cursor_click,
            run_cursor_demo,
            desktop_manage,
            list_open_windows,
            locate_mcp_binary,
            run_mcp_doctor,
            locate_extension_dir,
            open_extension_folder,
            list_app_extensions,
            create_app_extension,
            delete_app_extension,
            open_skills_folder,
            check_accessibility_permission,
            open_accessibility_settings,
            list_ollama_models,
            list_monitors,
            transcribe_voice_audio,
            replay_macro,
            start_native_mic_record,
            peek_native_mic_audio,
            stop_native_mic_record
        ])
        .build(tauri::generate_context!())
        .expect("error while building Cluser Tauri application")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main_window(app_handle);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}

#[cfg(all(test, target_os = "macos"))]
mod live_wav_tests {
    use super::patch_live_wav_header;

    #[test]
    fn patch_live_wav_header_fixes_in_progress_recording_sizes() {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&0u32.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&[0u8; 16]);
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&0u32.to_le_bytes());
        wav.extend_from_slice(&vec![1u8; 3200]);

        assert!(patch_live_wav_header(&mut wav));
        let riff_sz = u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize;
        let data_sz = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(riff_sz, wav.len() - 8);
        assert_eq!(data_sz, 3200);
    }
}

#[cfg(test)]
mod update_checker_tests {
    use super::{
        is_newer_version, pick_platform_release_asset, summarize_release_notes,
        validate_external_https_url,
    };
    use serde_json::json;

    #[test]
    fn is_newer_version_handles_semver_and_prereleases() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
        assert!(is_newer_version("1.0.0", "v2.0.0"));
        assert!(is_newer_version("1.0.0-beta.1", "v1.0.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0-rc.1"));
        assert!(!is_newer_version("1.0.0", "invalid"));
    }

    #[test]
    fn pick_platform_release_asset_selects_installer_per_os() {
        let assets = vec![
            json!({
                "name": "noname-mcp-server-windows-x64.exe",
                "browser_download_url": "https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/noname-mcp-server-windows-x64.exe"
            }),
            json!({
                "name": "Cluser_1.1.0_x64_en-US.msi",
                "browser_download_url": "https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_x64_en-US.msi"
            }),
            json!({
                "name": "Cluser_1.1.0_x64-setup.exe",
                "browser_download_url": "https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_x64-setup.exe"
            }),
            json!({
                "name": "Cluser_1.1.0_aarch64.dmg",
                "browser_download_url": "https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_aarch64.dmg"
            }),
        ];
        assert_eq!(
            pick_platform_release_asset(&assets, "windows").as_deref(),
            Some("https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_x64-setup.exe")
        );
        assert_eq!(
            pick_platform_release_asset(&assets, "macos").as_deref(),
            Some("https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_aarch64.dmg")
        );

        let msi_only = vec![
            json!({
                "name": "Cluser_1.1.0_x64-setup.exe",
                "browser_download_url": "http://insecure.example.com/setup.exe"
            }),
            json!({
                "name": "Cluser_1.1.0_x64_en-US.msi",
                "browser_download_url": "https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_x64_en-US.msi"
            }),
        ];
        assert_eq!(
            pick_platform_release_asset(&msi_only, "windows").as_deref(),
            Some("https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_x64_en-US.msi")
        );
    }

    #[test]
    fn validate_external_https_url_blocks_unsafe_schemes() {
        assert!(validate_external_https_url(
            "https://github.com/touregaming48-prog/Cluser/releases/tag/v1.1.0"
        )
        .is_ok());
        assert!(
            validate_external_https_url("http://github.com/touregaming48-prog/Cluser").is_err()
        );
        assert!(validate_external_https_url("file:///C:/Windows/System32").is_err());
        assert!(validate_external_https_url("javascript:alert(1)").is_err());
        assert!(validate_external_https_url("https://example.com/a b").is_err());
        assert!(validate_external_https_url("https://example.com/\"bad").is_err());
    }

    #[test]
    fn summarize_release_notes_handles_multibyte_utf8() {
        let notes = format!("Mise à jour été 🚀\n\n{}", "éàç ".repeat(100));
        let summary = summarize_release_notes(&notes);
        assert!(summary.ends_with('…'));
        assert!(summary.chars().count() <= 241);
    }

    #[test]
    fn validate_github_download_url_allows_only_github_hosts() {
        use super::validate_github_download_url;
        assert!(validate_github_download_url(
            "https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_x64-setup.exe"
        )
        .is_ok());
        assert!(validate_github_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/123/Cluser.exe"
        )
        .is_ok());
        assert!(validate_github_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123/Cluser.dmg"
        )
        .is_ok());
        assert!(validate_github_download_url("https://evil.com/Cluser-setup.exe").is_err());
        assert!(validate_github_download_url("https://github.com.evil.com/setup.exe").is_err());
        assert!(validate_github_download_url("http://github.com/setup.exe").is_err());
    }

    #[test]
    fn sanitize_installer_filename_strips_traversal_and_enforces_extension() {
        use super::sanitize_installer_filename;
        assert_eq!(
            sanitize_installer_filename(
                "https://github.com/touregaming48-prog/Cluser/releases/download/v1.1.0/Cluser_1.1.0_x64-setup.exe?token=abc",
                "windows"
            ),
            "Cluser_1.1.0_x64-setup.exe"
        );
        assert_eq!(
            sanitize_installer_filename("https://github.com/a/..evil.exe", "windows"),
            "Cluser-update-setup.exe"
        );
        assert_eq!(
            sanitize_installer_filename("https://github.com/a/notes.txt", "windows"),
            "Cluser-update-setup.exe"
        );
        assert_eq!(
            sanitize_installer_filename("https://github.com/a/notes.txt", "macos"),
            "Cluser-update.dmg"
        );
    }
}

#[cfg(test)]
mod text_export_tests {
    use super::{sanitize_export_filename, write_text_export_to_dir};

    #[test]
    fn sanitize_export_filename_allows_md_and_json_only() {
        assert_eq!(
            sanitize_export_filename("cluser-session-123.md").unwrap(),
            "cluser-session-123.md"
        );
        assert_eq!(
            sanitize_export_filename("cluser settings (v1).JSON").unwrap(),
            "cluser_settings__v1_.JSON"
        );
        assert!(sanitize_export_filename("script.exe").is_err());
        assert!(sanitize_export_filename("payload.ps1").is_err());
        assert!(sanitize_export_filename(".md").is_err());
    }

    #[test]
    fn sanitize_export_filename_blocks_traversal_and_executables() {
        assert!(sanitize_export_filename("../secret.md").is_err());
        assert!(sanitize_export_filename("sub/file.md").is_err());
        assert!(sanitize_export_filename("sub\\file.json").is_err());
        assert!(sanitize_export_filename("a..b.md").is_err());
        assert!(sanitize_export_filename("   ").is_err());
        assert!(sanitize_export_filename(&format!("{}.md", "a".repeat(120))).is_err());
    }

    #[test]
    fn write_text_export_to_dir_persists_utf8_content() {
        let dir = std::env::temp_dir().join(format!(
            "cluser_text_export_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let content = "# Cluser Session\n\nRésumé été 🚀 — accents éàç\n";
        let path = write_text_export_to_dir(&dir, "cluser-session-utf8.md", content).unwrap();
        let read_back = std::fs::read_to_string(&path).unwrap();
        assert_eq!(read_back, content);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod replay_macro_tests {
    use super::{validate_replay_steps, ReplayStep, MAX_REPLAY_MACRO_STEPS};
    use serde_json::json;

    #[test]
    fn replay_macro_validator_enforces_bounds_and_blocks_meta_tools() {
        assert!(validate_replay_steps(&[]).is_err());

        let valid = vec![ReplayStep {
            tool: "open_search".into(),
            args: json!({ "site": "wikipedia", "query": "Rust" }),
        }];
        assert!(validate_replay_steps(&valid).is_ok());

        let too_many: Vec<ReplayStep> = (0..=MAX_REPLAY_MACRO_STEPS)
            .map(|_| ReplayStep {
                tool: "wait_ms".into(),
                args: json!({ "ms": 10 }),
            })
            .collect();
        assert!(validate_replay_steps(&too_many).is_err());

        let empty_name = vec![ReplayStep {
            tool: "   ".into(),
            args: json!({}),
        }];
        assert!(validate_replay_steps(&empty_name).is_err());

        for blocked in [
            "batch_actions",
            "update_plan",
            "request_user_takeover",
            "inspect_canvas",
            "inspect_screen",
        ] {
            let steps = vec![ReplayStep {
                tool: blocked.into(),
                args: json!({}),
            }];
            assert!(
                validate_replay_steps(&steps).is_err(),
                "meta tool '{blocked}' must be blocked in replay_macro"
            );
        }
    }

    #[test]
    fn summarize_macro_step_output_keeps_meaningful_lines() {
        let sample = "FENÊTRES OUVERTES :\n\nCluser — AI Desktop\nParamètres\nExplorateur\nCinquième ligne";
        let summary = super::summarize_macro_step_output(sample);
        assert_eq!(
            summary,
            "FENÊTRES OUVERTES : · Cluser — AI Desktop · Paramètres · Explorateur"
        );
        let long_utf8 = "éàçœ ".repeat(80);
        let capped = super::summarize_macro_step_output(&long_utf8);
        assert_eq!(capped.chars().count(), 220);
    }
}

#[cfg(test)]
mod tts_tests {
    use super::*;

    #[test]
    fn extract_gemini_tts_audio_supports_both_shapes() {
        let shorthand = json!({ "output_audio": { "data": "UklGRg==" } });
        assert_eq!(extract_gemini_tts_audio_b64(&shorthand).as_deref(), Some("UklGRg=="));

        let rest_steps = json!({
            "steps": [
                { "type": "user_input", "content": [{ "type": "text", "text": "hi" }] },
                { "type": "model_output", "content": [{ "type": "audio", "data": "OLD" }] },
                { "type": "model_output", "content": [{ "type": "audio", "data": "FINAL_WAV" }] }
            ]
        });
        assert_eq!(extract_gemini_tts_audio_b64(&rest_steps).as_deref(), Some("FINAL_WAV"));
        assert!(extract_gemini_tts_audio_b64(&json!({})).is_none());
    }

    #[test]
    fn pick_best_macos_voice_prefers_premium_and_avoids_novelty() {
        let sample = "\
Jacques             fr_FR    # Bonjour\n\
Eddy (Français (France)) fr_FR    # Bonjour\n\
Amélie              fr_CA    # Bonjour\n\
Thomas (Français (France)) fr_FR    # Bonjour\n\
Audrey (Premium)    fr_FR    # Bonjour\n\
Samantha            en_US    # Hello\n";
        assert_eq!(
            pick_best_macos_voice_from_list(sample, "fr").as_deref(),
            Some("Audrey (Premium)")
        );
        assert_eq!(
            pick_best_macos_voice_from_list(sample, "en").as_deref(),
            Some("Samantha")
        );

        let basic_only = "\
Jacques             fr_FR    # Bonjour\n\
Thomas (Français (France)) fr_FR    # Bonjour\n\
Amélie              fr_CA    # Bonjour\n";
        assert_eq!(
            pick_best_macos_voice_from_list(basic_only, "fr").as_deref(),
            Some("Thomas (Français (France))")
        );
    }
}
