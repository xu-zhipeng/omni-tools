// Linux 全局快捷键监听（仅在 Linux 目标编译）
#[cfg(target_os = "linux")]
pub mod hotkey;
#[cfg(target_os = "linux")]
pub use hotkey::start_hotkey_listener;

// Linux 适配器实现（仅在 Linux 目标编译）
#[cfg(target_os = "linux")]
mod imp;
#[cfg(target_os = "linux")]
pub use imp::{
    cache_app_icon, LinuxAppLauncher, LinuxAppMetadataReader, LinuxClipboardAdapter,
    LinuxHotkeyAdapter, LinuxPasteAdapter, LinuxUrlOpener,
};
