use std::sync::MutexGuard;

use rusqlite::Connection;
use tauri::State;

use crate::state::AppState;
use crate::services::SearchService;
use omni_core::{AppError, SearchQuery, SearchResult};

fn lock_connection(state: &AppState) -> Result<MutexGuard<'_, Connection>, String> {
    state
        .connection
        .lock()
        .map_err(|_| AppError::database("数据库连接状态异常").to_string())
}

#[tauri::command]
pub fn search_all(
    state: State<'_, AppState>,
    query: String,
    scope: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResult>, String> {
    let connection = lock_connection(&state)?;

    let parsed_scope = match scope.as_str() {
        "clipboard" => omni_core::SearchScope::Clipboard,
        "quick_link" | "quicklink" | "web" => omni_core::SearchScope::QuickLink,
        "app_shortcut" | "appshortcut" | "app" => omni_core::SearchScope::AppShortcut,
        _ => omni_core::SearchScope::All,
    };

    let search_query = SearchQuery {
        query,
        scope: parsed_scope,
        limit: limit.unwrap_or(20),
    };

    let settings = state
        .settings_service
        .load_or_initialize(&connection, state.platform)
        .map_err(|e| e.to_string())?;

    SearchService::search(
        &search_query,
        &state.clipboard_service,
        &state.quick_link_service,
        &state.app_shortcut_service,
        &connection,
        &settings.clipboard,
        &settings.app_shortcut,
        settings.search.empty_search_mode,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn execute_search_result(
    state: State<'_, AppState>,
    result_id: String,
    result_type: String,
    auto_paste: Option<bool>,
) -> Result<(), String> {
    let connection = lock_connection(&state)?;

    let action = match result_type.as_str() {
        "clipboard" => omni_core::SearchAction::CopyClipboard,
        "quick_link" | "quicklink" => omni_core::SearchAction::OpenUrl,
        "app_shortcut" | "appshortcut" => omni_core::SearchAction::LaunchApp,
        _ => return Err("未知搜索结果类型".to_string()),
    };

    let result = SearchResult {
        id: result_id,
        result_type: match action {
            omni_core::SearchAction::CopyClipboard => {
                omni_core::SearchResultType::Clipboard
            }
            omni_core::SearchAction::OpenUrl => {
                omni_core::SearchResultType::QuickLink
            }
            omni_core::SearchAction::LaunchApp => {
                omni_core::SearchResultType::AppShortcut
            }
        },
        title: String::new(),
        subtitle: String::new(),
        icon_path: None,
        score: 0.0,
        action,
        source_order: 0,
    };

    let settings = state
        .settings_service
        .load_or_initialize(&connection, state.platform)
        .map_err(|e| e.to_string())?;

    SearchService::execute(
        &result,
        auto_paste.unwrap_or(true), // auto_paste 默认开启
        &state.clipboard_service,
        &state.quick_link_service,
        &state.app_shortcut_service,
        connection,
        &settings.quick_link,
    )
    .map_err(|e| e.to_string())
}
