pub mod database;
pub mod migrations;
pub mod repositories;

pub use database::{database_path, open_database, open_in_memory_database};
pub use repositories::{
    AppShortcutRepository, ClipboardRepository, QuickLinkRepository, SettingsRepository,
};

pub fn storage_ready() -> bool {
    true
}
