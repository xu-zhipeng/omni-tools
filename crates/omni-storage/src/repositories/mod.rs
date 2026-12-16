mod app_shortcut_repository;
mod clipboard_repository;
mod quick_link_repository;
mod settings_repository;

use std::collections::HashSet;
use std::sync::MutexGuard;

use rusqlite::Connection;

use crate::database::map_rusqlite_error;
use omni_core::AppResult;

pub struct Repositories<'a> {
    pub(crate) connection: MutexGuard<'a, Connection>,
}

impl Repositories<'_> {
    /// 操作或校验失败时，rusqlite 会在事务离开作用域时回滚。
    pub fn transaction<T>(&self, operation: impl FnOnce() -> AppResult<T>) -> AppResult<T> {
        let transaction = self
            .connection
            .unchecked_transaction()
            .map_err(map_rusqlite_error)?;
        let result = operation()?;
        transaction.commit().map_err(map_rusqlite_error)?;
        Ok(result)
    }

    pub fn referenced_icons(&self) -> AppResult<HashSet<String>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT icon_path FROM app_shortcuts WHERE icon_path IS NOT NULL
             UNION ALL SELECT icon_path FROM quick_links WHERE icon_path IS NOT NULL",
            )
            .map_err(map_rusqlite_error)?;
        let paths = statement
            .query_map([], |row| row.get(0))
            .map_err(map_rusqlite_error)?;
        paths.collect::<Result<_, _>>().map_err(map_rusqlite_error)
    }
}
