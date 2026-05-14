#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod services;
mod state;

use omni_core::AppSettings;
use state::AppState;
use tauri::State;
use tracing::info;

fn init_logging() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(true)
        .try_init();
}

#[tauri::command]
fn hello(state: State<'_, AppState>) -> String {
    format!("{} 桌面端已启动。", state.app_name)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.load_settings().map_err(|error| error.to_string())
}

#[tauri::command]
fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    state
        .save_settings(&settings)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn reset_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.reset_settings().map_err(|error| error.to_string())
}

fn main() {
    init_logging();
    info!(
        app = omni_core::APP_NAME,
        storage_ready = omni_storage::storage_ready(),
        platform_ready = omni_platform::platform_ready(),
        "starting desktop application"
    );

    let app_state = AppState::new().expect("failed to initialize application state");
    info!(platform = ?app_state.platform, "application state initialized");

    tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            hello,
            get_settings,
            update_settings,
            reset_settings
        ])
        .run(tauri::generate_context!())
        .expect("failed to run tauri application");
}
