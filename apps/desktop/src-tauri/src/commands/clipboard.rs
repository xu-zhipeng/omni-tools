use super::CommandResult;
use tauri::State;

use crate::state::AppState;
use omni_application::ClipboardFilter;
use omni_core::{ClipboardContentType, ClipboardItem};

#[tauri::command]
pub fn list_clipboard_items(
    state: State<'_, AppState>,
    query: Option<String>,
    content_type: Option<String>,
    favorite_only: Option<bool>,
    time_range: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> CommandResult<Vec<ClipboardItem>> {
    let repositories = state.repositories()?;
    let filter = ClipboardFilter {
        query: query.as_deref(),
        content_type: content_type.as_deref().and_then(parse_content_type),
        favorite_only: favorite_only.unwrap_or(false),
        time_range: time_range.as_deref(),
    };

    state
        .clipboard_service
        .list_items(
            &repositories,
            filter,
            limit.unwrap_or(50),
            offset.unwrap_or(0),
        )
        .map_err(Into::into)
}

#[tauri::command(async)]
pub fn copy_clipboard_item(
    state: State<'_, AppState>,
    id: String,
    auto_paste: Option<bool>,
) -> CommandResult<ClipboardItem> {
    let repositories = state.repositories()?;

    if auto_paste.unwrap_or(false) {
        state.clipboard_service.copy_and_paste(repositories, &id)
    } else {
        state.clipboard_service.copy_item(&repositories, &id)
    }
    .map_err(Into::into)
}

#[tauri::command]
pub fn delete_clipboard_item(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    let repositories = state.repositories()?;
    state
        .clipboard_service
        .delete_item(&repositories, &id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn toggle_clipboard_favorite(state: State<'_, AppState>, id: String) -> CommandResult<bool> {
    let repositories = state.repositories()?;
    state
        .clipboard_service
        .toggle_favorite(&repositories, &id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn clear_clipboard_history(
    state: State<'_, AppState>,
    mode: Option<String>,
) -> CommandResult<()> {
    let repositories = state.repositories()?;
    match mode.as_deref() {
        Some("all") => state.clipboard_service.clear_all(&repositories),
        _ => state.clipboard_service.clear_non_favorite(&repositories),
    }
    .map_err(Into::into)
}

#[tauri::command]
pub fn set_clipboard_paused(state: State<'_, AppState>, paused: bool) -> CommandResult<bool> {
    state.clipboard_service.set_paused(paused);
    Ok(state.clipboard_service.is_paused())
}

fn parse_content_type(value: &str) -> Option<ClipboardContentType> {
    match value {
        "text" => Some(ClipboardContentType::Text),
        "url" => Some(ClipboardContentType::Url),
        "code" => Some(ClipboardContentType::Code),
        "image" => Some(ClipboardContentType::Image),
        _ => None,
    }
}
