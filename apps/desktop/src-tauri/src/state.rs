use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Instant;

use rusqlite::Connection;

use crate::services::{
    AppShortcutService, ClipboardService, HotkeyService, QuickLinkService, SettingsService,
};
use omni_core::{AppResult, AppSettings, TargetPlatform};
use omni_platform::{
    DefaultAppLauncher, DefaultAppMetadataReader, DefaultClipboardAdapter, DefaultHotkeyAdapter,
    DefaultPasteAdapter, DefaultUrlOpener,
};
use omni_storage::open_database;

pub struct AppState {
    pub app_name: &'static str,
    pub platform: TargetPlatform,
    pub connection: Mutex<Connection>,
    pub settings_service: SettingsService,
    pub hotkey_service: Mutex<HotkeyService<DefaultHotkeyAdapter>>,
    pub clipboard_service: ClipboardService,
    pub quick_link_service: QuickLinkService,
    pub app_shortcut_service: AppShortcutService,
    pub hotkey_reload_tx: Mutex<Option<mpsc::Sender<()>>>,
    pub hotkey_suppressed: AtomicBool,
    pub hotkey_suppressed_since: Mutex<Option<Instant>>,
}

impl AppState {
    pub fn new() -> AppResult<Self> {
        let platform = TargetPlatform::current();
        let connection = open_database()?;
        let settings_service = SettingsService::new();
        let settings = settings_service.load_or_initialize(&connection, platform)?;

        let app_shortcut_service = AppShortcutService::new(
            Box::new(DefaultAppLauncher::default()),
            Box::new(DefaultAppMetadataReader::default()),
        );

        let app_bindings = if settings.app_shortcut.enabled {
            app_shortcut_service
                .collect_hotkey_bindings(&connection)
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let mut hotkey_service = HotkeyService::new(DefaultHotkeyAdapter::default());
        hotkey_service.refresh_hotkeys(&settings.hotkeys, &app_bindings)?;

        let cache_dir = omni_storage::clipboard_image_cache_dir()?;
        let clipboard_service = ClipboardService::new(
            Box::new(DefaultClipboardAdapter::default()),
            Box::new(DefaultPasteAdapter::default()),
            cache_dir,
        );

        let quick_link_service = QuickLinkService::new(Box::new(DefaultUrlOpener::default()));

        Ok(Self {
            app_name: omni_core::APP_NAME,
            platform,
            connection: Mutex::new(connection),
            settings_service,
            hotkey_service: Mutex::new(hotkey_service),
            clipboard_service,
            quick_link_service,
            app_shortcut_service,
            hotkey_reload_tx: Mutex::new(None),
            hotkey_suppressed: AtomicBool::new(false),
            hotkey_suppressed_since: Mutex::new(None),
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

        let app_bindings = if saved.app_shortcut.enabled {
            self.app_shortcut_service
                .collect_hotkey_bindings(&connection)?
        } else {
            Vec::new()
        };

        self.hotkey_service
            .lock()
            .map_err(|_| omni_core::AppError::platform("快捷键服务状态异常"))?
            .refresh_hotkeys(&saved.hotkeys, &app_bindings)?;

        self.clipboard_service
            .run_cleanup(&connection, &saved.clipboard)?;

        // 清理孤儿图标缓存文件
        let _ = self.run_icon_cleanup(&connection);

        // 通知快捷键监听线程重新注册
        if let Some(tx) = self.hotkey_reload_tx.lock().unwrap().as_ref() {
            let _ = tx.send(());
        }

        Ok(saved)
    }

    pub fn refresh_app_hotkeys(&self) -> AppResult<()> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| omni_core::AppError::database("数据库连接状态异常"))?;

        let settings = self
            .settings_service
            .load_or_initialize(&connection, self.platform)?;

        let app_bindings = if settings.app_shortcut.enabled {
            self.app_shortcut_service
                .collect_hotkey_bindings(&connection)?
        } else {
            Vec::new()
        };

        self.hotkey_service
            .lock()
            .map_err(|_| omni_core::AppError::platform("快捷键服务状态异常"))?
            .refresh_hotkeys(&settings.hotkeys, &app_bindings)?;

        // 应用快捷键增删改后，同步通知运行中的 OS 级监听器重载。
        if let Some(tx) = self.hotkey_reload_tx.lock().unwrap().as_ref() {
            let _ = tx.send(());
        }

        Ok(())
    }

    pub fn reset_settings(&self) -> AppResult<AppSettings> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| omni_core::AppError::database("数据库连接状态异常"))?;
        let reset = self
            .settings_service
            .reset_to_default(&connection, self.platform)?;

        let app_bindings = self
            .app_shortcut_service
            .collect_hotkey_bindings(&connection)?;

        self.hotkey_service
            .lock()
            .map_err(|_| omni_core::AppError::platform("快捷键服务状态异常"))?
            .refresh_hotkeys(&reset.hotkeys, &app_bindings)?;

        // 通知快捷键监听线程重新注册
        if let Some(tx) = self.hotkey_reload_tx.lock().unwrap().as_ref() {
            let _ = tx.send(());
        }

        Ok(reset)
    }

    /// 扫描 icons/ 缓存目录，删除未被任何数据库记录引用的孤儿图标文件。
    fn run_icon_cleanup(&self, connection: &Connection) -> AppResult<()> {
        let cache_dir = omni_storage::icon_cache_dir()?;

        // 收集所有被引用的图标路径
        let mut referenced: HashSet<String> = HashSet::new();

        let mut stmt = connection
            .prepare("SELECT icon_path FROM app_shortcuts WHERE icon_path IS NOT NULL")
            .map_err(|e| omni_core::AppError::database(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, Option<String>>(0))
            .map_err(|e| omni_core::AppError::database(e.to_string()))?;
        for row in rows.flatten() {
            if let Some(path) = row {
                referenced.insert(path);
            }
        }

        let mut stmt = connection
            .prepare("SELECT icon_path FROM quick_links WHERE icon_path IS NOT NULL")
            .map_err(|e| omni_core::AppError::database(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, Option<String>>(0))
            .map_err(|e| omni_core::AppError::database(e.to_string()))?;
        for row in rows.flatten() {
            if let Some(path) = row {
                referenced.insert(path);
            }
        }

        // 扫描目录，删除未引用的文件
        if let Ok(entries) = std::fs::read_dir(&cache_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let path_str = path.to_string_lossy().into_owned();
                    if !referenced.contains(&path_str) {
                        let _ = std::fs::remove_file(&path);
                        tracing::debug!(path = %path_str, "removed orphaned icon file");
                    }
                }
            }
        }

        Ok(())
    }
}
