use crate::repositories::SettingsRepository;
use omni_core::{AppResult, AppSettings, TargetPlatform};

#[derive(Default)]
pub struct SettingsService;

impl SettingsService {
    pub fn new() -> Self {
        Self
    }

    pub fn load_or_initialize(
        &self,
        repository: &impl SettingsRepository,
        platform: TargetPlatform,
    ) -> AppResult<AppSettings> {
        if let Some(settings) = repository.load()? {
            return Ok(settings);
        }

        let settings = AppSettings::for_platform(platform);
        repository.save(&settings)?;
        Ok(settings)
    }

    pub fn update_settings(
        &self,
        repository: &impl SettingsRepository,
        settings: &AppSettings,
    ) -> AppResult<AppSettings> {
        repository.save(settings)?;
        Ok(settings.clone())
    }

    pub fn reset_to_default(
        &self,
        repository: &impl SettingsRepository,
        platform: TargetPlatform,
    ) -> AppResult<AppSettings> {
        let settings = AppSettings::for_platform(platform);
        repository.save(&settings)?;
        Ok(settings)
    }
}
