pub mod linux;
pub mod macos;
pub mod noop;
pub mod traits;
pub mod windows;

pub use traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyEvent, HotkeyRegistration, PasteAdapter, UrlOpener,
};

use std::sync::mpsc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

pub fn platform_ready() -> bool {
    true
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
        let _ = (registrations, stop);
        Err("Linux 暂未实现全局快捷键监听".to_string())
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
