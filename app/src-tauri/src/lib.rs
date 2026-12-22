use serde::Serialize;

#[derive(Serialize)]
struct AppStatus {
    platform: String,
    mcp_mode: String,
}

#[tauri::command]
fn get_app_status() -> AppStatus {
    AppStatus {
        platform: std::env::consts::OS.to_string(),
        mcp_mode: "Simulation locale (B1)".to_string(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_app_status])
        .run(tauri::generate_context!())
        .expect("error while running NoNameProject Tauri application");
}
