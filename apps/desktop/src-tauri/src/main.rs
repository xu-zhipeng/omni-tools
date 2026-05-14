#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod services;
mod state;

use state::AppState;
use tauri::{Manager, State};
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
fn get_settings(state: State<'_, AppState>) -> Result<omni_core::AppSettings, String> {
    state.load_settings().map_err(|error| error.to_string())
}

#[tauri::command]
fn update_settings(
    state: State<'_, AppState>,
    settings: omni_core::AppSettings,
) -> Result<omni_core::AppSettings, String> {
    state
        .save_settings(&settings)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn reset_settings(state: State<'_, AppState>) -> Result<omni_core::AppSettings, String> {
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
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                clipboard_monitor_loop(handle);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            hello,
            get_settings,
            update_settings,
            reset_settings,
            commands::list_clipboard_items,
            commands::copy_clipboard_item,
            commands::delete_clipboard_item,
            commands::toggle_clipboard_favorite,
            commands::clear_clipboard_history,
            commands::set_clipboard_paused,
            commands::list_quick_links,
            commands::create_quick_link,
            commands::update_quick_link,
            commands::delete_quick_link,
            commands::open_quick_link,
            commands::fetch_quick_link_icon,
            commands::list_app_shortcuts,
            commands::create_app_shortcut,
            commands::update_app_shortcut,
            commands::delete_app_shortcut,
            commands::launch_app_shortcut,
            commands::validate_app_shortcut_path,
            commands::read_app_metadata,
            commands::search_all,
            commands::execute_search_result,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run tauri application");
}

fn clipboard_monitor_loop(handle: tauri::AppHandle) {
    let poll_interval = std::time::Duration::from_millis(500);
    info!("clipboard monitor started");

    loop {
        std::thread::sleep(poll_interval);

        let state = handle.state::<AppState>();
        let connection = match state.connection.lock() {
            Ok(guard) => guard,
            Err(_) => {
                tracing::warn!("clipboard monitor: database lock poisoned");
                continue;
            }
        };

        let settings = match state
            .settings_service
            .load_or_initialize(&connection, state.platform)
        {
            Ok(s) => s.clipboard,
            Err(error) => {
                tracing::warn!(%error, "clipboard monitor: failed to load settings");
                continue;
            }
        };

        if let Err(error) = state.clipboard_service.record_if_new(&connection, &settings) {
            tracing::warn!(%error, "clipboard monitor: failed to record clipboard content");
        }
    }
}
