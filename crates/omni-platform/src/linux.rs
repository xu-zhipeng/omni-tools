// Linux 全局快捷键监听（仅在 Linux 目标编译）
#[cfg(target_os = "linux")]
pub mod hotkey;
#[cfg(target_os = "linux")]
pub use hotkey::start_hotkey_listener;

pub use crate::noop::{
    NoopAppLauncher as LinuxAppLauncher, NoopAppMetadataReader as LinuxAppMetadataReader,
    NoopClipboardAdapter as LinuxClipboardAdapter, NoopHotkeyAdapter as LinuxHotkeyAdapter,
    NoopPasteAdapter as LinuxPasteAdapter, NoopUrlOpener as LinuxUrlOpener,
};
