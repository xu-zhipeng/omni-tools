use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use omni_core::{AppError, AppResult};

use crate::traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyRegistration, PasteAdapter, UrlOpener,
};

// macOS 专属：全局快捷键监听（仅 macOS 目标编译）
#[cfg(target_os = "macos")]
pub mod hotkey;
#[cfg(target_os = "macos")]
pub use hotkey::start_hotkey_listener;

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
        let identifier = app_identifier
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let path = app_path.map(str::trim).filter(|value| !value.is_empty());

        // 1) 有 bundle identifier 时优先尝试聚焦已有窗口
        if let Some(bundle_id) = identifier {
            // 用 osascript 激活已运行的应用
            let status = Command::new("osascript")
                .args([
                    "-e",
                    &format!(
                        "tell application id \"{bundle_id}\" to activate"
                    ),
                ])
                .status();

            if let Ok(status) = status {
                if status.success() {
                    return Ok(());
                }
            }

            // 聚焦失败，回退启动
            let status = Command::new("open")
                .args(["-b", bundle_id])
                .status()
                .map_err(|error| {
                    AppError::platform(format!("按 bundle identifier 启动应用失败：{error}"))
                })?;

            if status.success() {
                return Ok(());
            }
        }

        // 2) 有路径时尝试按路径聚焦/启动
        if let Some(app_path) = path {
            if !Path::new(app_path).exists() {
                return Err(AppError::InvalidAppPath {
                    path: app_path.to_string(),
                });
            }

            // 先从路径提取 bundle name 尝试聚焦
            if let Some(file_stem) = Path::new(app_path).file_stem().and_then(|s| s.to_str()) {
                let escaped = file_stem.replace('"', "\\\"");
                let status = Command::new("osascript")
                    .args([
                        "-e",
                        &format!(
                            "tell application \"{escaped}\" to activate"
                        ),
                    ])
                    .status();

                if let Ok(status) = status {
                    if status.success() {
                        return Ok(());
                    }
                }
            }

            // 聚焦失败，启动应用
            let status = Command::new("open")
                .args(["-a", app_path])
                .status()
                .map_err(|error| {
                    AppError::platform(format!("按应用路径启动应用失败：{error}"))
                })?;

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

        // 使用 mdls 从 .app bundle 读取 Spotlight 元数据
        let (md_name, md_id, md_icon) = if let Some(ref p) = normalized_path {
            read_mdls_metadata(p).unwrap_or_default()
        } else {
            (None, None, None)
        };

        let name = md_name.or_else(|| {
            normalized_path
                .as_deref()
                .and_then(|value| Path::new(value).file_stem())
                .and_then(|value| value.to_str())
                .map(ToOwned::to_owned)
                .or_else(|| bundle_identifier.clone())
        });

        Ok(AppMetadata {
            name,
            bundle_identifier: md_id.or(bundle_identifier),
            icon_path: md_icon.or(normalized_path),
        })
    }
}

/// 调用 `mdls` 读取应用 bundle 的 Spotlight 元数据。
///
/// 返回 `(display_name, bundle_identifier, icon_file)`。
fn read_mdls_metadata(app_path: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let output = Command::new("mdls")
        .args([
            "-name", "kMDItemDisplayName",
            "-name", "kMDItemCFBundleIdentifier",
            "-name", "kMDItemIconFile",
            app_path,
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut name = None;
    let mut bundle_id = None;
    let mut icon_file = None;

    for line in stdout.lines() {
        let line = line.trim();
        if let Some(val) = line.strip_prefix("kMDItemDisplayName = ") {
            name = Some(parse_mdls_value(val).to_owned());
        } else if let Some(val) = line.strip_prefix("kMDItemCFBundleIdentifier = ") {
            bundle_id = Some(parse_mdls_value(val).to_owned());
        } else if let Some(val) = line.strip_prefix("kMDItemIconFile = ") {
            let icon = parse_mdls_value(val).to_owned();
            if !icon.is_empty() {
                icon_file = Some(icon);
            }
        }
    }

    let has_any = name.is_some() || bundle_id.is_some() || icon_file.is_some();
    if has_any { Some((name, bundle_id, icon_file)) } else { None }
}

/// 解析 mdls 输出中的值（去掉引号、null 等）。
fn parse_mdls_value(value: &str) -> &str {
    let v = value.trim();
    if v == "(null)" || v == "<null>" || v == "(\n)" {
        return "";
    }
    v.trim_matches('"').trim_matches('\'')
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
