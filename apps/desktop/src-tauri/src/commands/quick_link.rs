use std::sync::MutexGuard;

use rusqlite::Connection;
use tauri::State;

use crate::state::AppState;
use omni_core::{AppError, CreateQuickLinkInput, QuickLink, UpdateQuickLinkInput};

fn lock_connection(state: &AppState) -> Result<MutexGuard<'_, Connection>, String> {
    state
        .connection
        .lock()
        .map_err(|_| AppError::database("数据库连接状态异常").to_string())
}

#[tauri::command]
pub fn list_quick_links(
    state: State<'_, AppState>,
    query: Option<String>,
    group: Option<String>,
    enabled_only: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<QuickLink>, String> {
    let connection = lock_connection(&state)?;
    state
        .quick_link_service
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
pub fn create_quick_link(
    state: State<'_, AppState>,
    input: CreateQuickLinkInput,
) -> Result<QuickLink, String> {
    let connection = lock_connection(&state)?;
    state
        .quick_link_service
        .create(&connection, input)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_quick_link(
    state: State<'_, AppState>,
    id: String,
    input: UpdateQuickLinkInput,
) -> Result<QuickLink, String> {
    let connection = lock_connection(&state)?;
    state
        .quick_link_service
        .update(&connection, &id, input)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_quick_link(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let connection = lock_connection(&state)?;
    state
        .quick_link_service
        .delete(&connection, &id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_quick_link(
    state: State<'_, AppState>,
    id: String,
) -> Result<QuickLink, String> {
    let connection = lock_connection(&state)?;
    let settings = state
        .settings_service
        .load_or_initialize(&connection, state.platform)
        .map_err(|e| e.to_string())?;
    state
        .quick_link_service
        .open(&connection, &id, &settings.quick_link)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn fetch_quick_link_icon(
    state: State<'_, AppState>,
    id: String,
) -> Result<QuickLink, String> {
    let connection = lock_connection(&state)?;
    let settings = state
        .settings_service
        .load_or_initialize(&connection, state.platform)
        .map_err(|e| e.to_string())?;

    state
        .quick_link_service
        .fetch_icon(&connection, &id, &settings.quick_link)
        .map_err(|e| e.to_string())
}
