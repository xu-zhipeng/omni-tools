// Omni Tools — macOS 平台适配层
//
// 本文件根据目标平台条件编译：
// - macOS (target_os = "macos")：使用基于系统 API 的真实适配器
// - 其他平台：模块为空，保持跨平台编译

#[cfg(target_os = "macos")]
mod imp;
#[cfg(target_os = "macos")]
pub use imp::*;

#[cfg(target_os = "macos")]
pub mod hotkey;
#[cfg(target_os = "macos")]
pub use hotkey::start_hotkey_listener;
