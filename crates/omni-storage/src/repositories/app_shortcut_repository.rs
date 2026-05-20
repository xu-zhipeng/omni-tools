use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::database::map_rusqlite_error;
use omni_core::{AppResult, AppShortcut};

pub struct AppShortcutRepository<'a> {
    connection: &'a Connection,
}

impl<'a> AppShortcutRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn save(&self, item: &AppShortcut) -> AppResult<()> {
        self.connection
            .execute(
                r#"
                INSERT OR REPLACE INTO app_shortcuts (
                    id, name, app_path, app_identifier, icon_path, aliases, group_name,
                    description, enabled, hotkey, sort_weight, launch_count,
                    last_launched_at, created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                "#,
                params![
                    item.id,
                    item.name,
                    item.app_path,
                    item.app_identifier,
                    item.icon_path,
                    serde_json::to_string(&item.aliases).expect("aliases should serialize"),
                    item.group,
                    item.description,
                    item.enabled,
                    item.hotkey,
                    item.sort_weight,
                    item.launch_count,
                    item.last_launched_at.as_ref().map(DateTime::to_rfc3339),
                    item.created_at.to_rfc3339(),
                    item.updated_at.to_rfc3339(),
                ],
            )
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn find_by_id(&self, id: &str) -> AppResult<Option<AppShortcut>> {
        self.connection
            .query_row(
                "SELECT id, name, app_path, app_identifier, icon_path, aliases, group_name, description, enabled, hotkey, sort_weight, launch_count, last_launched_at, created_at, updated_at FROM app_shortcuts WHERE id = ?1 LIMIT 1",
                [id],
                map_app_shortcut,
            )
            .optional()
            .map_err(map_rusqlite_error)
    }

    pub fn find_by_hotkey(&self, hotkey: &str) -> AppResult<Option<AppShortcut>> {
        self.connection
            .query_row(
                "SELECT id, name, app_path, app_identifier, icon_path, aliases, group_name, description, enabled, hotkey, sort_weight, launch_count, last_launched_at, created_at, updated_at FROM app_shortcuts WHERE hotkey = ?1 AND enabled = 1 LIMIT 1",
                [hotkey],
                map_app_shortcut,
            )
            .optional()
            .map_err(map_rusqlite_error)
    }

    pub fn count_by_icon_path(&self, icon_path: &str) -> AppResult<i64> {
        self.connection
            .query_row(
                "SELECT COUNT(*) FROM app_shortcuts WHERE icon_path = ?1",
                [icon_path],
                |row| row.get(0),
            )
            .map_err(map_rusqlite_error)
    }

    pub fn list_enabled(&self) -> AppResult<Vec<AppShortcut>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, name, app_path, app_identifier, icon_path, aliases, group_name, description, enabled, hotkey, sort_weight, launch_count, last_launched_at, created_at, updated_at FROM app_shortcuts WHERE enabled = 1 ORDER BY sort_weight DESC, updated_at DESC",
            )
            .map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map([], map_app_shortcut)
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }

    pub fn delete_by_id(&self, id: &str) -> AppResult<()> {
        self.connection
            .execute("DELETE FROM app_shortcuts WHERE id = ?1", [id])
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn record_launched(&self, id: &str, launched_at: DateTime<Utc>) -> AppResult<()> {
        self.connection
            .execute(
                r#"
                UPDATE app_shortcuts
                SET launch_count = launch_count + 1,
                    last_launched_at = ?2,
                    updated_at = ?2
                WHERE id = ?1
                "#,
                params![id, launched_at.to_rfc3339()],
            )
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn list_all(&self) -> AppResult<Vec<AppShortcut>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, name, app_path, app_identifier, icon_path, aliases, group_name, description, enabled, hotkey, sort_weight, launch_count, last_launched_at, created_at, updated_at FROM app_shortcuts ORDER BY sort_weight DESC, updated_at DESC",
            )
            .map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map([], map_app_shortcut)
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }

    pub fn list_enabled_with_hotkey(&self) -> AppResult<Vec<AppShortcut>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, name, app_path, app_identifier, icon_path, aliases, group_name, description, enabled, hotkey, sort_weight, launch_count, last_launched_at, created_at, updated_at FROM app_shortcuts WHERE enabled = 1 AND hotkey IS NOT NULL AND hotkey != '' ORDER BY sort_weight DESC, updated_at DESC",
            )
            .map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map([], map_app_shortcut)
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }

    pub fn search(
        &self,
        query: Option<&str>,
        group: Option<&str>,
        enabled_only: bool,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<AppShortcut>> {
        let mut sql = String::from(
            "SELECT id, name, app_path, app_identifier, icon_path, aliases, group_name, description, enabled, hotkey, sort_weight, launch_count, last_launched_at, created_at, updated_at FROM app_shortcuts WHERE 1=1",
        );
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

        if enabled_only {
            sql.push_str(" AND enabled = 1");
        }

        if let Some(g) = group {
            let trimmed = g.trim();
            if !trimmed.is_empty() {
                param_values.push(Box::new(trimmed.to_string()));
                let idx = param_values.len();
                sql.push_str(&format!(" AND group_name = ?{idx}"));
            }
        }

        if let Some(q) = query {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                let pattern = format!("%{trimmed}%");
                param_values.push(Box::new(pattern.clone()));
                let idx1 = param_values.len();
                param_values.push(Box::new(pattern.clone()));
                let idx2 = param_values.len();
                param_values.push(Box::new(pattern));
                let idx3 = param_values.len();
                sql.push_str(&format!(
                    " AND (name LIKE ?{idx1} OR aliases LIKE ?{idx2} OR group_name LIKE ?{idx3} OR description LIKE ?{idx2} OR app_path LIKE ?{idx2})"
                ));
            }
        }

        sql.push_str(" ORDER BY sort_weight DESC, updated_at DESC");

        param_values.push(Box::new(limit as i64));
        let limit_idx = param_values.len();
        sql.push_str(&format!(" LIMIT ?{limit_idx}"));

        param_values.push(Box::new(offset as i64));
        let offset_idx = param_values.len();
        sql.push_str(&format!(" OFFSET ?{offset_idx}"));

        let params: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|p| p.as_ref()).collect();

        let mut statement = self.connection.prepare(&sql).map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map(params.as_slice(), map_app_shortcut)
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }
}

fn map_app_shortcut(row: &Row<'_>) -> rusqlite::Result<AppShortcut> {
    let aliases_json: String = row.get(5)?;

    Ok(AppShortcut {
        id: row.get(0)?,
        name: row.get(1)?,
        app_path: row.get(2)?,
        app_identifier: row.get(3)?,
        icon_path: row.get(4)?,
        aliases: serde_json::from_str(&aliases_json).unwrap_or_default(),
        group: row.get(6)?,
        description: row.get(7)?,
        enabled: row.get(8)?,
        hotkey: row.get(9)?,
        sort_weight: row.get(10)?,
        launch_count: row.get(11)?,
        last_launched_at: row
            .get::<_, Option<String>>(12)?
            .map(|value| parse_datetime(&value)),
        created_at: parse_datetime(&row.get::<_, String>(13)?),
        updated_at: parse_datetime(&row.get::<_, String>(14)?),
    })
}

fn parse_datetime(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("stored datetime should be valid rfc3339")
        .with_timezone(&Utc)
}
