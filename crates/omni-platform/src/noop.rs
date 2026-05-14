use omni_core::{AppError, AppResult};

use crate::traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyRegistration, PasteAdapter, UrlOpener,
};

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopClipboardAdapter;

impl ClipboardAdapter for NoopClipboardAdapter {
    fn read_text(&self) -> AppResult<Option<String>> {
        Err(AppError::platform("当前平台暂未实现剪切板读取能力"))
    }

    fn write_text(&self, _text: &str) -> AppResult<()> {
        Err(AppError::platform("当前平台暂未实现剪切板写入能力"))
    }

    fn current_change_token(&self) -> AppResult<Option<String>> {
        Ok(None)
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopHotkeyAdapter;

impl HotkeyAdapter for NoopHotkeyAdapter {
    fn register(&self, _registration: &HotkeyRegistration) -> AppResult<()> {
        Err(AppError::platform("当前平台暂未实现全局快捷键注册能力"))
    }

    fn unregister(&self, _accelerator: &str) -> AppResult<()> {
        Ok(())
    }

    fn unregister_all(&self) -> AppResult<()> {
        Ok(())
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopPasteAdapter;

impl PasteAdapter for NoopPasteAdapter {
    fn paste(&self) -> AppResult<()> {
        Err(AppError::permission_denied(
            "当前平台暂未实现自动粘贴或缺少相关权限",
        ))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopUrlOpener;

impl UrlOpener for NoopUrlOpener {
    fn open_url(&self, _url: &str) -> AppResult<()> {
        Err(AppError::platform("当前平台暂未实现 URL 打开能力"))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopAppLauncher;

impl AppLauncher for NoopAppLauncher {
    fn launch_or_focus(
        &self,
        _app_path: Option<&str>,
        _app_identifier: Option<&str>,
    ) -> AppResult<()> {
        Err(AppError::platform("当前平台暂未实现应用启动能力"))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopAppMetadataReader;

impl AppMetadataReader for NoopAppMetadataReader {
    fn read_metadata(
        &self,
        _app_path: Option<&str>,
        _app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata> {
        Ok(AppMetadata {
            name: None,
            bundle_identifier: None,
            icon_path: None,
        })
    }
}
