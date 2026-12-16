use chrono::{DateTime, Utc};
use omni_core::{
    AppResult, AppSettings, AppShortcut, ClipboardContentType, ClipboardItem, QuickLink,
};

pub trait AppShortcutRepository {
    fn save(&self, item: &AppShortcut) -> AppResult<()>;
    fn find_by_id(&self, id: &str) -> AppResult<Option<AppShortcut>>;
    fn count_by_icon_path(&self, icon_path: &str) -> AppResult<i64>;
    fn delete_by_id(&self, id: &str) -> AppResult<()>;
    fn record_launched(&self, id: &str, launched_at: DateTime<Utc>) -> AppResult<()>;
    fn list_all(&self) -> AppResult<Vec<AppShortcut>>;
    fn list_enabled_with_hotkey(&self) -> AppResult<Vec<AppShortcut>>;
    fn search(
        &self,
        query: Option<&str>,
        group: Option<&str>,
        enabled_only: bool,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<AppShortcut>>;
}

pub trait ClipboardRepository {
    fn upsert(&self, item: &ClipboardItem) -> AppResult<()>;
    fn find_by_id(&self, id: &str) -> AppResult<Option<ClipboardItem>>;
    fn find_by_hash(&self, content_hash: &str) -> AppResult<Option<ClipboardItem>>;
    fn list_image_paths(&self) -> AppResult<Vec<String>>;
    fn list_non_favorite_image_paths(&self) -> AppResult<Vec<String>>;
    fn delete_by_id(&self, id: &str) -> AppResult<()>;
    fn set_favorite(&self, id: &str, is_favorite: bool) -> AppResult<()>;
    fn clear_all(&self) -> AppResult<()>;
    fn clear_non_favorite(&self) -> AppResult<()>;
    fn cleanup_expired_non_favorite(&self, retention_days: u32) -> AppResult<usize>;
    fn trim_non_favorite_to_max_records(&self, max_records: u32) -> AppResult<usize>;
    fn search(
        &self,
        query: Option<&str>,
        content_type: Option<ClipboardContentType>,
        favorite_only: bool,
        since: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<ClipboardItem>>;
}

pub trait QuickLinkRepository {
    fn save(&self, item: &QuickLink) -> AppResult<()>;
    fn find_by_id(&self, id: &str) -> AppResult<Option<QuickLink>>;
    fn count_by_icon_path(&self, icon_path: &str) -> AppResult<i64>;
    fn delete_by_id(&self, id: &str) -> AppResult<()>;
    fn record_opened(&self, id: &str, last_opened_at: DateTime<Utc>) -> AppResult<()>;
    fn list_all(&self) -> AppResult<Vec<QuickLink>>;
    fn search(
        &self,
        query: Option<&str>,
        group: Option<&str>,
        enabled_only: bool,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<QuickLink>>;
}

pub trait SettingsRepository {
    fn load(&self) -> AppResult<Option<AppSettings>>;
    fn save(&self, settings: &AppSettings) -> AppResult<()>;
}
