use chrono::Utc;
use tracing::debug;

use super::{AppShortcutService, ClipboardFilter, ClipboardService, QuickLinkService};
use crate::repositories::{AppShortcutRepository, ClipboardRepository, QuickLinkRepository};
use omni_core::{
    ranking::{compute_score, score_match, sort_results},
    AppResult, AppSettings, QuickLinkSettings, SearchAction, SearchQuery, SearchResult,
    SearchResultType, SearchScope,
};

pub struct SearchService<'a> {
    pub clipboard: &'a ClipboardService,
    pub quick_link: &'a QuickLinkService,
    pub app_shortcut: &'a AppShortcutService,
}

impl SearchService<'_> {
    /// 按启用状态和范围收集候选项，再统一评分。
    pub fn search(
        &self,
        query: &SearchQuery,
        repositories: &(impl ClipboardRepository + QuickLinkRepository + AppShortcutRepository),
        settings: &AppSettings,
    ) -> AppResult<Vec<SearchResult>> {
        let empty_search_mode = settings.search.empty_search_mode;
        let SearchQuery {
            query,
            scope,
            limit,
        } = query;
        let query = query.trim();
        let limit = (*limit).min(50);
        let filter = (!query.is_empty()).then_some(query);

        let now = Utc::now();
        let mut results: Vec<SearchResult> = Vec::new();

        let all = *scope == SearchScope::All;

        // --- Clipboard ---
        if settings.clipboard.enabled && (all || scope == &SearchScope::Clipboard) {
            let items = self.clipboard.list_items(
                repositories,
                ClipboardFilter {
                    query: filter,
                    ..Default::default()
                },
                limit * 2, // Fetch extra for ranking
                0,
            )?;

            for item in items {
                let match_score = score_match(query, &item.preview, &[], None, None);

                let score = compute_score(
                    match_score,
                    item.use_count,
                    item.last_used_at,
                    0,
                    now,
                    empty_search_mode,
                );

                let is_image = item.content_type == omni_core::ClipboardContentType::Image;
                results.push(SearchResult {
                    id: item.id,
                    result_type: SearchResultType::Clipboard,
                    title: item.preview,
                    subtitle: format!(
                        "剪切板 · {}",
                        match item.content_type {
                            omni_core::ClipboardContentType::Url => "URL",
                            omni_core::ClipboardContentType::Code => "代码",
                            omni_core::ClipboardContentType::Image => "图片",
                            omni_core::ClipboardContentType::Text => "文本",
                        }
                    ),
                    clipboard_type: Some(item.content_type),
                    clipboard_updated_at: Some(item.updated_at),
                    icon_path: if is_image { item.image_path } else { None },
                    score,
                    action: SearchAction::CopyClipboard,
                    source_order: 0,
                });
            }
        }

        // --- Quick Links ---
        if all || scope == &SearchScope::QuickLink {
            let items = self
                .quick_link
                .list(repositories, filter, None, true, limit * 2, 0)?;

            for item in items {
                let match_score = score_match(
                    query,
                    &item.name,
                    &item.aliases,
                    item.group.as_deref(),
                    item.description.as_deref(),
                );

                let score = compute_score(
                    match_score,
                    item.open_count,
                    item.last_opened_at,
                    item.sort_weight,
                    now,
                    empty_search_mode,
                );

                results.push(SearchResult {
                    id: item.id,
                    result_type: SearchResultType::QuickLink,
                    title: item.name,
                    clipboard_type: None,
                    clipboard_updated_at: None,
                    subtitle: item.url,
                    icon_path: item.icon_path,
                    score,
                    action: SearchAction::OpenUrl,
                    source_order: 1,
                });
            }
        }

        // --- App Shortcuts ---
        if settings.app_shortcut.enabled && (all || scope == &SearchScope::AppShortcut) {
            let items = self
                .app_shortcut
                .list(repositories, filter, None, true, limit * 2, 0)?;

            for item in items {
                let match_score = score_match(
                    query,
                    &item.name,
                    &item.aliases,
                    item.group.as_deref(),
                    item.description.as_deref(),
                );

                let score = compute_score(
                    match_score,
                    item.launch_count,
                    item.last_launched_at,
                    item.sort_weight,
                    now,
                    empty_search_mode,
                );

                results.push(SearchResult {
                    id: item.id,
                    result_type: SearchResultType::AppShortcut,
                    title: item.name,
                    clipboard_type: None,
                    clipboard_updated_at: None,
                    subtitle: item.app_path.or(item.app_identifier).unwrap_or_default(),
                    icon_path: item.icon_path,
                    score,
                    action: SearchAction::LaunchApp,
                    source_order: 2,
                });
            }
        }

        sort_results(&mut results);
        results.truncate(limit);
        debug!(count = results.len(), scope = ?scope, "search completed");
        Ok(results)
    }

    pub fn execute<R: ClipboardRepository + QuickLinkRepository + AppShortcutRepository>(
        &self,
        action: SearchAction,
        id: &str,
        auto_paste: bool,
        repositories: impl Fn() -> AppResult<R>,
        quick_link_settings: &QuickLinkSettings,
    ) -> AppResult<()> {
        match action {
            SearchAction::CopyClipboard if auto_paste => {
                self.clipboard.copy_and_paste(repositories()?, id)?;
            }
            SearchAction::CopyClipboard => {
                self.clipboard.copy_item(&repositories()?, id)?;
            }
            SearchAction::OpenUrl => {
                self.quick_link
                    .open(repositories, id, quick_link_settings)?;
            }
            SearchAction::LaunchApp => {
                self.app_shortcut.launch(&repositories()?, id)?;
            }
        }
        debug!(%id, ?action, "executed search result");
        Ok(())
    }
}
