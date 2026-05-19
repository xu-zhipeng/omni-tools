use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use omni_core::{AppError, AppResult};
use tracing::warn;

use crate::traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyRegistration, PasteAdapter, UrlOpener,
};

// ---------------------------------------------------------------
// LinuxClipboardAdapter
// ---------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxClipboardAdapter;

impl LinuxClipboardAdapter {
    fn is_wayland() -> bool {
        std::env::var("WAYLAND_DISPLAY")
            .ok()
            .filter(|v| !v.is_empty())
            .is_some()
    }

    fn read_with_wl_paste() -> AppResult<Option<String>> {
        let output = Command::new("wl-paste")
            .output()
            .map_err(|e| AppError::platform(format!("执行 wl-paste 失败：{e}")))?;
        if !output.status.success() {
            return Err(AppError::platform("wl-paste 读取剪切板失败"));
        }
        if output.stdout.is_empty() {
            return Ok(None);
        }
        Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
    }

    fn read_with_xclip() -> AppResult<Option<String>> {
        let output = Command::new("xclip")
            .args(["-o", "-selection", "clipboard"])
            .output()
            .map_err(|e| AppError::platform(format!("执行 xclip 失败：{e}")))?;
        if !output.status.success() {
            return Err(AppError::platform("xclip 读取剪切板失败"));
        }
        if output.stdout.is_empty() {
            return Ok(None);
        }
        Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
    }
}

impl ClipboardAdapter for LinuxClipboardAdapter {
    fn read_text(&self) -> AppResult<Option<String>> {
        if Self::is_wayland() {
            Self::read_with_wl_paste().or_else(|_| Self::read_with_xclip())
        } else {
            Self::read_with_xclip().or_else(|_| Self::read_with_wl_paste())
        }
    }

    fn write_text(&self, text: &str) -> AppResult<()> {
        let result = if Self::is_wayland() {
            write_with_wl_copy(text).or_else(|e| write_with_xclip(text).map_err(|_| e))
        } else {
            write_with_xclip(text).or_else(|e| write_with_wl_copy(text).map_err(|_| e))
        };
        result.map_err(|e| AppError::platform(format!("写入剪切板失败：{e}")))
    }

    fn read_image(&self) -> AppResult<Option<Vec<u8>>> {
        let result = if Self::is_wayland() {
            read_image_with_wl_paste().or_else(|_| read_image_with_xclip())
        } else {
            read_image_with_xclip().or_else(|_| read_image_with_wl_paste())
        };
        result.or_else(|e| {
            warn!("Linux 读取剪切板图片失败：{e}");
            Err(e)
        })
    }

    fn write_image(&self, data: &[u8]) -> AppResult<()> {
        let result = if Self::is_wayland() {
            write_image_with_wl_copy(data).or_else(|e| write_image_with_xclip(data).map_err(|_| e))
        } else {
            write_image_with_xclip(data).or_else(|e| write_image_with_wl_copy(data).map_err(|_| e))
        };
        result.map_err(|e| AppError::platform(format!("写入剪切板图片失败：{e}")))
    }

    fn current_change_token(&self) -> AppResult<Option<String>> {
        // 同时检测文本和图片变更，避免仅复制图片时 token 不变导致漏记录
        let mut hasher = std::collections::hash_map::DefaultHasher::new();

        let text = self.read_text().unwrap_or(None);
        text.hash(&mut hasher);

        let image: Option<Vec<u8>> = match self.read_image() {
            Ok(Some(data)) => Some(data),
            _ => None,
        };
        image.hash(&mut hasher);

        Ok(Some(format!("clipboard:{:x}", hasher.finish())))
    }
}

// ---------------------------------------------------------------
// Linux Image Clipboard Helpers
// ---------------------------------------------------------------

fn read_image_with_wl_paste() -> AppResult<Option<Vec<u8>>> {
    // Try PNG first — most compositors offer this
    let output = Command::new("wl-paste")
        .args(["--type", "image/png"])
        .output()
        .map_err(|e| AppError::platform(format!("执行 wl-paste 失败：{e}")))?;
    if output.status.success() && !output.stdout.is_empty() {
        return Ok(Some(output.stdout));
    }
    // Fallback to BMP
    let output = Command::new("wl-paste")
        .args(["--type", "image/bmp"])
        .output()
        .map_err(|e| AppError::platform(format!("执行 wl-paste 失败：{e}")))?;
    if output.status.success() && !output.stdout.is_empty() {
        return bmp_to_png_bytes(&output.stdout);
    }
    Ok(None)
}

fn read_image_with_xclip() -> AppResult<Option<Vec<u8>>> {
    // Try PNG first — xclip can do on-the-fly conversion
    let output = Command::new("xclip")
        .args(["-o", "-selection", "clipboard", "-t", "image/png"])
        .output()
        .map_err(|e| AppError::platform(format!("执行 xclip 失败：{e}")))?;
    if output.status.success() && !output.stdout.is_empty() {
        return Ok(Some(output.stdout));
    }
    // Fallback to BMP
    let output = Command::new("xclip")
        .args(["-o", "-selection", "clipboard", "-t", "image/bmp"])
        .output()
        .map_err(|e| AppError::platform(format!("执行 xclip 失败：{e}")))?;
    if output.status.success() && !output.stdout.is_empty() {
        return bmp_to_png_bytes(&output.stdout);
    }
    Ok(None)
}

/// Decode BMP bytes and re-encode as PNG.
fn bmp_to_png_bytes(data: &[u8]) -> AppResult<Option<Vec<u8>>> {
    let img = image::load_from_memory(data)
        .map_err(|e| AppError::platform(format!("解码剪切板 BMP 图片失败：{e}")))?;
    let mut png_buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png_buf), image::ImageFormat::Png)
        .map_err(|e| AppError::platform(format!("转换剪切板图片至 PNG 失败：{e}")))?;
    Ok(Some(png_buf))
}

fn write_image_with_wl_copy(data: &[u8]) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("执行 wl-copy 失败：{e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(data)
            .map_err(|e| format!("写入 wl-copy 管道失败：{e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("等待 wl-copy 失败：{e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("wl-copy 写入图片失败".to_string())
    }
}

fn write_image_with_xclip(data: &[u8]) -> Result<(), String> {
    let mut child = Command::new("xclip")
        .args(["-selection", "clipboard", "-t", "image/png"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("执行 xclip 失败：{e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(data)
            .map_err(|e| format!("写入 xclip 管道失败：{e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("等待 xclip 失败：{e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("xclip 写入图片失败".to_string())
    }
}

fn write_with_wl_copy(text: &str) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("执行 wl-copy 失败：{e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("写入 wl-copy 管道失败：{e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("等待 wl-copy 失败：{e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("wl-copy 写入失败".to_string())
    }
}

fn write_with_xclip(text: &str) -> Result<(), String> {
    let mut child = Command::new("xclip")
        .args(["-selection", "clipboard"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("执行 xclip 失败：{e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("写入 xclip 管道失败：{e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("等待 xclip 失败：{e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("xclip 写入失败".to_string())
    }
}

// ---------------------------------------------------------------
// LinuxHotkeyAdapter
// ---------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct LinuxHotkeyAdapter {
    registry: Arc<Mutex<HashSet<String>>>,
}

impl HotkeyAdapter for LinuxHotkeyAdapter {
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

// ---------------------------------------------------------------
// LinuxPasteAdapter
// ---------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxPasteAdapter;

impl PasteAdapter for LinuxPasteAdapter {
    fn paste(&self) -> AppResult<()> {
        // 使用 ydotool（同时支持 X11/Wayland），模拟 Ctrl+V
        if Command::new("ydotool")
            .args(["key", "29:1", "47:1", "47:0", "29:0"])
            .status()
            .unwrap_or_default()
            .success()
        {
            return Ok(());
        }

        // 回退到 xdotool（X11）
        if Command::new("xdotool")
            .args(["key", "ctrl+v"])
            .status()
            .unwrap_or_default()
            .success()
        {
            return Ok(());
        }

        // 回退到 wtype（Wayland wlroots）
        if Command::new("wtype")
            .args(["-k", "ctrl+v"])
            .status()
            .unwrap_or_default()
            .success()
        {
            return Ok(());
        }

        Err(AppError::permission_denied(
            "Linux 自动粘贴失败，请安装 ydotool、xdotool 或 wtype 之一",
        ))
    }
}

// ---------------------------------------------------------------
// LinuxUrlOpener
// ---------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxUrlOpener;

impl UrlOpener for LinuxUrlOpener {
    fn open_url(&self, url: &str) -> AppResult<()> {
        let status = Command::new("xdg-open")
            .arg(url)
            .status()
            .map_err(|e| AppError::platform(format!("执行 xdg-open 失败：{e}")))?;

        if status.success() {
            Ok(())
        } else {
            Err(AppError::platform(format!(
                "Linux 打开 URL 失败，退出码：{:?}",
                status.code()
            )))
        }
    }
}

// ---------------------------------------------------------------
// LinuxAppLauncher
// ---------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxAppLauncher;

impl AppLauncher for LinuxAppLauncher {
    fn launch_or_focus(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<()> {
        let identifier = app_identifier
            .map(str::trim)
            .filter(|v| !v.is_empty());
        let path = app_path.map(str::trim).filter(|v| !v.is_empty());

        // 从 identifier 或 path 中推导 desktop-id
        let desktop_id = identifier.or_else(|| {
            path.and_then(|p| {
                let pb = Path::new(p);
                if pb.extension().map(|e| e == "desktop").unwrap_or(false) {
                    pb.file_stem().and_then(|s| s.to_str())
                } else {
                    None
                }
            })
        });

        // 1) 尝试聚焦已有窗口
        if let Some(id) = desktop_id {
            let app_name = id.rsplit('/').next().unwrap_or(id);
            if focus_window(app_name).is_ok() {
                return Ok(());
            }
        }

        // 2) 聚焦失败，按 desktop-id 启动
        if let Some(id) = desktop_id {
            let launch_id = id.strip_suffix(".desktop").unwrap_or(id);
            if Command::new("gtk-launch")
                .arg(launch_id)
                .status()
                .unwrap_or_default()
                .success()
            {
                return Ok(());
            }
        }

        // 3) 有路径时直接 spawn
        if let Some(p) = path {
            if !Path::new(p).exists() {
                return Err(AppError::InvalidAppPath {
                    path: p.to_string(),
                });
            }

            // 分离子进程，不等待
            Command::new(p)
                .spawn()
                .map_err(|e| AppError::platform(format!("启动应用失败：{e}")))?;
            return Ok(());
        }

        Err(AppError::validation(
            "app_target",
            "应用路径和桌面标识不能同时为空",
        ))
    }
}

/// 尝试通过 wmctrl 或 xdotool 聚焦已存在的应用窗口。
fn focus_window(app_name: &str) -> AppResult<()> {
    if Command::new("wmctrl")
        .args(["-a", app_name])
        .status()
        .unwrap_or_default()
        .success()
    {
        return Ok(());
    }

    if Command::new("xdotool")
        .args(["search", "--name", app_name, "windowactivate"])
        .status()
        .unwrap_or_default()
        .success()
    {
        return Ok(());
    }

    Err(AppError::platform(format!("无法聚焦窗口：{app_name}")))
}

// ---------------------------------------------------------------
// LinuxAppMetadataReader
// ---------------------------------------------------------------

#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxAppMetadataReader;

impl AppMetadataReader for LinuxAppMetadataReader {
    fn read_metadata(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata> {
        let path = app_path.map(str::trim).filter(|v| !v.is_empty());
        let identifier = app_identifier
            .map(str::trim)
            .filter(|v| !v.is_empty());

        // 搜索 .desktop 文件
        let desktop_entry = find_desktop_entry(path, identifier);

        if let Some(entry) = desktop_entry {
            let name = entry.name.clone().or_else(|| {
                path.and_then(|p| Path::new(p).file_stem())
                    .and_then(|s| s.to_str())
                    .map(ToOwned::to_owned)
                    .or_else(|| identifier.map(ToOwned::to_owned))
            });

            let icon_path = resolve_icon_path(&entry.icon);

            return Ok(AppMetadata {
                name,
                bundle_identifier: Some(entry.desktop_id.clone()),
                icon_path,
            });
        }

        // 没有 .desktop 文件，使用路径基本信息
        let name = path
            .and_then(|p| {
                Path::new(p)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(ToOwned::to_owned)
            })
            .or_else(|| identifier.map(ToOwned::to_owned));

        Ok(AppMetadata {
            name,
            bundle_identifier: identifier.map(ToOwned::to_owned),
            icon_path: path.map(ToOwned::to_owned),
        })
    }
}

/// 解析后的 .desktop 文件条目
struct DesktopEntry {
    desktop_id: String,
    name: Option<String>,
    icon: Option<String>,
}

/// 解析 .desktop 文件 + Exec 信息（内部使用）
struct ParsedDesktopEntry {
    desktop_id: String,
    name: Option<String>,
    icon: Option<String>,
    exec: Option<String>,
}

/// 搜索并返回匹配的 .desktop 文件条目
fn find_desktop_entry(
    app_path: Option<&str>,
    app_identifier: Option<&str>,
) -> Option<DesktopEntry> {
    // 情况 1: app_path 指向 .desktop 文件
    if let Some(p) = app_path {
        let path = Path::new(p);
        if path.extension().map(|e| e == "desktop").unwrap_or(false) && path.exists() {
            if let Some(parsed) = parse_desktop_file(path) {
                return Some(DesktopEntry {
                    desktop_id: parsed.desktop_id,
                    name: parsed.name,
                    icon: parsed.icon,
                });
            }
        }
    }

    // 情况 2: 按 identifier 搜索（在标准目录中找 .desktop 文件）
    if let Some(id) = app_identifier {
        let desktop_name = if id.ends_with(".desktop") {
            id.to_string()
        } else {
            format!("{id}.desktop")
        };
        for dir in desktop_search_dirs() {
            let candidate = dir.join(&desktop_name);
            if candidate.exists() {
                if let Some(parsed) = parse_desktop_file(&candidate) {
                    return Some(DesktopEntry {
                        desktop_id: id.to_string(),
                        name: parsed.name,
                        icon: parsed.icon,
                    });
                }
            }
        }
    }

    // 情况 3: 按 Exec= 匹配（在 .desktop 文件中搜索匹配的可执行文件名）
    if let Some(p) = app_path {
        let exe_name = Path::new(p).file_stem()?.to_str()?;
        for dir in desktop_search_dirs() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    if let Some(parsed) = parse_desktop_file(&entry.path()) {
                        if let Some(exec) = extract_exec_name(&parsed.exec) {
                            if exec == exe_name || exec == p {
                                return Some(DesktopEntry {
                                    desktop_id: parsed.desktop_id,
                                    name: parsed.name,
                                    icon: parsed.icon,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

/// 解析单个 .desktop 文件
fn parse_desktop_file(path: &Path) -> Option<ParsedDesktopEntry> {
    let content = std::fs::read_to_string(path).ok()?;
    let desktop_id = path.file_stem()?.to_str()?.to_string();

    let mut in_desktop_entry = false;
    let mut name: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut exec: Option<String> = None;

    // 获取系统语言代码
    let lang = std::env::var("LANG")
        .ok()
        .and_then(|l| l.split('.').next().map(|s| s.to_string()))
        .unwrap_or_default();

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }

        let pos = line.find('=')?;
        let key = line[..pos].trim();
        let value = line[pos + 1..].trim();

        match key {
            "Name" => {
                if name.is_none() {
                    name = Some(value.to_string());
                }
            }
            k if k.starts_with("Name[") && k.ends_with(']') => {
                let k_lang = &k[5..k.len() - 1];
                if k_lang == lang || lang.starts_with(k_lang) {
                    name = Some(value.to_string());
                }
            }
            "Icon" => icon = Some(value.to_string()),
            "Exec" => exec = Some(value.to_string()),
            _ => {}
        }
    }

    if in_desktop_entry {
        Some(ParsedDesktopEntry {
            desktop_id,
            name,
            icon,
            exec,
        })
    } else {
        None
    }
}

/// 从 Exec= 行提取可执行文件名称
fn extract_exec_name(exec: &Option<String>) -> Option<String> {
    let cmd = exec.as_ref()?;
    let first = cmd.split_whitespace().next()?;
    let name = first.trim_matches(&['"', '\''][..]);
    Some(name.to_string())
}

/// 标准 .desktop 文件搜索路径
fn desktop_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(Path::new(&home).join(".local/share/applications"));
        dirs.push(Path::new(&home).join(".local/share/flatpak/exports/share/applications"));
    }
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs.push(PathBuf::from("/usr/local/share/applications"));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs
}

/// 将图标引用解析为具体文件路径。
///
/// 处理以下情况：
/// - 绝对路径 → 直接使用
/// - 主题图标名 → 搜索 icon theme 目录
/// - 带扩展名的文件名 → 搜索标准图标目录
fn resolve_icon_path(icon: &Option<String>) -> Option<String> {
    let icon = icon.as_ref().filter(|s| !s.is_empty())?;

    let path = Path::new(icon);

    // 已经是存在的绝对路径
    if path.is_absolute() && path.exists() {
        return Some(icon.clone());
    }

    // 提取文件主名（去掉扩展名）
    let icon_name = path.file_stem()?.to_str()?;

    // 搜索所有 icon theme 目录
    let icon_dirs = icon_search_dirs();
    let sizes = ["48x48", "64x64", "32x32", "128x128", "256x256", "scalable"];
    for dir in &icon_dirs {
        for size in &sizes {
            for ext in &["png", "svg", "xpm"] {
                let candidate = dir.join(size).join("apps").join(format!("{icon_name}.{ext}"));
                if candidate.exists() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
        }
        // 直接 apps/ 目录（无大小子目录）
        for ext in &["png", "svg", "xpm"] {
            let candidate = dir.join("apps").join(format!("{icon_name}.{ext}"));
            if candidate.exists() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }

    // 搜索 pixmaps 目录
    let pixmap_dirs: Vec<PathBuf> = {
        let mut d = vec![PathBuf::from("/usr/share/pixmaps")];
        if let Some(home) = std::env::var_os("HOME") {
            d.push(Path::new(&home).join(".local/share/pixmaps"));
        }
        d
    };
    for dir in &pixmap_dirs {
        if !dir.exists() {
            continue;
        }
        for ext in &["png", "svg", "xpm"] {
            let candidate = dir.join(format!("{icon_name}.{ext}"));
            if candidate.exists() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }

    // 未匹配到任何文件，返回图标名本身
    Some(icon_name.to_string())
}

/// 图标主题搜索路径
fn icon_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(Path::new(&home).join(".local/share/icons"));
        dirs.push(Path::new(&home).join(".icons"));
    }
    dirs.push(PathBuf::from("/usr/share/icons"));
    dirs.push(PathBuf::from("/usr/local/share/icons"));
    dirs
}

// ---------------------------------------------------------------
// cache_app_icon
// ---------------------------------------------------------------

pub fn cache_app_icon(icon_ref: &str, cache_dir: &Path) -> Option<String> {
    let icon_path = resolve_icon_to_path(icon_ref)?;
    let path = Path::new(&icon_path);

    if !path.exists() {
        return None;
    }

    // 计算缓存文件名（基于引用字符串的哈希）
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    icon_ref.hash(&mut hasher);
    let hash = hasher.finish();
    let filename = format!("app_icon_{hash:x}.png");
    let output_path = cache_dir.join(&filename);

    if output_path.exists() {
        return Some(output_path.to_string_lossy().into_owned());
    }

    // 确保缓存目录存在
    std::fs::create_dir_all(cache_dir).ok()?;

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "png" => {
            std::fs::copy(path, &output_path).ok()?;
            Some(output_path.to_string_lossy().into_owned())
        }
        "svg" => {
            // rsvg-convert -o output.png input.svg
            if Command::new("rsvg-convert")
                .args(["-o", output_path.to_str()?, path.to_str()?])
                .status()
                .ok()?
                .success()
            {
                Some(output_path.to_string_lossy().into_owned())
            } else {
                None
            }
        }
        "xpm" | "ico" | "bmp" | "gif" | "jpg" | "jpeg" => {
            if Command::new("convert")
                .args([path.to_str()?, output_path.to_str()?])
                .status()
                .ok()?
                .success()
            {
                Some(output_path.to_string_lossy().into_owned())
            } else {
                None
            }
        }
        _ => {
            // 未知格式，尝试 ImageMagick
            if Command::new("convert")
                .args([path.to_str()?, output_path.to_str()?])
                .status()
                .ok()?
                .success()
            {
                Some(output_path.to_string_lossy().into_owned())
            } else {
                None
            }
        }
    }
}

/// 将图标引用解析为实际文件路径。
///
/// 处理链：直接路径 → .desktop 文件解析 → 图标主题搜索
fn resolve_icon_to_path(icon_ref: &str) -> Option<String> {
    // 1) 直接存在
    if Path::new(icon_ref).exists() {
        return Some(icon_ref.to_string());
    }

    // 2) 搜索 desktop 文件中的 Icon= 字段（按 desktop-id 或 .desktop 路径）
    let desktop_id = Path::new(icon_ref).file_stem()?.to_str()?;
    for dir in desktop_search_dirs() {
        let desktop_path = dir.join(format!("{desktop_id}.desktop"));
        if desktop_path.exists() {
            if let Some(parsed) = parse_desktop_file(&desktop_path) {
                if let Some(icon) = parsed.icon {
                    return resolve_icon_to_path(&icon);
                }
            }
        }
    }

    // 3) 当作图标主题名搜索
    resolve_icon_path(&Some(icon_ref.to_string()))
}

// ---------------------------------------------------------------
// Tests
// ---------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // --- HotkeyAdapter ---

    #[test]
    fn hotkey_adapter_should_register_and_unregister() {
        let adapter = LinuxHotkeyAdapter::default();
        adapter
            .register(&HotkeyRegistration {
                action: "test".to_string(),
                accelerator: "Ctrl+Shift+V".to_string(),
            })
            .expect("first registration should succeed");
    }

    #[test]
    fn hotkey_adapter_should_detect_conflicts() {
        let adapter = LinuxHotkeyAdapter::default();
        adapter
            .register(&HotkeyRegistration {
                action: "test1".to_string(),
                accelerator: "Ctrl+Shift+V".to_string(),
            })
            .expect("first registration should succeed");
        let result = adapter.register(&HotkeyRegistration {
            action: "test2".to_string(),
            accelerator: "Ctrl+Shift+V".to_string(),
        });
        assert!(result.is_err(), "duplicate registration should be rejected");
    }

    #[test]
    fn hotkey_adapter_should_unregister_all() {
        let adapter = LinuxHotkeyAdapter::default();
        adapter
            .register(&HotkeyRegistration {
                action: "a".to_string(),
                accelerator: "Ctrl+A".to_string(),
            })
            .expect("first should succeed");
        adapter
            .register(&HotkeyRegistration {
                action: "b".to_string(),
                accelerator: "Ctrl+B".to_string(),
            })
            .expect("second should succeed");
        adapter
            .unregister_all()
            .expect("unregister_all should succeed");
        adapter
            .register(&HotkeyRegistration {
                action: "a".to_string(),
                accelerator: "Ctrl+A".to_string(),
            })
            .expect("re-registration after unregister_all should succeed");
    }

    // --- AppLauncher ---

    #[test]
    fn launcher_should_reject_invalid_path() {
        let launcher = LinuxAppLauncher;
        let result =
            launcher.launch_or_focus(Some("/usr/bin/nonexistent_12345"), None);
        assert!(result.is_err(), "invalid path should be rejected");
    }

    #[test]
    fn launcher_should_reject_empty_target() {
        let launcher = LinuxAppLauncher;
        let result = launcher.launch_or_focus(None, None);
        assert!(result.is_err(), "empty target should be rejected");
    }

    // --- AppMetadataReader ---

    #[test]
    fn metadata_reader_should_handle_empty_input() {
        let reader = LinuxAppMetadataReader;
        let result = reader
            .read_metadata(None, None)
            .expect("metadata read should handle empty input");
        assert!(result.name.is_none());
        assert!(result.icon_path.is_none());
    }

    // --- Constructibility ---

    #[test]
    fn clipboard_adapter_should_be_constructible() {
        let _adapter = LinuxClipboardAdapter;
    }

    #[test]
    fn paste_adapter_should_be_constructible() {
        let _adapter = LinuxPasteAdapter;
    }

    #[test]
    fn url_opener_should_be_constructible() {
        let _adapter = LinuxUrlOpener;
    }
}
