use std::sync::MutexGuard;

use rusqlite::Connection;
use tauri::State;

use crate::state::AppState;
use omni_core::{AppError, ClipboardContentType, ClipboardItem};

fn lock_connection(state: &AppState) -> Result<MutexGuard<'_, Connection>, String> {
    state
        .connection
        .lock()
        .map_err(|_| AppError::database("数据库连接状态异常").to_string())
}

#[tauri::command]
pub fn list_clipboard_items(
    state: State<'_, AppState>,
    query: Option<String>,
    content_type: Option<String>,
    favorite_only: Option<bool>,
    time_range: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<ClipboardItem>, String> {
    let connection = lock_connection(&state)?;
    let ct = content_type
        .as_deref()
        .and_then(parse_content_type);

    state.clipboard_service.list_items(
        &connection,
        query.as_deref(),
        ct,
        favorite_only.unwrap_or(false),
        time_range.as_deref(),
        limit.unwrap_or(50),
        offset.unwrap_or(0),
    ).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn copy_clipboard_item(
    state: State<'_, AppState>,
    id: String,
    auto_paste: Option<bool>,
) -> Result<ClipboardItem, String> {
    let connection = lock_connection(&state)?;

    if auto_paste.unwrap_or(false) {
        state.clipboard_service.copy_and_paste(connection, &id)
    } else {
        state.clipboard_service.copy_item(&connection, &id)
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_clipboard_item(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let connection = lock_connection(&state)?;
    state.clipboard_service.delete_item(&connection, &id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_clipboard_favorite(
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let connection = lock_connection(&state)?;
    state.clipboard_service.toggle_favorite(&connection, &id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_clipboard_history(
    state: State<'_, AppState>,
    mode: Option<String>,
) -> Result<(), String> {
    let connection = lock_connection(&state)?;
    match mode.as_deref() {
        Some("all") => state.clipboard_service.clear_all(&connection),
        _ => state.clipboard_service.clear_non_favorite(&connection),
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_clipboard_paused(
    state: State<'_, AppState>,
    paused: bool,
) -> Result<bool, String> {
    state.clipboard_service.set_paused(paused);
    Ok(state.clipboard_service.is_paused())
}

fn parse_content_type(value: &str) -> Option<ClipboardContentType> {
    match value {
        "text" => Some(ClipboardContentType::Text),
        "url" => Some(ClipboardContentType::Url),
        "code" => Some(ClipboardContentType::Code),
        _ => None,
    }
}
