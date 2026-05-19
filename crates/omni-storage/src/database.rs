use std::path::PathBuf;

use directories::ProjectDirs;
use rusqlite::Connection;

use crate::migrations::run_migrations;
use omni_core::{AppError, AppResult};

pub fn database_path() -> AppResult<PathBuf> {
    let project_dirs = ProjectDirs::from("com", "omni", "Omni Tools")
        .ok_or_else(|| AppError::platform("无法解析应用数据目录"))?;

    let data_dir = project_dirs.data_local_dir();
    std::fs::create_dir_all(data_dir)
        .map_err(|error| AppError::platform(format!("创建数据目录失败：{error}")))?;

    Ok(data_dir.join("omni-tools.db"))
}

pub fn open_database() -> AppResult<Connection> {
    let path = database_path()?;
    let connection = Connection::open(path).map_err(map_rusqlite_error)?;
    configure_connection(&connection)?;
    run_migrations(&connection)?;
    Ok(connection)
}

pub fn data_dir() -> AppResult<PathBuf> {
    let project_dirs = ProjectDirs::from("com", "omni", "Omni Tools")
        .ok_or_else(|| AppError::platform("无法解析应用数据目录"))?;
    let dir = project_dirs.data_local_dir().to_path_buf();
    std::fs::create_dir_all(&dir)
        .map_err(|error| AppError::platform(format!("创建数据目录失败：{error}")))?;
    Ok(dir)
}

pub fn icon_cache_dir() -> AppResult<PathBuf> {
    let dir = data_dir()?.join("icons");
    std::fs::create_dir_all(&dir)
        .map_err(|error| AppError::platform(format!("创建图标缓存目录失败：{error}")))?;
    Ok(dir)
}

pub fn clipboard_image_cache_dir() -> AppResult<PathBuf> {
    let dir = data_dir()?.join("clipboard_images");
    std::fs::create_dir_all(&dir)
        .map_err(|error| AppError::platform(format!("创建剪切板图片缓存目录失败：{error}")))?;
    Ok(dir)
}

pub fn open_in_memory_database() -> AppResult<Connection> {
    let connection = Connection::open_in_memory().map_err(map_rusqlite_error)?;
    configure_connection(&connection)?;
    run_migrations(&connection)?;
    Ok(connection)
}

fn configure_connection(connection: &Connection) -> AppResult<()> {
    connection
        .execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
        .map_err(map_rusqlite_error)?;

    Ok(())
}

pub(crate) fn map_rusqlite_error(error: rusqlite::Error) -> AppError {
    AppError::database(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::open_in_memory_database;

    #[test]
    fn should_open_in_memory_database_and_run_migrations() {
        let connection = open_in_memory_database().expect("in-memory database should open");
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .expect("table query should succeed");

        assert_eq!(count, 1);
    }
}
