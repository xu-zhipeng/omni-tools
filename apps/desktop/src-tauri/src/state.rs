use std::sync::Mutex;

use rusqlite::Connection;

use crate::services::{HotkeyService, SettingsService};
use omni_core::{AppResult, AppSettings, TargetPlatform};
use omni_platform::DefaultHotkeyAdapter;
use omni_storage::open_database;

pub struct AppState {
    pub app_name: &'static str,
    pub platform: TargetPlatform,
    pub connection: Mutex<Connection>,
    pub settings_service: SettingsService,
    pub hotkey_service: Mutex<HotkeyService<DefaultHotkeyAdapter>>,
}

impl AppState {
    pub fn new() -> AppResult<Self> {
        let platform = TargetPlatform::current();
        let connection = open_database()?;
        let settings_service = SettingsService::new();
        let settings = settings_service.load_or_initialize(&connection, platform)?;

        let mut hotkey_service = HotkeyService::new(DefaultHotkeyAdapter::default());
        hotkey_service.refresh_hotkeys(&settings.hotkeys, &[])?;

        Ok(Self {
            app_name: omni_core::APP_NAME,
            platform,
            connection: Mutex::new(connection),
            settings_service,
            hotkey_service: Mutex::new(hotkey_service),
        })
    }

    pub fn load_settings(&self) -> AppResult<AppSettings> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| omni_core::AppError::database("数据库连接状态异常"))?;
        self.settings_service
            .load_or_initialize(&connection, self.platform)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<AppSettings> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| omni_core::AppError::database("数据库连接状态异常"))?;
        let saved = self
            .settings_service
            .update_settings(&connection, settings)?;

        self.hotkey_service
            .lock()
            .map_err(|_| omni_core::AppError::platform("快捷键服务状态异常"))?
            .refresh_hotkeys(&saved.hotkeys, &[])?;

        Ok(saved)
    }

    pub fn reset_settings(&self) -> AppResult<AppSettings> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| omni_core::AppError::database("数据库连接状态异常"))?;
        let reset = self
            .settings_service
            .reset_to_default(&connection, self.platform)?;

        self.hotkey_service
            .lock()
            .map_err(|_| omni_core::AppError::platform("快捷键服务状态异常"))?
            .refresh_hotkeys(&reset.hotkeys, &[])?;

        Ok(reset)
    }
}
