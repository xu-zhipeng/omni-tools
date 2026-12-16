pub mod database;
pub mod migrations;
pub mod repositories;

pub use database::Database;
pub use database::{
    clipboard_image_cache_dir, data_dir, database_path, icon_cache_dir, open_database,
    open_in_memory_database,
};
pub use repositories::Repositories;

pub fn storage_ready() -> bool {
    true
}
