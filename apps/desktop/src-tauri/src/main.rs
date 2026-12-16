#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod state;

use state::AppState;
use tauri::{Emitter, Manager, State};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use commands::{CommandError, CommandResult};
use omni_core::{AppLanguage, CloseBehavior};
use tracing::info;

fn init_logging() {
    // 开发环境默认 info，release 环境默认 error
    // 均可通过 RUST_LOG 环境变量覆盖
    let default_level = if cfg!(debug_assertions) { "info" } else { "error" };
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(default_level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .try_init();
}

#[tauri::command]
fn hello(state: State<'_, AppState>) -> String {
    format!("{} 桌面端已启动。", state.app_name)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> CommandResult<omni_core::AppSettings> {
    state.load_settings().map_err(Into::into)
}

#[tauri::command]
fn update_settings(
    tray: State<'_, TrayLabels>,
    state: State<'_, AppState>,
    settings: omni_core::AppSettings,
) -> CommandResult<omni_core::AppSettings> {
    let saved = state.save_settings(&settings)?;
    tray.update(saved.language);
    Ok(saved)
}

#[tauri::command]
fn reset_settings(
    tray: State<'_, TrayLabels>,
    state: State<'_, AppState>,
) -> CommandResult<omni_core::AppSettings> {
    let saved = state.reset_settings()?;
    tray.update(saved.language);
    Ok(saved)
}

#[tauri::command]
fn exit_app(handle: tauri::AppHandle) {
    handle.exit(0);
}

#[tauri::command]
fn hide_app(handle: tauri::AppHandle) -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    omni_platform::hide_application()?;

    // 所有平台都隐藏窗口（macOS 上 NSApp.hide 已隐藏窗口，此处冗余但无害）
    if let Some(window) = handle.get_webview_window("main") {
        window.hide().map_err(|e| CommandError::detail("error.window.hide_failed", e))?;
    }

    Ok(())
}

#[tauri::command]
fn set_hotkey_suppressed(state: State<'_, AppState>, suppressed: bool) {
    state
        .hotkey_suppressed
        .store(suppressed, std::sync::atomic::Ordering::Relaxed);
    if suppressed {
        if let Ok(mut t) = state.hotkey_suppressed_since.lock() {
            *t = Some(std::time::Instant::now());
        }
    } else if let Ok(mut t) = state.hotkey_suppressed_since.lock() {
        *t = None;
    }
}

#[tauri::command]
fn check_accessibility_permission() -> CommandResult<bool> {
    omni_platform::check_accessibility_permission().map_err(Into::into)
}

#[tauri::command]
fn open_accessibility_settings() -> CommandResult<()> {
    omni_platform::open_accessibility_settings().map_err(Into::into)
}

struct TrayLabels {
    show: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

impl TrayLabels {
    fn update(&self, language: AppLanguage) {
        let (show, quit) = tray_labels(language);
        for (item, label) in [(&self.show, show), (&self.quit, quit)] {
            if let Err(error) = item.set_text(label) {
                tracing::warn!(%error, "更新托盘菜单语言失败");
            }
        }
    }
}

fn tray_labels(language: AppLanguage) -> (&'static str, &'static str) {
    match language {
        AppLanguage::ZhCn => ("打开主窗口", "退出"),
        AppLanguage::EnUs => ("Show main window", "Quit"),
    }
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

    // 创建快捷键重载通道
    let (reload_tx, reload_rx) = std::sync::mpsc::channel();
    *app_state.hotkey_reload_tx.lock().unwrap() = Some(reload_tx);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None::<Vec<&str>>,
        ))
        .manage(app_state)
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                match state.load_settings() {
                    Ok(settings) if settings.close_behavior == CloseBehavior::Exit => {
                        api.prevent_close();
                        window.app_handle().exit(0);
                    }
                    Ok(settings) if settings.close_behavior == CloseBehavior::HideToTray => {
                        api.prevent_close();
                        // macOS: 失活应用 + 隐藏程序坞图标（与 ESC 行为一致）
                        #[cfg(target_os = "macos")]
                        {
                            let _ = omni_platform::hide_application();
                        }
                        let _ = window.hide();
                    }
                    _ => {
                        api.prevent_close();
                        let handle = window.app_handle().clone();
                        let _ = handle.emit("show-close-dialog", ());
                    }
                }
            }
        })
        .setup(|app| {
            // macOS 程序坞图标：dev 模式下无 .app bundle，需运行时注入。
            // 优先从 icons/icon.icns 加载，没有则跳过（生产打包 Tauri 会自动生成）
            #[cfg(target_os = "macos")]
            if let Ok(icon_bytes) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/icon.icns")) {
                let _ = omni_platform::set_app_icon(&icon_bytes);
            }

            let handle = app.handle().clone();

            // 启动剪切板监控线程
            std::thread::spawn(move || {
                clipboard_monitor_loop(handle);
            });

            // 启动全局快捷键监听线程（支持运行时重载）
            let handle_hotkey = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = hotkey_listener_loop(handle_hotkey, reload_rx) {
                    tracing::error!(%e, "全局快捷键监听线程启动失败");
                }
            });

            // 设置系统托盘图标
            let language = app.state::<AppState>().load_settings()?.language;
            let (show_label, quit_label) = tray_labels(language);
            let show = MenuItem::with_id(app, "show", show_label, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            app.manage(TrayLabels { show, quit });

            let icon = app.default_window_icon().cloned()
                .expect("default window icon must be set");

            TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .on_menu_event(|app, event| {
                    match event.id().as_ref() {
                        "show" => {
                            // macOS: 恢复程序坞图标并激活应用
                            #[cfg(target_os = "macos")]
                            {
                                let _ = omni_platform::activate_application();
                            }
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.unminimize();
                                let _ = window.set_focus();
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    // 左键单击显示窗口，右键留给菜单
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        // macOS: 恢复程序坞图标并激活应用
                        #[cfg(target_os = "macos")]
                        {
                            let _ = omni_platform::activate_application();
                        }
                        if let Some(window) = tray.app_handle().get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            hello,
            exit_app,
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
            commands::export_shortcuts,
            commands::preview_import,
            commands::import_shortcuts,
            commands::write_text_file,
            commands::read_text_file,
            set_hotkey_suppressed,
            check_accessibility_permission,
            open_accessibility_settings,
            hide_app,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run tauri application");
}

fn trigger_hotkey_action(handle: &tauri::AppHandle, action: &str) {
    let state = handle.state::<AppState>();
    // 快捷键录制中不触发全局快捷键；
    // 同时检测异常：如果 suppressed 被意外残留超过 30s 则自动复位。
    if state
        .hotkey_suppressed
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        let elapsed = state
            .hotkey_suppressed_since
            .lock()
            .ok()
            .and_then(|t| t.as_ref().map(|start| start.elapsed()));
        if let Some(d) = elapsed {
            if d > std::time::Duration::from_secs(30) {
                tracing::warn!("hotkey_suppressed 已残留 {}s，自动复位", d.as_secs());
                state
                    .hotkey_suppressed
                    .store(false, std::sync::atomic::Ordering::Relaxed);
            } else {
                return;
            }
        } else {
            return;
        }
    }

    // 应用启动快捷键：直接在后端启动，不走前端往返，避免 IPC 不可靠导致启动失败
    if action.starts_with("launch_app:") {
        let app_id = action.strip_prefix("launch_app:").unwrap_or("");
        match state.database.repositories() {
            Ok(repositories) => {
                if let Err(e) = state.app_shortcut_service.launch(&repositories, app_id) {
                    tracing::error!(%e, app_id, "应用快捷键启动失败");
                }
            }
            Err(_) => {
                tracing::error!("数据库锁异常，无法启动应用快捷键");
            }
        }
        return;
    }

    if let Some(window) = handle.get_webview_window("main") {
        // macOS: 已在前台时跳过窗口闪现，事件由 hotkey-triggered 直达前端
        #[cfg(target_os = "macos")]
        {
            let active = omni_platform::is_app_active();
            tracing::info!(%action, is_active = active, "trigger_hotkey_action");
            if active {
                let _ = handle.emit("hotkey-triggered", action);
                return;
            }
        }
        #[cfg(not(target_os = "macos"))]
        tracing::info!(%action, "trigger_hotkey_action");

        // macOS: 先恢复程序坞图标并激活应用，确保窗口能正常抢到前台焦点
        #[cfg(target_os = "macos")]
        {
            let _ = omni_platform::activate_application();
        }

        let _ = window.show();
        let _ = window.unminimize();
        let win = window.clone();
        // 先短暂置顶再恢复，尽量保证从其他应用切回时窗口能稳定抢到前台焦点。
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let _ = win.set_always_on_top(false);
        });
        let _ = window.set_always_on_top(true);
        let _ = window.set_focus();
    }

    if let Err(e) = handle.emit("hotkey-triggered", action) {
        tracing::error!(%e, "发送快捷键事件失败");
    }
}

fn clipboard_monitor_loop(handle: tauri::AppHandle) {
    let poll_interval = std::time::Duration::from_millis(500);
    info!("clipboard monitor started");

    let mut last_token: Option<String> = None;

    loop {
        std::thread::sleep(poll_interval);

        let state = handle.state::<AppState>();

        // 跳过内容未变化的轮询，防止 use_count 虚增
        match state.clipboard_service.current_change_token() {
            Ok(Some(ref token)) if Some(token) == last_token.as_ref() => continue,
            Ok(token) => last_token = token,
            Err(_) => continue,
        }

        let repositories = match state.database.repositories() {
            Ok(guard) => guard,
            Err(_) => {
                tracing::warn!("clipboard monitor: database lock poisoned");
                continue;
            }
        };

        let settings = match state
            .settings_service
            .load_or_initialize(&repositories, state.platform)
        {
            Ok(s) => s.clipboard,
            Err(error) => {
                tracing::warn!(%error, "clipboard monitor: failed to load settings");
                continue;
            }
        };

        if let Err(error) = state.clipboard_service.record_if_new(&repositories, &settings) {
            tracing::warn!(%error, "clipboard monitor: failed to record clipboard content");
        }
    }
}

fn hotkey_listener_loop(
    handle: tauri::AppHandle,
    reload_rx: std::sync::mpsc::Receiver<()>,
) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let mut stop_flag: Option<Arc<AtomicBool>> = None;

    loop {
        // 清空可能积压的重载信号
        while reload_rx.try_recv().is_ok() {}

        // 读取当前已注册的快捷键列表
        let registrations: Vec<(String, String)> =
            match handle.state::<AppState>().hotkey_service.lock() {
                Ok(guard) => guard.registered_hotkeys().clone().into_iter().collect(),
                Err(_) => {
                    tracing::error!("快捷键服务状态异常，5s 后重试");
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    continue;
                }
            };

        if registrations.is_empty() {
            info!("没有配置的全局快捷键，等待配置变更...");
            if reload_rx.recv().is_err() {
                return Ok(());
            }
            continue;
        }

        // 先停止旧监听器，再启动新监听器，避免新旧叠加同时触发快捷键（#1A）
        if let Some(ref stop) = stop_flag.take() {
            stop.store(true, Ordering::Relaxed);
        }
        // 等待旧监听线程完成 OS 级注销：
        //   Windows: RegisterHotKey 约 50ms 检测周期 + UnregisterHotKey
        //   macOS:   Carbon/CGEventTap 监听器约 200ms 内完成注销
        std::thread::sleep(std::time::Duration::from_millis(300));

        let new_stop = Arc::new(AtomicBool::new(false));
        let rx = match omni_platform::start_hotkey_listener(registrations.clone(), new_stop.clone())
        {
            Ok(rx) => rx,
            Err(e) => {
                tracing::error!(%e, "全局快捷键监听启动失败，5s 后重试");
                std::thread::sleep(std::time::Duration::from_secs(5));
                continue;
            }
        };
        stop_flag = Some(new_stop);

        info!("全局快捷键监听已就绪");

        // 事件循环（每隔 200ms 检查重载信号）
        loop {
            if reload_rx.try_recv().is_ok() {
                info!("快捷键配置已变更，重新注册");
                break;
            }

            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(event) => {
                    trigger_hotkey_action(&handle, &event.action);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    tracing::warn!("快捷键监听线程异常断开，重新启动");
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    break;
                }
            }
        }
    }
}
