use super::{CommandError, CommandResult};
use tauri::State;

use crate::state::AppState;
use omni_core::{SearchQuery, SearchResult};

#[tauri::command]
pub fn search_all(
    state: State<'_, AppState>,
    query: String,
    scope: String,
    limit: Option<usize>,
) -> CommandResult<Vec<SearchResult>> {
    let repositories = state.repositories()?;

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
        .load_or_initialize(&repositories, state.platform)?;

    state
        .search_service()
        .search(&search_query, &repositories, &settings)
        .map_err(Into::into)
}

#[tauri::command(async)]
pub fn execute_search_result(
    state: State<'_, AppState>,
    result_id: String,
    result_type: String,
    auto_paste: Option<bool>,
) -> CommandResult<()> {
    let action = match result_type.as_str() {
        "clipboard" => omni_core::SearchAction::CopyClipboard,
        "quick_link" | "quicklink" => omni_core::SearchAction::OpenUrl,
        "app_shortcut" | "appshortcut" => omni_core::SearchAction::LaunchApp,
        _ => return Err(CommandError::new("error.search.unknown_result_type", serde_json::Value::Null)),
    };

    let settings = state.load_settings()?;

    state
        .search_service()
        .execute(
            action,
            &result_id,
            auto_paste.unwrap_or(true),
            || state.database.repositories(),
            &settings.quick_link,
        )
        .map_err(Into::into)
}
