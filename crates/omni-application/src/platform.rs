use omni_core::{AppError, AppResult};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HotkeyRegistration {
    pub action: String,
    pub accelerator: String,
}

/// 全局快捷键事件（跨平台）
#[derive(Debug, Clone)]
pub struct HotkeyEvent {
    pub action: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppMetadata {
    pub name: Option<String>,
    pub bundle_identifier: Option<String>,
    pub icon_path: Option<String>,
}

pub trait ClipboardAdapter: Send + Sync {
    fn read_text(&self) -> AppResult<Option<String>>;
    fn write_text(&self, text: &str) -> AppResult<()>;
    fn read_image(&self) -> AppResult<Option<Vec<u8>>> {
        Err(AppError::platform("当前平台暂未实现剪切板图片读取"))
    }
    fn write_image(&self, _data: &[u8]) -> AppResult<()> {
        Err(AppError::platform("当前平台暂未实现剪切板图片写入"))
    }
    fn current_change_token(&self) -> AppResult<Option<String>>;
}

pub trait HotkeyAdapter: Send + Sync {
    /// 同一物理快捷键可能有多种写法，优先使用系统注册时的标识。
    fn native_hotkey_id(_accelerator: &str) -> Option<String>
    where
        Self: Sized,
    {
        None
    }

    fn register(&self, registration: &HotkeyRegistration) -> AppResult<()>;
    fn unregister(&self, accelerator: &str) -> AppResult<()>;
    fn unregister_all(&self) -> AppResult<()>;
}

pub trait PasteAdapter: Send + Sync {
    fn paste(&self) -> AppResult<()>;
}

pub trait UrlOpener: Send + Sync {
    fn open_url(&self, url: &str) -> AppResult<()>;
}

pub trait AppLauncher: Send + Sync {
    fn launch_or_focus(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<()>;
}

pub trait AppMetadataReader: Send + Sync {
    fn read_metadata(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata>;
}
