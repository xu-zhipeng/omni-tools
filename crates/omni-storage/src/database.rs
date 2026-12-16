use std::path::PathBuf;
use std::sync::Mutex;

use crate::repositories::Repositories;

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

pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    /// 一次用例共享同一连接，释放仓储后即可由其他线程使用。
    pub fn repositories(&self) -> AppResult<Repositories<'_>> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| AppError::database("数据库连接状态异常"))?;
        Ok(Repositories { connection })
    }
}

pub fn open_database() -> AppResult<Database> {
    let path = database_path()?;
    let connection = Connection::open(path).map_err(map_rusqlite_error)?;
    configure_connection(&connection)?;
    run_migrations(&connection)?;
    Ok(Database {
        connection: Mutex::new(connection),
    })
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

pub fn open_in_memory_database() -> AppResult<Database> {
    let connection = Connection::open_in_memory().map_err(map_rusqlite_error)?;
    configure_connection(&connection)?;
    run_migrations(&connection)?;
    Ok(Database {
        connection: Mutex::new(connection),
    })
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
    use omni_application::{
        platform::{ClipboardAdapter, PasteAdapter},
        repositories::ClipboardRepository,
        ClipboardService,
    };
    use omni_core::{AppError, AppResult, ClipboardSettings};
    use std::path::PathBuf;

    use super::open_in_memory_database;

    #[test]
    fn should_open_in_memory_database_and_run_migrations() {
        let database = open_in_memory_database().expect("in-memory database should open");
        let count: i64 = database
            .connection
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .expect("table query should succeed");

        assert_eq!(count, 1);
    }

    #[test]
    fn paste_denied_keeps_copy_and_reports_error() {
        struct TextClipboard;

        impl ClipboardAdapter for TextClipboard {
            fn read_text(&self) -> AppResult<Option<String>> {
                Ok(Some("sample".into()))
            }

            fn write_text(&self, text: &str) -> AppResult<()> {
                assert_eq!(text, "sample");
                Ok(())
            }

            fn current_change_token(&self) -> AppResult<Option<String>> {
                Ok(None)
            }
        }

        struct DeniedPaste(std::sync::Arc<super::Database>);

        impl PasteAdapter for DeniedPaste {
            fn paste(&self) -> AppResult<()> {
                assert!(
                    self.0.connection.try_lock().is_ok(),
                    "粘贴时不应占用数据库锁"
                );
                Err(AppError::permission_denied("缺少辅助功能权限"))
            }
        }

        let database = std::sync::Arc::new(open_in_memory_database().unwrap());
        let service = ClipboardService::new(
            Box::new(TextClipboard),
            Box::new(DeniedPaste(database.clone())),
            PathBuf::new(),
        );
        let repositories = database.repositories().unwrap();
        let item = service
            .record_if_new(&repositories, &ClipboardSettings::default())
            .unwrap()
            .unwrap();

        assert!(matches!(
            service.copy_and_paste(repositories, &item.id),
            Err(AppError::PermissionDenied { .. })
        ));
        let repositories = database.repositories().unwrap();
        let stored = repositories.find_by_id(&item.id).unwrap().unwrap();
        assert_eq!(stored.use_count, item.use_count + 1);
        assert!(service.copy_item(&repositories, &item.id).is_ok());
    }
}
