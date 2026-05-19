use rusqlite::Connection;

use crate::database::map_rusqlite_error;
use omni_core::AppResult;

const MIGRATIONS: &[(&str, &str)] = &[(
    "0001_init",
    r#"
        CREATE TABLE IF NOT EXISTS schema_migrations (
          version TEXT PRIMARY KEY,
          applied_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS clipboard_items (
          id TEXT PRIMARY KEY,
          content_type TEXT NOT NULL,
          content TEXT NOT NULL,
          content_hash TEXT NOT NULL UNIQUE,
          preview TEXT NOT NULL,
          source_app TEXT,
          is_favorite INTEGER NOT NULL DEFAULT 0,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          last_used_at TEXT,
          use_count INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_clipboard_items_updated_at ON clipboard_items(updated_at DESC);
        CREATE INDEX IF NOT EXISTS idx_clipboard_items_favorite ON clipboard_items(is_favorite);

        CREATE TABLE IF NOT EXISTS quick_links (
          id TEXT PRIMARY KEY,
          name TEXT NOT NULL,
          url TEXT NOT NULL,
          icon_path TEXT,
          aliases TEXT NOT NULL DEFAULT '[]',
          group_name TEXT,
          description TEXT,
          enabled INTEGER NOT NULL DEFAULT 1,
          sort_weight INTEGER NOT NULL DEFAULT 0,
          open_count INTEGER NOT NULL DEFAULT 0,
          last_opened_at TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_quick_links_enabled ON quick_links(enabled);
        CREATE INDEX IF NOT EXISTS idx_quick_links_group ON quick_links(group_name);

        CREATE TABLE IF NOT EXISTS app_shortcuts (
          id TEXT PRIMARY KEY,
          name TEXT NOT NULL,
          app_path TEXT,
          app_identifier TEXT,
          icon_path TEXT,
          aliases TEXT NOT NULL DEFAULT '[]',
          group_name TEXT,
          description TEXT,
          enabled INTEGER NOT NULL DEFAULT 1,
          hotkey TEXT,
          sort_weight INTEGER NOT NULL DEFAULT 0,
          launch_count INTEGER NOT NULL DEFAULT 0,
          last_launched_at TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_app_shortcuts_enabled ON app_shortcuts(enabled);
        CREATE INDEX IF NOT EXISTS idx_app_shortcuts_group ON app_shortcuts(group_name);
        CREATE INDEX IF NOT EXISTS idx_app_shortcuts_hotkey ON app_shortcuts(hotkey);

        CREATE TABLE IF NOT EXISTS app_settings (
          key TEXT PRIMARY KEY,
          value TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );
        "#,
),
    (
        "0002_add_image_path",
        r#"
        ALTER TABLE clipboard_items ADD COLUMN image_path TEXT;
        "#,
    ),
];
pub fn run_migrations(connection: &Connection) -> AppResult<()> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (version TEXT PRIMARY KEY, applied_at TEXT NOT NULL);",
        )
        .map_err(map_rusqlite_error)?;

    for (version, sql) in MIGRATIONS {
        let exists: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM schema_migrations WHERE version = ?1",
                [version],
                |row| row.get(0),
            )
            .map_err(map_rusqlite_error)?;

        if exists > 0 {
            continue;
        }

        connection.execute_batch(sql).map_err(map_rusqlite_error)?;
        connection
            .execute(
                "INSERT INTO schema_migrations(version, applied_at) VALUES(?1, datetime('now'))",
                [version],
            )
            .map_err(map_rusqlite_error)?;
    }

    Ok(())
}
