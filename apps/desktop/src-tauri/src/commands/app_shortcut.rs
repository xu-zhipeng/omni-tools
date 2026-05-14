use std::sync::MutexGuard;

use rusqlite::Connection;
use tauri::State;

use crate::state::AppState;
use omni_core::{AppError, AppShortcut, CreateAppShortcutInput, UpdateAppShortcutInput};
use omni_platform::AppMetadata;

fn lock_connection(state: &AppState) -> Result<MutexGuard<'_, Connection>, String> {
    state
        .connection
        .lock()
        .map_err(|_| AppError::database("数据库连接状态异常").to_string())
}

#[tauri::command]
pub fn list_app_shortcuts(
    state: State<'_, AppState>,
    query: Option<String>,
    group: Option<String>,
    enabled_only: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<AppShortcut>, String> {
    let connection = lock_connection(&state)?;
    state
        .app_shortcut_service
        .list(
            &connection,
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
        let connection = lock_connection(&state)?;
        state
            .app_shortcut_service
            .create(&connection, input)
            .map_err(|e| e.to_string())?
    };

    // connection dropped above; now safe to re-lock for hotkey refresh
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
        let connection = lock_connection(&state)?;
        state
            .app_shortcut_service
            .update(&connection, &id, input)
            .map_err(|e| e.to_string())?
    };

    // connection dropped above; now safe to re-lock for hotkey refresh
    state.refresh_app_hotkeys().map_err(|e| e.to_string())?;

    Ok(item)
}

#[tauri::command]
pub fn delete_app_shortcut(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    {
        let connection = lock_connection(&state)?;
        state
            .app_shortcut_service
            .delete(&connection, &id)
            .map_err(|e| e.to_string())?;
    }

    // connection dropped above; now safe to re-lock for hotkey refresh
    state.refresh_app_hotkeys().map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn launch_app_shortcut(
    state: State<'_, AppState>,
    id: String,
) -> Result<AppShortcut, String> {
    let connection = lock_connection(&state)?;
    state
        .app_shortcut_service
        .launch(&connection, &id)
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
