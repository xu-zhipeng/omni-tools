pub mod database;
pub mod migrations;
pub mod repositories;

pub use database::{clipboard_image_cache_dir, data_dir, database_path, icon_cache_dir, open_database, open_in_memory_database};
pub use repositories::{
    AppShortcutRepository, ClipboardRepository, QuickLinkRepository, SettingsRepository,
};

pub fn storage_ready() -> bool {
    true
}
