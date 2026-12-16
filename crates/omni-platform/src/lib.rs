mod favicon;
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod noop;
pub mod windows;

pub use favicon::fetch_favicon;
pub use omni_application::platform as traits;

pub use traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyEvent, HotkeyRegistration, PasteAdapter, UrlOpener,
};

use omni_core::AppResult;
#[cfg(not(target_os = "macos"))]
use omni_core::AppError;
use std::sync::mpsc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

pub fn platform_ready() -> bool {
    true
}

/// Extract application icon from exe/app and cache as a PNG image file.
/// Returns the cached file path on success, None on failure or unsupported platform.
pub fn cache_app_icon(app_path: &str, cache_dir: &std::path::Path) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        windows::cache_app_icon(app_path, cache_dir)
    }
    #[cfg(target_os = "macos")]
    {
        macos::cache_app_icon(app_path, cache_dir)
    }
    #[cfg(target_os = "linux")]
    {
        linux::cache_app_icon(app_path, cache_dir)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (app_path, cache_dir);
        None
    }
}

pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    #[cfg(target_os = "windows")]
    {
        windows::hotkey::start_hotkey_listener(registrations, stop)
    }

    #[cfg(target_os = "macos")]
    {
        macos::start_hotkey_listener(registrations, stop)
    }

    #[cfg(target_os = "linux")]
    {
        linux::start_hotkey_listener(registrations, stop)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (registrations, stop);
        Err("当前平台不支持全局快捷键".to_string())
    }
}

/// 检查当前应用是否在前台（macOS 专用）。
pub fn is_app_active() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::is_app_active()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// 隐藏应用。
///
/// - macOS: 设置 activationPolicy = Accessory + NSApp.hide，失活应用并隐藏程序坞图标
/// - 其他平台: 无操作（前端直接隐藏窗口即可）
pub fn hide_application() -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos::hide_application()
    }

    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

/// 激活应用。
///
/// - macOS: 设置 activationPolicy = Regular + activateIgnoringOtherApps，恢复程序坞图标并抢前台焦点
/// - 其他平台: 无操作（前端直接显示窗口即可）
pub fn activate_application() -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos::activate_application()
    }

    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

/// 运行时设置应用图标（macOS 程序坞图标）。
///
/// - macOS: 从 .icns 字节创建 NSImage 并调用 setApplicationIconImage:
/// - 其他平台: 无操作
pub fn set_app_icon(icns_data: &[u8]) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos::set_app_icon(icns_data)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = icns_data;
        Ok(())
    }
}

/// 检查修饰键手势是否可用。
///
/// - macOS: 返回 `Ok(bool)` — 已授权则 `true`，未授权则 `false`
/// - 其他平台: 返回 `Err` — 不支持修饰键手势
pub fn check_accessibility_permission() -> AppResult<bool> {
    #[cfg(target_os = "macos")]
    {
        Ok(macos::is_accessibility_trusted())
    }

    #[cfg(not(target_os = "macos"))]
    {
        Err(AppError::platform(
            "当前系统不支持纯修饰键快捷键（如 Ctrl+Alt、双击修饰键等），请录制包含主键的组合键。",
        ))
    }
}

/// 打开辅助功能授权设置页。
pub fn open_accessibility_settings() -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        macos::open_accessibility_settings()
    }

    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub type DefaultClipboardAdapter = macos::MacOsClipboardAdapter;
#[cfg(target_os = "macos")]
pub type DefaultHotkeyAdapter = macos::MacOsHotkeyAdapter;
#[cfg(target_os = "macos")]
pub type DefaultPasteAdapter = macos::MacOsPasteAdapter;
#[cfg(target_os = "macos")]
pub type DefaultUrlOpener = macos::MacOsUrlOpener;
#[cfg(target_os = "macos")]
pub type DefaultAppLauncher = macos::MacOsAppLauncher;
#[cfg(target_os = "macos")]
pub type DefaultAppMetadataReader = macos::MacOsAppMetadataReader;

#[cfg(target_os = "windows")]
pub type DefaultClipboardAdapter = windows::WindowsClipboardAdapter;
#[cfg(target_os = "windows")]
pub type DefaultHotkeyAdapter = windows::WindowsHotkeyAdapter;
#[cfg(target_os = "windows")]
pub type DefaultPasteAdapter = windows::WindowsPasteAdapter;
#[cfg(target_os = "windows")]
pub type DefaultUrlOpener = windows::WindowsUrlOpener;
#[cfg(target_os = "windows")]
pub type DefaultAppLauncher = windows::WindowsAppLauncher;
#[cfg(target_os = "windows")]
pub type DefaultAppMetadataReader = windows::WindowsAppMetadataReader;

#[cfg(target_os = "linux")]
pub type DefaultClipboardAdapter = linux::LinuxClipboardAdapter;
#[cfg(target_os = "linux")]
pub type DefaultHotkeyAdapter = linux::LinuxHotkeyAdapter;
#[cfg(target_os = "linux")]
pub type DefaultPasteAdapter = linux::LinuxPasteAdapter;
#[cfg(target_os = "linux")]
pub type DefaultUrlOpener = linux::LinuxUrlOpener;
#[cfg(target_os = "linux")]
pub type DefaultAppLauncher = linux::LinuxAppLauncher;
#[cfg(target_os = "linux")]
pub type DefaultAppMetadataReader = linux::LinuxAppMetadataReader;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub use noop::{
    NoopClipboardAdapter as DefaultClipboardAdapter,
    NoopHotkeyAdapter as DefaultHotkeyAdapter,
    NoopPasteAdapter as DefaultPasteAdapter,
    NoopUrlOpener as DefaultUrlOpener,
    NoopAppLauncher as DefaultAppLauncher,
    NoopAppMetadataReader as DefaultAppMetadataReader,
};
