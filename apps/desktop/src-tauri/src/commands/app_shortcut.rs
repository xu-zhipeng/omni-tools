use tauri::State;

use crate::state::AppState;
use omni_core::{AppShortcut, CreateAppShortcutInput, UpdateAppShortcutInput};
use omni_application::platform::AppMetadata;

#[tauri::command]
pub fn list_app_shortcuts(
    state: State<'_, AppState>,
    query: Option<String>,
    group: Option<String>,
    enabled_only: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<AppShortcut>, String> {
    let repositories = state.repositories()?;
    state
        .app_shortcut_service
        .list(
            &repositories,
            query.as_deref(),
            group.as_deref(),
            enabled_only.unwrap_or(true),
            limit.unwrap_or(50),
            offset.unwrap_or(0),
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_app_shortcut(
    state: State<'_, AppState>,
    input: CreateAppShortcutInput,
) -> Result<AppShortcut, String> {
    let item = {
        let repositories = state.repositories()?;
        state
            .app_shortcut_service
            .create(&repositories, input)
            .map_err(|e| e.to_string())?
    };

    // 写入结束后再重新读取快捷键，避免重复获取同一连接。
    state.refresh_app_hotkeys().map_err(|e| e.to_string())?;

    Ok(item)
}

#[tauri::command]
pub fn update_app_shortcut(
    state: State<'_, AppState>,
    id: String,
    input: UpdateAppShortcutInput,
) -> Result<AppShortcut, String> {
    let item = {
        let repositories = state.repositories()?;
        state
            .app_shortcut_service
            .update(&repositories, &id, input)
            .map_err(|e| e.to_string())?
    };

    // 写入结束后再重新读取快捷键，避免重复获取同一连接。
    state.refresh_app_hotkeys().map_err(|e| e.to_string())?;

    Ok(item)
}

#[tauri::command]
pub fn delete_app_shortcut(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    {
        let repositories = state.repositories()?;
        state
            .app_shortcut_service
            .delete(&repositories, &id)
            .map_err(|e| e.to_string())?;
    }

    // 写入结束后再重新读取快捷键，避免重复获取同一连接。
    state.refresh_app_hotkeys().map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn launch_app_shortcut(
    state: State<'_, AppState>,
    id: String,
) -> Result<AppShortcut, String> {
    let repositories = state.repositories()?;
    state
        .app_shortcut_service
        .launch(&repositories, &id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn validate_app_shortcut_path(
    app_path: Option<String>,
    app_identifier: Option<String>,
) -> Result<(), String> {
    omni_core::validation::validate_app_target(
        app_path.as_deref(),
        app_identifier.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn read_app_metadata(
    state: State<'_, AppState>,
    app_path: Option<String>,
    app_identifier: Option<String>,
) -> Result<AppMetadata, String> {
    state
        .app_shortcut_service
        .read_metadata(app_path.as_deref(), app_identifier.as_deref())
        .map_err(|e| e.to_string())
}
