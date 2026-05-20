use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::database::map_rusqlite_error;
use omni_core::{AppResult, ClipboardContentType, ClipboardItem};

pub struct ClipboardRepository<'a> {
    connection: &'a Connection,
}

impl<'a> ClipboardRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn upsert(&self, item: &ClipboardItem) -> AppResult<()> {
        self.connection
            .execute(
                r#"
                INSERT INTO clipboard_items (
                    id, content_type, content, content_hash, preview, image_path, source_app,
                    is_favorite, created_at, updated_at, last_used_at, use_count
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                ON CONFLICT(content_hash) DO UPDATE SET
                    content = excluded.content,
                    preview = excluded.preview,
                    image_path = excluded.image_path,
                    source_app = excluded.source_app,
                    updated_at = excluded.updated_at,
                    last_used_at = excluded.last_used_at,
                    use_count = excluded.use_count
                "#,
                params![
                    item.id,
                    clipboard_content_type_to_db(item.content_type),
                    item.content,
                    item.content_hash,
                    item.preview,
                    item.image_path,
                    item.source_app,
                    item.is_favorite,
                    item.created_at.to_rfc3339(),
                    item.updated_at.to_rfc3339(),
                    item.last_used_at.as_ref().map(DateTime::to_rfc3339),
                    item.use_count,
                ],
            )
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn find_by_hash(&self, content_hash: &str) -> AppResult<Option<ClipboardItem>> {
        self.connection
            .query_row(
                "SELECT id, content_type, content, content_hash, preview, image_path, source_app, is_favorite, created_at, updated_at, last_used_at, use_count FROM clipboard_items WHERE content_hash = ?1 LIMIT 1",
                [content_hash],
                map_clipboard_item,
            )
            .optional()
            .map_err(map_rusqlite_error)
    }

    pub fn list_recent(&self, limit: usize) -> AppResult<Vec<ClipboardItem>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, content_type, content, content_hash, preview, image_path, source_app, is_favorite, created_at, updated_at, last_used_at, use_count FROM clipboard_items ORDER BY updated_at DESC LIMIT ?1",
            )
            .map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map([limit as i64], map_clipboard_item)
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }

    pub fn list_image_paths(&self) -> AppResult<Vec<String>> {
        let mut statement = self
            .connection
            .prepare("SELECT image_path FROM clipboard_items WHERE image_path IS NOT NULL")
            .map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }

    pub fn list_non_favorite_image_paths(&self) -> AppResult<Vec<String>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT image_path FROM clipboard_items WHERE is_favorite = 0 AND image_path IS NOT NULL",
            )
            .map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }

    pub fn delete_by_id(&self, id: &str) -> AppResult<()> {
        self.connection
            .execute("DELETE FROM clipboard_items WHERE id = ?1", [id])
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn set_favorite(&self, id: &str, is_favorite: bool) -> AppResult<()> {
        self.connection
            .execute(
                "UPDATE clipboard_items SET is_favorite = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, is_favorite, Utc::now().to_rfc3339()],
            )
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn clear_all(&self) -> AppResult<()> {
        self.connection
            .execute("DELETE FROM clipboard_items", [])
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn clear_non_favorite(&self) -> AppResult<()> {
        self.connection
            .execute("DELETE FROM clipboard_items WHERE is_favorite = 0", [])
            .map_err(map_rusqlite_error)?;

        Ok(())
    }

    pub fn cleanup_expired_non_favorite(&self, retention_days: u32) -> AppResult<usize> {
        let cutoff = (Utc::now() - Duration::days(retention_days as i64)).to_rfc3339();
        self.connection
            .execute(
                "DELETE FROM clipboard_items WHERE is_favorite = 0 AND updated_at < ?1",
                [cutoff],
            )
            .map_err(map_rusqlite_error)
    }

    pub fn trim_non_favorite_to_max_records(&self, max_records: u32) -> AppResult<usize> {
        let total_count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM clipboard_items", [], |row| row.get(0))
            .map_err(map_rusqlite_error)?;

        let overflow = total_count - i64::from(max_records);
        if overflow <= 0 {
            return Ok(0);
        }

        self.connection
            .execute(
                r#"
                DELETE FROM clipboard_items
                WHERE id IN (
                    SELECT id
                    FROM clipboard_items
                    WHERE is_favorite = 0
                    ORDER BY updated_at ASC
                    LIMIT ?1
                )
                "#,
                [overflow],
            )
            .map_err(map_rusqlite_error)
    }

    pub fn search(
        &self,
        query: Option<&str>,
        content_type: Option<ClipboardContentType>,
        favorite_only: bool,
        since: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<ClipboardItem>> {
        let mut sql = String::from(
            "SELECT id, content_type, content, content_hash, preview, image_path, source_app, is_favorite, created_at, updated_at, last_used_at, use_count FROM clipboard_items WHERE 1=1",
        );
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();

        if let Some(q) = query {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                param_values.push(Box::new(format!("%{trimmed}%")));
                let idx = param_values.len();
                sql.push_str(&format!(" AND (content LIKE ?{idx} OR preview LIKE ?{idx})"));
            }
        }

        if let Some(ct) = content_type {
            param_values.push(Box::new(clipboard_content_type_to_db(ct).to_string()));
            let idx = param_values.len();
            sql.push_str(&format!(" AND content_type = ?{idx}"));
        }

        if favorite_only {
            sql.push_str(" AND is_favorite = 1");
        }

        if let Some(since_str) = since {
            param_values.push(Box::new(since_str.to_string()));
            let idx = param_values.len();
            sql.push_str(&format!(" AND updated_at >= ?{idx}"));
        }

        sql.push_str(" ORDER BY updated_at DESC");

        // Add limit/offset
        param_values.push(Box::new(limit as i64));
        let limit_idx = param_values.len();
        sql.push_str(&format!(" LIMIT ?{limit_idx}"));

        param_values.push(Box::new(offset as i64));
        let offset_idx = param_values.len();
        sql.push_str(&format!(" OFFSET ?{offset_idx}"));

        let params: Vec<&dyn rusqlite::types::ToSql> = param_values.iter().map(|p| p.as_ref()).collect();

        let mut statement = self.connection.prepare(&sql).map_err(map_rusqlite_error)?;

        let rows = statement
            .query_map(params.as_slice(), map_clipboard_item)
            .map_err(map_rusqlite_error)?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(map_rusqlite_error)
    }

    pub fn count_items(&self) -> AppResult<i64> {
        self.connection
            .query_row("SELECT COUNT(*) FROM clipboard_items", [], |row| row.get(0))
            .map_err(map_rusqlite_error)
    }
}

fn map_clipboard_item(row: &Row<'_>) -> rusqlite::Result<ClipboardItem> {
    Ok(ClipboardItem {
        id: row.get(0)?,
        content_type: clipboard_content_type_from_db(&row.get::<_, String>(1)?),
        content: row.get(2)?,
        content_hash: row.get(3)?,
        preview: row.get(4)?,
        image_path: row.get(5)?,
        source_app: row.get(6)?,
        is_favorite: row.get(7)?,
        created_at: parse_datetime(&row.get::<_, String>(8)?),
        updated_at: parse_datetime(&row.get::<_, String>(9)?),
        last_used_at: row
            .get::<_, Option<String>>(10)?
            .map(|value| parse_datetime(&value)),
        use_count: row.get(11)?,
    })
}

fn clipboard_content_type_to_db(value: ClipboardContentType) -> &'static str {
    match value {
        ClipboardContentType::Text => "text",
        ClipboardContentType::Url => "url",
        ClipboardContentType::Code => "code",
        ClipboardContentType::Image => "image",
    }
}

fn clipboard_content_type_from_db(value: &str) -> ClipboardContentType {
    match value {
        "url" => ClipboardContentType::Url,
        "code" => ClipboardContentType::Code,
        "image" => ClipboardContentType::Image,
        _ => ClipboardContentType::Text,
    }
}

fn parse_datetime(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("stored datetime should be valid rfc3339")
        .with_timezone(&Utc)
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};

    use crate::open_in_memory_database;
    use omni_core::{ClipboardContentType, ClipboardItem};

    use super::ClipboardRepository;

    fn sample_item(
        id: &str,
        hash: &str,
        is_favorite: bool,
        updated_at: chrono::DateTime<Utc>,
    ) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            content_type: ClipboardContentType::Text,
            content: format!("content-{id}"),
            content_hash: hash.to_string(),
            preview: format!("preview-{id}"),
            image_path: None,
            source_app: None,
            is_favorite,
            created_at: updated_at,
            updated_at,
            last_used_at: None,
            use_count: 1,
        }
    }

    #[test]
    fn should_find_item_by_hash() {
        let connection = open_in_memory_database().expect("database should open");
        let repository = ClipboardRepository::new(&connection);
        let item = sample_item("1", "hash-1", false, Utc::now());

        repository.upsert(&item).expect("item should save");
        let found = repository
            .find_by_hash("hash-1")
            .expect("query should succeed")
            .expect("item should exist");

        assert_eq!(found.id, "1");
    }

    #[test]
    fn should_clear_only_non_favorite_items() {
        let connection = open_in_memory_database().expect("database should open");
        let repository = ClipboardRepository::new(&connection);

        repository
            .upsert(&sample_item("1", "hash-1", false, Utc::now()))
            .expect("non-favorite should save");
        repository
            .upsert(&sample_item("2", "hash-2", true, Utc::now()))
            .expect("favorite should save");

        repository
            .clear_non_favorite()
            .expect("clear non-favorite should succeed");

        let items = repository.list_recent(10).expect("list should succeed");
        assert_eq!(items.len(), 1);
        assert!(items[0].is_favorite);
    }

    #[test]
    fn should_cleanup_expired_non_favorite_items_but_keep_favorites() {
        let connection = open_in_memory_database().expect("database should open");
        let repository = ClipboardRepository::new(&connection);
        let old_time = Utc::now() - Duration::days(40);

        repository
            .upsert(&sample_item("1", "hash-1", false, old_time))
            .expect("old item should save");
        repository
            .upsert(&sample_item("2", "hash-2", true, old_time))
            .expect("favorite item should save");

        let deleted = repository
            .cleanup_expired_non_favorite(30)
            .expect("cleanup should succeed");

        assert_eq!(deleted, 1);
        let items = repository.list_recent(10).expect("list should succeed");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "2");
    }
}
