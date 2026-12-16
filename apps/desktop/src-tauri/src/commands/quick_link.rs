use tauri::State;

use crate::state::AppState;
use omni_core::{CreateQuickLinkInput, QuickLink, UpdateQuickLinkInput};

#[tauri::command]
pub fn list_quick_links(
    state: State<'_, AppState>,
    query: Option<String>,
    group: Option<String>,
    enabled_only: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<Vec<QuickLink>, String> {
    let repositories = state.repositories()?;
    state
        .quick_link_service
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
pub fn create_quick_link(
    state: State<'_, AppState>,
    input: CreateQuickLinkInput,
) -> Result<QuickLink, String> {
    let repositories = state.repositories()?;
    state
        .quick_link_service
        .create(&repositories, input)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_quick_link(
    state: State<'_, AppState>,
    id: String,
    input: UpdateQuickLinkInput,
) -> Result<QuickLink, String> {
    let repositories = state.repositories()?;
    state
        .quick_link_service
        .update(&repositories, &id, input)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_quick_link(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let repositories = state.repositories()?;
    state
        .quick_link_service
        .delete(&repositories, &id)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn open_quick_link(
    state: State<'_, AppState>,
    id: String,
) -> Result<QuickLink, String> {
    let settings = state.load_settings().map_err(|e| e.to_string())?;
    state
        .quick_link_service
        .open(|| state.database.repositories(), &id, &settings.quick_link)
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn fetch_quick_link_icon(
    state: State<'_, AppState>,
    id: String,
) -> Result<QuickLink, String> {
    let settings = state.load_settings().map_err(|e| e.to_string())?;

    state
        .quick_link_service
        .fetch_icon(|| state.database.repositories(), &id, &settings.quick_link)
        .map_err(|e| e.to_string())
}
