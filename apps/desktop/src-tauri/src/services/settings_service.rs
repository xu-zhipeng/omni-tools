use rusqlite::Connection;

use omni_core::{AppResult, AppSettings, TargetPlatform};
use omni_storage::SettingsRepository;

pub struct SettingsService;

impl SettingsService {
    pub fn new() -> Self {
        Self
    }

    pub fn load_or_initialize(
        &self,
        connection: &Connection,
        platform: TargetPlatform,
    ) -> AppResult<AppSettings> {
        let repository = SettingsRepository::new(connection);

        if let Some(settings) = repository.load()? {
            return Ok(settings);
        }

        let settings = AppSettings::for_platform(platform);
        repository.save(&settings)?;
        Ok(settings)
    }

    pub fn update_settings(
        &self,
        connection: &Connection,
        settings: &AppSettings,
    ) -> AppResult<AppSettings> {
        let repository = SettingsRepository::new(connection);
        repository.save(settings)?;
        Ok(settings.clone())
    }

    pub fn reset_to_default(
        &self,
        connection: &Connection,
        platform: TargetPlatform,
    ) -> AppResult<AppSettings> {
        let settings = AppSettings::for_platform(platform);
        let repository = SettingsRepository::new(connection);
        repository.save(&settings)?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use omni_core::TargetPlatform;
    use omni_storage::open_in_memory_database;

    use super::SettingsService;

    #[test]
    fn should_initialize_default_settings_when_empty() {
        let connection = open_in_memory_database().expect("database should open");
        let service = SettingsService::new();

        let settings = service
            .load_or_initialize(&connection, TargetPlatform::MacOs)
            .expect("settings should initialize");

        assert_eq!(
            settings.hotkeys.open_search.as_deref(),
            Some("Option+Space")
        );
    }

}
