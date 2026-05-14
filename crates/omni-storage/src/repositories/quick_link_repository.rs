use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::database::map_rusqlite_error;
use omni_core::{AppResult, QuickLink};

pub struct QuickLinkRepository<'a> {
    connection: &'a Connection,
}

impl<'a> QuickLinkRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn save(&self, item: &QuickLink) -> AppResult<()> {
        self.connection
            .execute(
                r#"
                INSERT OR REPLACE INTO quick_links (
                    id, name, url, icon_path, aliases, group_name, description,
                    enabled, sort_weight, open_count, last_opened_at, created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                "#,
                params![
                    item.id,
                    item.name,
                    item.url,
                    item.icon_path,
                    serde_json::to_string(&item.aliases).expect("aliases should serialize"),
                    item.group,
                    item.description,
                    item.enabled,
                    item.sort_weight,
                    item.open_count,
                    item.last_opened_at.as_ref().map(DateTime::to_rfc3339),
                    item.created_at.to_rfc3339(),
                    item.updated_at.to_rfc3339(),
                ],
            )
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn find_by_id(&self, id: &str) -> AppResult<Option<QuickLink>> {
        self.connection
            .query_row(
                "SELECT id, name, url, icon_path, aliases, group_name, description, enabled, sort_weight, open_count, last_opened_at, created_at, updated_at FROM quick_links WHERE id = ?1 LIMIT 1",
                [id],
                map_quick_link,
            )
            .optional()
            .map_err(map_rusqlite_error)
    }

    pub fn list_enabled(&self) -> AppResult<Vec<QuickLink>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, name, url, icon_path, aliases, group_name, description, enabled, sort_weight, open_count, last_opened_at, created_at, updated_at FROM quick_links WHERE enabled = 1 ORDER BY sort_weight DESC, updated_at DESC",
            )
            .map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map([], map_quick_link)
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(map_rusqlite_error)
    }

    pub fn delete_by_id(&self, id: &str) -> AppResult<()> {
        self.connection
            .execute("DELETE FROM quick_links WHERE id = ?1", [id])
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn record_opened(&self, id: &str, last_opened_at: DateTime<Utc>) -> AppResult<()> {
        self.connection
            .execute(
                r#"
                UPDATE quick_links
                SET open_count = open_count + 1,
                    last_opened_at = ?2,
                    updated_at = ?2
                WHERE id = ?1
                "#,
                params![id, last_opened_at.to_rfc3339()],
            )
            .map_err(map_rusqlite_error)?;

        Ok(())
    }
}

fn map_quick_link(row: &Row<'_>) -> rusqlite::Result<QuickLink> {
    let aliases_json: String = row.get(4)?;

    Ok(QuickLink {
        id: row.get(0)?,
        name: row.get(1)?,
        url: row.get(2)?,
        icon_path: row.get(3)?,
        aliases: serde_json::from_str(&aliases_json).unwrap_or_default(),
        group: row.get(5)?,
        description: row.get(6)?,
        enabled: row.get(7)?,
        sort_weight: row.get(8)?,
        open_count: row.get(9)?,
        last_opened_at: row.get::<_, Option<String>>(10)?.map(|value| parse_datetime(&value)),
        created_at: parse_datetime(&row.get::<_, String>(11)?),
        updated_at: parse_datetime(&row.get::<_, String>(12)?),
    })
}

fn parse_datetime(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("stored datetime should be valid rfc3339")
        .with_timezone(&Utc)
}
