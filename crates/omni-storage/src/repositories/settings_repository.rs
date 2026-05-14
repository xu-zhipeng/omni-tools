use chrono::Utc;
use rusqlite::{params, Connection};

use crate::database::map_rusqlite_error;
use omni_core::{AppResult, AppSettings};

const APP_SETTINGS_KEY: &str = "app_settings";

pub struct SettingsRepository<'a> {
    connection: &'a Connection,
}

impl<'a> SettingsRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn load(&self) -> AppResult<Option<AppSettings>> {
        let mut statement = self
            .connection
            .prepare("SELECT value FROM app_settings WHERE key = ?1")
            .map_err(map_rusqlite_error)?;

        let mut rows = statement
            .query([APP_SETTINGS_KEY])
            .map_err(map_rusqlite_error)?;

        let Some(row) = rows.next().map_err(map_rusqlite_error)? else {
            return Ok(None);
        };

        let value: String = row.get(0).map_err(map_rusqlite_error)?;
        let settings = serde_json::from_str::<AppSettings>(&value)
            .map_err(|error| omni_core::AppError::database(error.to_string()))?;

        Ok(Some(settings))
    }

    pub fn save(&self, settings: &AppSettings) -> AppResult<()> {
        let value = serde_json::to_string(settings)
            .map_err(|error| omni_core::AppError::database(error.to_string()))?;

        self.connection
            .execute(
                r#"
                INSERT INTO app_settings (key, value, updated_at)
                VALUES (?1, ?2, ?3)
                ON CONFLICT(key) DO UPDATE SET
                    value = excluded.value,
                    updated_at = excluded.updated_at
                "#,
                params![APP_SETTINGS_KEY, value, Utc::now().to_rfc3339()],
            )
            .map_err(map_rusqlite_error)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::open_in_memory_database;
    use omni_core::AppSettings;

    use super::SettingsRepository;

    #[test]
    fn should_save_and_load_settings() {
        let connection = open_in_memory_database().expect("database should open");
        let repository = SettingsRepository::new(&connection);
        let settings = AppSettings::default();

        repository.save(&settings).expect("settings should save");
        let loaded = repository
            .load()
            .expect("settings load should succeed")
            .expect("settings should exist");

        assert_eq!(loaded, settings);
    }
}
