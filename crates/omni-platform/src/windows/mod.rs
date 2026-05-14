// Omni Tools — Windows 平台适配层
//
// 本文件根据目标平台条件编译：
// - Windows (target_os = "windows")：使用基于 Win32 API 的真实适配器
// - 其他平台：回退到 noop 空实现，保持跨平台编译

#[cfg(target_os = "windows")]
mod imp;
#[cfg(target_os = "windows")]
pub use imp::*;

#[cfg(target_os = "windows")]
pub mod hotkey;

#[cfg(not(target_os = "windows"))]
pub use crate::noop::{
    NoopAppLauncher as WindowsAppLauncher,
    NoopAppMetadataReader as WindowsAppMetadataReader,
    NoopClipboardAdapter as WindowsClipboardAdapter,
    NoopHotkeyAdapter as WindowsHotkeyAdapter,
    NoopPasteAdapter as WindowsPasteAdapter,
    NoopUrlOpener as WindowsUrlOpener,
};
