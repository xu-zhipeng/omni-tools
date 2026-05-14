use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use omni_core::{AppError, AppResult};

use crate::traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyRegistration, PasteAdapter, UrlOpener,
};

#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsClipboardAdapter;

impl ClipboardAdapter for MacOsClipboardAdapter {
    fn read_text(&self) -> AppResult<Option<String>> {
        let output = Command::new("pbpaste")
            .output()
            .map_err(|error| AppError::platform(format!("执行 pbpaste 失败：{error}")))?;

        if !output.status.success() {
            return Err(AppError::platform(format!(
                "读取 macOS 剪切板失败，退出码：{:?}",
                output.status.code()
            )));
        }

        if output.stdout.is_empty() {
            return Ok(None);
        }

        Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
    }

    fn write_text(&self, text: &str) -> AppResult<()> {
        let mut child = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|error| AppError::platform(format!("执行 pbcopy 失败：{error}")))?;

        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| AppError::platform("无法获取 pbcopy 标准输入"))?;
        stdin
            .write_all(text.as_bytes())
            .map_err(|error| AppError::platform(format!("写入剪切板内容失败：{error}")))?;

        let status = child
            .wait()
            .map_err(|error| AppError::platform(format!("等待 pbcopy 进程结束失败：{error}")))?;

        if status.success() {
            Ok(())
        } else {
            Err(AppError::platform(format!(
                "写入 macOS 剪切板失败，退出码：{:?}",
                status.code()
            )))
        }
    }

    fn current_change_token(&self) -> AppResult<Option<String>> {
        let content = self.read_text()?;
        Ok(content.map(|value| build_change_token(&value)))
    }
}

#[derive(Debug, Clone, Default)]
pub struct MacOsHotkeyAdapter {
    registry: Arc<Mutex<HashSet<String>>>,
}

impl HotkeyAdapter for MacOsHotkeyAdapter {
    fn register(&self, registration: &HotkeyRegistration) -> AppResult<()> {
        let mut registry = self
            .registry
            .lock()
            .map_err(|_| AppError::platform("快捷键注册表已损坏"))?;

        if registry.contains(&registration.accelerator) {
            return Err(AppError::hotkey_conflict(format!(
                "快捷键 `{}` 已在当前应用内注册",
                registration.accelerator
            )));
        }

        registry.insert(registration.accelerator.clone());
        Ok(())
    }

    fn unregister(&self, accelerator: &str) -> AppResult<()> {
        let mut registry = self
            .registry
            .lock()
            .map_err(|_| AppError::platform("快捷键注册表已损坏"))?;
        registry.remove(accelerator);
        Ok(())
    }

    fn unregister_all(&self) -> AppResult<()> {
        let mut registry = self
            .registry
            .lock()
            .map_err(|_| AppError::platform("快捷键注册表已损坏"))?;
        registry.clear();
        Ok(())
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsPasteAdapter;

impl PasteAdapter for MacOsPasteAdapter {
    fn paste(&self) -> AppResult<()> {
        let status = Command::new("osascript")
            .args([
                "-e",
                "tell application \"System Events\" to keystroke \"v\" using command down",
            ])
            .status()
            .map_err(|error| AppError::platform(format!("执行 osascript 失败：{error}")))?;

        if status.success() {
            Ok(())
        } else {
            Err(AppError::permission_denied(
                "macOS 自动粘贴失败，可能缺少辅助功能权限",
            ))
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsUrlOpener;

impl UrlOpener for MacOsUrlOpener {
    fn open_url(&self, url: &str) -> AppResult<()> {
        let status = Command::new("open")
            .arg(url)
            .status()
            .map_err(|error| AppError::platform(format!("执行 open 命令失败：{error}")))?;

        if status.success() {
            Ok(())
        } else {
            Err(AppError::platform(format!(
                "macOS 打开 URL 失败，退出码：{:?}",
                status.code()
            )))
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsAppLauncher;

impl AppLauncher for MacOsAppLauncher {
    fn launch_or_focus(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<()> {
        if let Some(identifier) = app_identifier
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let status = Command::new("open")
                .args(["-b", identifier])
                .status()
                .map_err(|error| {
                    AppError::platform(format!("按 bundle identifier 启动应用失败：{error}"))
                })?;

            if status.success() {
                return Ok(());
            }
        }

        if let Some(path) = app_path.map(str::trim).filter(|value| !value.is_empty()) {
            if !Path::new(path).exists() {
                return Err(AppError::InvalidAppPath {
                    path: path.to_string(),
                });
            }

            let status = Command::new("open")
                .args(["-a", path])
                .status()
                .map_err(|error| AppError::platform(format!("按应用路径启动应用失败：{error}")))?;

            if status.success() {
                return Ok(());
            }

            return Err(AppError::platform(format!(
                "macOS 启动应用失败，退出码：{:?}",
                status.code()
            )));
        }

        Err(AppError::validation(
            "app_target",
            "应用路径和平台标识不能同时为空",
        ))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsAppMetadataReader;

impl AppMetadataReader for MacOsAppMetadataReader {
    fn read_metadata(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata> {
        let normalized_path = app_path
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);
        let bundle_identifier = app_identifier
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);

        let name = normalized_path
            .as_deref()
            .and_then(|value| Path::new(value).file_stem())
            .and_then(|value| value.to_str())
            .map(ToOwned::to_owned)
            .or_else(|| bundle_identifier.clone());

        Ok(AppMetadata {
            name,
            bundle_identifier,
            icon_path: normalized_path,
        })
    }
}

/// macOS 全局快捷键监听（占位实现）。
///
/// macOS 需要辅助功能权限才能注册全局快捷键，当前版本暂未实现真正的
/// 全局快捷键注册，仅保持通道存活以便监听线程响应重载信号。
pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<crate::traits::HotkeyEvent>, String> {
    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        // 保持引用使通道不关闭，直到收到停止信号
        let _tx = tx;
        let _registrations = registrations;

        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    });

    Ok(rx)
}

fn build_change_token(value: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    format!("clipboard:{}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::build_change_token;

    #[test]
    fn should_generate_stable_change_token_for_same_text() {
        let first = build_change_token("hello");
        let second = build_change_token("hello");
        assert_eq!(first, second);
    }

    #[test]
    fn should_generate_different_change_tokens_for_different_text() {
        let first = build_change_token("hello");
        let second = build_change_token("world");
        assert_ne!(first, second);
    }
}
