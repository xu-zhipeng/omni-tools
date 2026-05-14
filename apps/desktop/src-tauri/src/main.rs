#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod services;
mod state;

use state::AppState;
use tauri::{Emitter, Manager, State};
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

            // 启动剪切板监控线程
            std::thread::spawn(move || {
                clipboard_monitor_loop(handle);
            });

            // 启动全局快捷键监听线程
            let handle_hotkey = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = hotkey_listener_loop(handle_hotkey) {
                    tracing::error!(%e, "全局快捷键监听线程启动失败");
                }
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

fn hotkey_listener_loop(handle: tauri::AppHandle) -> Result<(), String> {
    let state = handle.state::<AppState>();
    let registered = state
        .hotkey_service
        .lock()
        .map_err(|_| "快捷键服务状态异常".to_string())?
        .registered_hotkeys()
        .clone();
    drop(state);

    if registered.is_empty() {
        info!("没有配置的全局快捷键，跳过监听");
        return Ok(());
    }

    let registrations: Vec<(String, String)> = registered.into_iter().collect();
    let rx = omni_platform::windows::hotkey::start_hotkey_listener(registrations)?;

    info!("全局快捷键监听已就绪");

    while let Ok(event) = rx.recv() {
        // 将应用窗口提到前台（即使被其他窗口覆盖或最小化）
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.unminimize();
            // Windows 前景窗口策略限制下，短时置顶确保窗口弹出
            let win = window.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(50));
                let _ = win.set_always_on_top(false);
            });
            let _ = window.set_always_on_top(true);
            let _ = window.set_focus();
        }

        if let Err(e) = handle.emit("hotkey-triggered", &event.action) {
            tracing::error!(%e, "发送快捷键事件失败");
        }
    }

    Ok(())
}
