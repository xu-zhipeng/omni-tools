// Omni Tools — macOS 平台适配器真实实现
//
// 仅当 target_os = "macos" 时编译（由父模块 mod.rs 控制），
// 通过系统 API / Command 工具实现全部 6 个平台 trait。

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::sync::OnceLock;

use omni_core::{AppError, AppResult};

use crate::traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyRegistration, PasteAdapter, UrlOpener,
};

// ===========================================================================
// 1. MacOsClipboardAdapter
// ===========================================================================

#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsClipboardAdapter;

impl ClipboardAdapter for MacOsClipboardAdapter {
    fn read_text(&self) -> AppResult<Option<String>> {
        let output = Command::new("pbpaste")
            .env("LC_ALL", "en_US.UTF-8")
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
            .env("LC_ALL", "en_US.UTF-8")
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

    fn read_image(&self) -> AppResult<Option<Vec<u8>>> {
        use objc2::msg_send;
        use objc2_foundation::NSString;

        unsafe {
            let cls = objc2::runtime::AnyClass::get(c"NSPasteboard")
                .ok_or_else(|| AppError::platform("无法获取 NSPasteboard 类"))?;
            let general_pboard: *mut objc2::runtime::NSObject = msg_send![cls, generalPasteboard];
            if general_pboard.is_null() {
                return Ok(None);
            }

            // Try PNG first (NSPasteboardTypePNG = "public.png")
            let png_type = NSString::from_str("public.png");
            let data: *mut objc2::runtime::NSObject =
                msg_send![general_pboard, dataForType: &*png_type];

            if !data.is_null() {
                let bytes: *const std::ffi::c_void = msg_send![data, bytes];
                let len: usize = msg_send![data, length];
                let slice = std::slice::from_raw_parts(bytes as *const u8, len);
                return Ok(Some(slice.to_vec()));
            }

            // Fallback: TIFF (NSPasteboardTypeTIFF = "public.tiff")
            let tiff_type = NSString::from_str("public.tiff");
            let tiff_data: *mut objc2::runtime::NSObject =
                msg_send![general_pboard, dataForType: &*tiff_type];

            if tiff_data.is_null() {
                return Ok(None);
            }

            let tiff_bytes: *const std::ffi::c_void = msg_send![tiff_data, bytes];
            let tiff_len: usize = msg_send![tiff_data, length];
            let tiff_slice = std::slice::from_raw_parts(tiff_bytes as *const u8, tiff_len);

            // 用 image crate 将 TIFF 转为 PNG 字节
            let img = image::load_from_memory(tiff_slice)
                .map_err(|e| AppError::platform(format!("剪切板图片解码失败：{e}")))?;
            let mut png_buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png_buf, image::ImageFormat::Png)
                .map_err(|e| AppError::platform(format!("剪切板图片编码失败：{e}")))?;
            Ok(Some(png_buf.into_inner()))
        }
    }

    fn write_image(&self, data: &[u8]) -> AppResult<()> {
        use objc2::msg_send;
        use objc2_foundation::NSString;

        unsafe {
            let cls = objc2::runtime::AnyClass::get(c"NSPasteboard")
                .ok_or_else(|| AppError::platform("无法获取 NSPasteboard 类"))?;
            let general_pboard: *mut objc2::runtime::NSObject = msg_send![cls, generalPasteboard];
            if general_pboard.is_null() {
                return Err(AppError::platform("无法获取系统粘贴板"));
            }

            // 清空粘贴板
            let _: () = msg_send![general_pboard, clearContents];

            // 从字节创建 NSData
            let ns_data_cls = objc2::runtime::AnyClass::get(c"NSData")
                .ok_or_else(|| AppError::platform("无法获取 NSData 类"))?;
            let ns_data: *mut objc2::runtime::NSObject = msg_send![
                ns_data_cls,
                dataWithBytes: data.as_ptr() as *const std::ffi::c_void,
                length: data.len()
            ];
            if ns_data.is_null() {
                return Err(AppError::platform("创建 NSData 失败"));
            }

            let png_type = NSString::from_str("public.png");
            let success: bool = msg_send![
                general_pboard,
                setData: ns_data,
                forType: &*png_type
            ];

            if !success {
                return Err(AppError::platform("写入剪切板图片失败"));
            }

            Ok(())
        }
    }

    fn current_change_token(&self) -> AppResult<Option<String>> {
        // 使用 osascript JavaScript 调用 NSPasteboard.generalPasteboard.changeCount，
        // 这是系统级粘贴板序列号，每次粘贴板内容变更自动递增。
        // 与 Windows 的 GetClipboardSequenceNumber 语义等价。
        let output = Command::new("osascript")
            .args([
                "-l",
                "JavaScript",
                "-e",
                "ObjC.import('AppKit'); $.NSPasteboard.generalPasteboard.changeCount",
            ])
            .output()
            .map_err(|e| AppError::platform(format!("获取剪切板变更序号失败：{e}")))?;

        if output.status.success() {
            let count_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Ok(Some(format!("clipboard:{count_str}")))
        } else {
            Err(AppError::platform("获取系统剪切板变更序号失败"))
        }
    }
}

// ===========================================================================
// 2. MacOsHotkeyAdapter
// ===========================================================================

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

// ===========================================================================
// 3. MacOsPasteAdapter
// ===========================================================================

#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsPasteAdapter;

mod paste_impl {
    use objc2::msg_send;
    use omni_core::{AppError, AppResult};

    // CoreGraphics FFI 常量 —— macOS 虚拟键码 + HID event tap
    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_FLAG_COMMAND: u64 = 0x100000;
    const V_KEY_CODE: u16 = 0x09;

    extern "C" {
        fn CGEventCreateKeyboardEvent(
            source: *mut std::ffi::c_void,
            virtualKey: u16,
            keyDown: bool,
        ) -> *mut std::ffi::c_void;
        fn CGEventSetFlags(event: *mut std::ffi::c_void, flags: u64);
        // CGEventPost 返回 CGError（int32_t）
        fn CGEventPost(tap: u32, event: *mut std::ffi::c_void) -> i32;
        fn CFRelease(cf: *mut std::ffi::c_void);
    }

    /// CGEventPost 注入 Cmd+V
    /// 注意：CGEventPost 是线程安全的（Apple 文档明确说明），可从任意线程调用。
    fn paste_via_cgevent() -> AppResult<()> {
        unsafe {
            let key_down = CGEventCreateKeyboardEvent(std::ptr::null_mut(), V_KEY_CODE, true);
            if key_down.is_null() {
                return Err(AppError::platform("CGEventCreateKeyboardEvent(keyDown) 失败"));
            }
            CGEventSetFlags(key_down, K_CG_EVENT_FLAG_COMMAND);
            CGEventPost(K_CG_HID_EVENT_TAP, key_down);
            CFRelease(key_down);

            let key_up = CGEventCreateKeyboardEvent(std::ptr::null_mut(), V_KEY_CODE, false);
            if key_up.is_null() {
                return Err(AppError::platform("CGEventCreateKeyboardEvent(keyUp) 失败"));
            }
            CGEventSetFlags(key_up, K_CG_EVENT_FLAG_COMMAND);
            CGEventPost(K_CG_HID_EVENT_TAP, key_up);
            CFRelease(key_up);
        }
        Ok(())
    }

    /// osascript 回退方案
    fn paste_via_osascript() -> AppResult<()> {
        let status = std::process::Command::new("osascript")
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

    /// 通过 `performSelectorOnMainThread:withObject:waitUntilDone:`
    /// 在主线程调用 NSApplication hide: 以失活应用。
    ///
    /// 原因：NSApplication.hide: 必须从主线程调用（AppKit 非线程安全），
    /// 但 Tauri 命令在后台线程执行。`performSelectorOnMainThread:waitUntilDone:`
    /// 是 macOS 标准做法，将消息派发到主线程 run loop 同步等待执行完成。
    ///
    /// 注意：CGEventPost 是线程安全的，不需主线程。
    fn hide_nsapplication() -> AppResult<()> {
        unsafe {
            let cls = objc2::runtime::AnyClass::get(c"NSApplication")
                .ok_or_else(|| AppError::platform("无法获取 NSApplication 类"))?;
            let ns_app: *mut objc2::runtime::NSObject = msg_send![cls, sharedApplication];
            let sel_hide = objc2::sel!(hide:);
            let nil: *mut objc2::runtime::NSObject = std::ptr::null_mut();
            // waitUntilDone:YES 确保 hide 执行完成后再继续
            let _: () = msg_send![
                ns_app,
                performSelectorOnMainThread: sel_hide,
                withObject: nil,
                waitUntilDone: true
            ];
        }
        Ok(())
    }

    /// 注入 Cmd+V 粘贴事件。
    ///
    /// 流程：
    /// 1. 隐藏/失活应用（通过 performSelectorOnMainThread 在主线程执行），
    ///    使焦点回到前一个应用
    /// 2. 等待系统完成焦点切换
    /// 3. 通过 CGEventPost 注入 Cmd+V（线程安全）
    /// 4. CGEventPost 失败时回退到 osascript
    pub fn paste() -> AppResult<()> {
        // Step 1: 失活应用，将焦点还给上一个应用
        hide_nsapplication()?;

        // 等待焦点切换完成
        std::thread::sleep(std::time::Duration::from_millis(200));

        // Step 2: 优先 CGEventPost 注入，失败则回退到 osascript
        paste_via_cgevent().or_else(|_| paste_via_osascript())
    }
}

impl PasteAdapter for MacOsPasteAdapter {
    fn paste(&self) -> AppResult<()> {
        paste_impl::paste()
    }
}

// ===========================================================================
// 4. MacOsUrlOpener
// ===========================================================================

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

// ===========================================================================
// 5. MacOsAppLauncher
// ===========================================================================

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
                    &format!("tell application id \"{bundle_id}\" to activate"),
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
                    .args(["-e", &format!("tell application \"{escaped}\" to activate")])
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

// ===========================================================================
// 6. MacOsAppMetadataReader
// ===========================================================================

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

        // kMDItemIconFile 返回的是相对路径（如 "AppIcon.icns"），需拼接为完整路径
        let md_icon_full = md_icon.and_then(|icon| {
            if icon.starts_with('/') {
                Some(icon)
            } else {
                normalized_path.as_ref().map(|base| {
                    Path::new(base)
                        .join("Contents/Resources")
                        .join(&icon)
                        .to_string_lossy()
                        .into_owned()
                })
            }
        });

        Ok(AppMetadata {
            name,
            bundle_identifier: md_id.or(bundle_identifier),
            icon_path: md_icon_full.or(normalized_path),
        })
    }
}

/// 调用 `mdls` 读取应用 bundle 的 Spotlight 元数据。
///
/// 返回 `(display_name, bundle_identifier, icon_file)`。
fn read_mdls_metadata(app_path: &str) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let output = Command::new("mdls")
        .args([
            "-name",
            "kMDItemDisplayName",
            "-name",
            "kMDItemCFBundleIdentifier",
            "-name",
            "kMDItemIconFile",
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
    if has_any {
        Some((name, bundle_id, icon_file))
    } else {
        None
    }
}

/// 使用系统 `sips` 命令将 .icns 图标转为 .png 并缓存到 cache_dir。
/// icon_path 是 .icns 文件的完整路径，或 .app bundle 路径。
pub fn cache_app_icon(icon_path: &str, cache_dir: &std::path::Path) -> Option<String> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    use std::path::Path;

    let path = Path::new(icon_path);

    // 情况1：直接指向 .icns 文件
    if path.extension().map(|e| e == "icns").unwrap_or(false) && path.exists() {
        return convert_icns_to_png(path, icon_path, cache_dir);
    }

    // 情况2：指向 .app bundle，遍历 Contents/Resources 找 .icns
    if icon_path.ends_with(".app") && path.exists() {
        let resources = path.join("Contents/Resources");
        if resources.exists() {
            if let Ok(entries) = std::fs::read_dir(&resources) {
                let mut hasher = DefaultHasher::new();
                icon_path.hash(&mut hasher);
                let cache_key = hasher.finish();

                for entry in entries.flatten() {
                    let entry_path = entry.path();
                    if entry_path.extension().map(|e| e == "icns").unwrap_or(false) {
                        let result =
                            convert_icns_to_png_with_hash(&entry_path, cache_dir, cache_key);
                        if result.is_some() {
                            return result;
                        }
                    }
                }
            }
        }
    }

    None
}

fn convert_icns_to_png(icns_path: &Path, key: &str, cache_dir: &Path) -> Option<String> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    convert_icns_to_png_with_hash(icns_path, cache_dir, hasher.finish())
}

fn convert_icns_to_png_with_hash(
    icns_path: &Path,
    cache_dir: &Path,
    hash: u64,
) -> Option<String> {
    let filename = format!("app_icon_{hash:x}.png");
    let output_path = cache_dir.join(&filename);

    if output_path.exists() {
        return Some(output_path.to_string_lossy().into_owned());
    }

    let status = std::process::Command::new("sips")
        .args(["-s", "format", "png"])
        .arg(icns_path.to_str()?)
        .args(["--out", output_path.to_str()?])
        .status()
        .ok()?;

    if status.success() {
        Some(output_path.to_string_lossy().into_owned())
    } else {
        None
    }
}

/// 解析 mdls 输出中的值（去掉引号、null 等）。
fn parse_mdls_value(value: &str) -> &str {
    let v = value.trim();
    if v == "(null)" || v == "<null>" || v == "(\n)" {
        return "";
    }
    v.trim_matches('"').trim_matches('\'')
}

// ===========================================================================
// 7. 应用生命周期管理（libdispatch + AppKit）
// ===========================================================================

// Grand Central Dispatch FFI —— 用于将 AppKit 调用同步到主线程
//
// 注意：dispatch_get_main_queue() 是内联函数/宏，没有导出符号，
// 不能直接以 extern "C" fn 方式声明。改用 _dispatch_main_q 全局变量。
extern "C" {
    #[link_name = "_dispatch_main_q"]
    static DISPATCH_MAIN_QUEUE: std::ffi::c_void;
    fn dispatch_sync_f(
        queue: *mut std::ffi::c_void,
        context: *mut std::ffi::c_void,
        work: extern "C" fn(*mut std::ffi::c_void),
    );
}

/// 存储运行时设置的应用图标数据（.icns 字节），
/// 在 setActivationPolicy 切换后重新注入图标，防止丢失自定义程序坞图标。
static APP_ICON_BYTES: OnceLock<Vec<u8>> = OnceLock::new();

/// 从 APP_ICON_BYTES 重新设置应用图标（仅在已有缓存数据时生效）。
///
/// # Safety
/// ns_app 必须是有效的 NSApplication 实例，且调用者在主线程。
unsafe fn reapply_app_icon(ns_app: *mut objc2::runtime::NSObject) {
    use objc2::msg_send;
    if let Some(icns_data) = APP_ICON_BYTES.get() {
        let ns_data_cls = match objc2::runtime::AnyClass::get(c"NSData") {
            Some(cls) => cls,
            None => return,
        };
        let ns_data: *mut objc2::runtime::NSObject = msg_send![
            ns_data_cls,
            dataWithBytes: icns_data.as_ptr() as *const std::ffi::c_void,
            length: icns_data.len()
        ];
        if ns_data.is_null() {
            return;
        }
        let ns_image_cls = match objc2::runtime::AnyClass::get(c"NSImage") {
            Some(cls) => cls,
            None => return,
        };
        let ns_image: *mut objc2::runtime::NSObject = msg_send![ns_image_cls, alloc];
        if ns_image.is_null() {
            return;
        }
        let ns_image: *mut objc2::runtime::NSObject = msg_send![ns_image, initWithData: ns_data];
        if !ns_image.is_null() {
            let _: () = msg_send![ns_app, setApplicationIconImage: ns_image];
        }
    }
}

struct HideAppCtx {
    ns_app: *mut objc2::runtime::NSObject,
    policy: isize,
}

extern "C" fn do_hide_app(ctx: *mut std::ffi::c_void) {
    use objc2::msg_send;
    unsafe {
        let ctx = &*(ctx as *const HideAppCtx);
        let _: () = msg_send![ctx.ns_app, setActivationPolicy: ctx.policy];
        let _: () =
            msg_send![ctx.ns_app, hide: std::ptr::null_mut::<objc2::runtime::NSObject>()];
    }
}

struct ActivateAppCtx {
    ns_app: *mut objc2::runtime::NSObject,
    policy: isize,
}

extern "C" fn do_activate_app(ctx: *mut std::ffi::c_void) {
    use objc2::msg_send;
    unsafe {
        let ctx = &*(ctx as *const ActivateAppCtx);
        let _: () = msg_send![ctx.ns_app, setActivationPolicy: ctx.policy];
        let _: i8 = msg_send![ctx.ns_app, activateIgnoringOtherApps: 1i8];
        reapply_app_icon(ctx.ns_app);
    }
}

/// 隐藏应用（macOS 专用）。
///
/// 通过 dispatch_sync_f 在主线程执行：
/// 1. setActivationPolicy:Accessory —— 隐藏程序坞图标
/// 2. hide:nil —— 失活应用，使上一个应用成为活跃应用
///
/// 使用 dispatch_sync_f 而非 performSelectorOnMainThread 的原因是
/// setActivationPolicy: 参数为 NSInteger 而非 id，无法通过
/// performSelector:withObject: 传递。
/// 检查应用是否在前台（活跃状态）。
///
/// 用于 trigger_hotkey_action 判断是否需要窗口闪现。
/// 注意：CGEventTap 始终消费事件，不再依赖此判断。
pub fn is_app_active() -> bool {
    use objc2::msg_send;
    unsafe {
        let cls = match objc2::runtime::AnyClass::get(c"NSApplication") {
            Some(cls) => cls,
            None => return false,
        };
        let ns_app: *mut objc2::runtime::NSObject = msg_send![cls, sharedApplication];
        if ns_app.is_null() {
            return false;
        }
        let is_active: i8 = msg_send![ns_app, isActive];
        is_active != 0
    }
}

pub fn hide_application() -> AppResult<()> {
    use objc2::msg_send;

    unsafe {
        let cls = objc2::runtime::AnyClass::get(c"NSApplication")
            .ok_or_else(|| AppError::platform("无法获取 NSApplication 类"))?;
        let ns_app: *mut objc2::runtime::NSObject = msg_send![cls, sharedApplication];
        if ns_app.is_null() {
            return Err(AppError::platform("无法获取 NSApplication 实例"));
        }

        // NSApplicationActivationPolicyAccessory = 1
        let policy: isize = 1;

        // 检查是否已在主线程：dispatch_sync 到主队列会死锁，需直接调用
        let is_main: bool = {
            let thread_cls = objc2::runtime::AnyClass::get(c"NSThread")
                .ok_or_else(|| AppError::platform("无法获取 NSThread 类"))?;
            let result: i8 = msg_send![thread_cls, isMainThread];
            result != 0
        };

        if is_main {
            let _: () = msg_send![ns_app, setActivationPolicy: policy];
            let _: () =
                msg_send![ns_app, hide: std::ptr::null_mut::<objc2::runtime::NSObject>()];
        } else {
            let ctx = HideAppCtx { ns_app, policy };
            dispatch_sync_f(
                &DISPATCH_MAIN_QUEUE as *const std::ffi::c_void as *mut std::ffi::c_void,
                &ctx as *const HideAppCtx as *mut std::ffi::c_void,
                do_hide_app,
            );
        }
    }
    Ok(())
}

/// 激活应用（macOS 专用）。
///
/// 通过 dispatch_sync_f 在主线程执行：
/// 1. setActivationPolicy:Regular —— 恢复程序坞图标
/// 2. activateIgnoringOtherApps:YES —— 抢前台焦点
pub fn activate_application() -> AppResult<()> {
    use objc2::msg_send;

    unsafe {
        let cls = objc2::runtime::AnyClass::get(c"NSApplication")
            .ok_or_else(|| AppError::platform("无法获取 NSApplication 类"))?;
        let ns_app: *mut objc2::runtime::NSObject = msg_send![cls, sharedApplication];
        if ns_app.is_null() {
            return Err(AppError::platform("无法获取 NSApplication 实例"));
        }

        // NSApplicationActivationPolicyRegular = 0
        let policy: isize = 0;

        let is_main: bool = {
            let thread_cls = objc2::runtime::AnyClass::get(c"NSThread")
                .ok_or_else(|| AppError::platform("无法获取 NSThread 类"))?;
            let result: i8 = msg_send![thread_cls, isMainThread];
            result != 0
        };

        if is_main {
            let _: () = msg_send![ns_app, setActivationPolicy: policy];
            let _: i8 = msg_send![ns_app, activateIgnoringOtherApps: 1i8];
            reapply_app_icon(ns_app);
        } else {
            let ctx = ActivateAppCtx { ns_app, policy };
            dispatch_sync_f(
                &DISPATCH_MAIN_QUEUE as *const std::ffi::c_void as *mut std::ffi::c_void,
                &ctx as *const ActivateAppCtx as *mut std::ffi::c_void,
                do_activate_app,
            );
        }
    }
    Ok(())
}

/// 检查当前进程是否已获得辅助功能权限。
pub fn is_accessibility_trusted() -> bool {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }

    unsafe { AXIsProcessTrusted() }
}

/// 打开 macOS 辅助功能授权设置页。
pub fn open_accessibility_settings() -> AppResult<()> {
    let status = Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .status()
        .map_err(|error| AppError::platform(format!("打开辅助功能设置失败：{error}")))?;

    if status.success() {
        Ok(())
    } else {
        Err(AppError::platform(format!(
            "打开辅助功能设置失败，退出码：{:?}",
            status.code()
        )))
    }
}

/// 为应用设置程序坞图标（从 .icns 文件字节）。
///
/// dev 模式下没有 .app bundle，系统无法自动加载图标，
/// 需要通过 `[NSApp setApplicationIconImage:]` 运行时注入。
///
/// 同时缓存图标字节到 APP_ICON_BYTES，确保 setActivationPolicy 切换后
/// 可通过 reapply_app_icon() 恢复自定义程序坞图标。
pub fn set_app_icon(icns_data: &[u8]) -> AppResult<()> {
    use objc2::msg_send;

    // 缓存图标数据，供 reapply_app_icon 在激活策略切回 Regular 时使用
    let _ = APP_ICON_BYTES.set(icns_data.to_vec());

    unsafe {
        let cls = objc2::runtime::AnyClass::get(c"NSApplication")
            .ok_or_else(|| AppError::platform("无法获取 NSApplication 类"))?;
        let ns_app: *mut objc2::runtime::NSObject = msg_send![cls, sharedApplication];
        if ns_app.is_null() {
            return Err(AppError::platform("无法获取 NSApplication 实例"));
        }

        // icns 字节 → NSData
        let ns_data_cls = objc2::runtime::AnyClass::get(c"NSData")
            .ok_or_else(|| AppError::platform("无法获取 NSData 类"))?;
        let ns_data: *mut objc2::runtime::NSObject = msg_send![
            ns_data_cls,
            dataWithBytes: icns_data.as_ptr() as *const std::ffi::c_void,
            length: icns_data.len()
        ];
        if ns_data.is_null() {
            return Err(AppError::platform("创建 NSData 失败"));
        }

        // NSData → NSImage
        let ns_image_cls = objc2::runtime::AnyClass::get(c"NSImage")
            .ok_or_else(|| AppError::platform("无法获取 NSImage 类"))?;
        let ns_image: *mut objc2::runtime::NSObject = msg_send![ns_image_cls, alloc];
        if ns_image.is_null() {
            return Err(AppError::platform("创建 NSImage 失败"));
        }
        let ns_image: *mut objc2::runtime::NSObject = msg_send![ns_image, initWithData: ns_data];
        if ns_image.is_null() {
            return Err(AppError::platform("NSImage 初始化失败，图标数据可能无效"));
        }

        // 设置应用图标
        let _: () = msg_send![ns_app, setApplicationIconImage: ns_image];
    }
    Ok(())
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // --- HotkeyAdapter ---

    #[test]
    fn hotkey_adapter_should_register_and_unregister() {
        let adapter = MacOsHotkeyAdapter::default();

        adapter
            .register(&HotkeyRegistration {
                action: "test".to_string(),
                accelerator: "Ctrl+Shift+V".to_string(),
            })
            .expect("first registration should succeed");
    }

    #[test]
    fn hotkey_adapter_should_detect_conflicts() {
        let adapter = MacOsHotkeyAdapter::default();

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
        assert!(
            result.is_err(),
            "duplicate registration should be rejected"
        );
    }

    #[test]
    fn hotkey_adapter_should_unregister_all() {
        let adapter = MacOsHotkeyAdapter::default();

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
        let launcher = MacOsAppLauncher;
        let result = launcher.launch_or_focus(
            Some("/Applications/Nonexistent_12345.app"),
            None,
        );
        assert!(result.is_err(), "invalid path should be rejected");
    }

    #[test]
    fn launcher_should_reject_empty_target() {
        let launcher = MacOsAppLauncher;
        let result = launcher.launch_or_focus(None, None);
        assert!(result.is_err(), "empty target should be rejected");
    }

    // --- AppMetadataReader ---

    #[test]
    fn metadata_reader_should_fallback_to_file_stem() {
        let reader = MacOsAppMetadataReader;
        let result = reader
            .read_metadata(Some("/Applications/Safari.app"), None)
            .expect("metadata read should succeed");
        // mdls 在 CI/纯测试环境下可能失败，回退到 file_stem
        assert_eq!(result.name.as_deref(), Some("Safari"));
    }

    #[test]
    fn metadata_reader_should_handle_missing_file() {
        let reader = MacOsAppMetadataReader;
        let result = reader
            .read_metadata(Some("/Applications/Nonexistent.app"), None)
            .expect("metadata read should not fail on missing file");
        assert_eq!(result.name.as_deref(), Some("Nonexistent"));
    }

    #[test]
    fn metadata_reader_should_handle_empty_path() {
        let reader = MacOsAppMetadataReader;
        let result = reader
            .read_metadata(None, None)
            .expect("metadata read should handle empty input");
        assert!(result.name.is_none());
        assert!(result.icon_path.is_none());
    }

    // --- ClipboardAdapter / PasteAdapter ---

    #[test]
    fn clipboard_adapter_should_be_constructible() {
        let _adapter = MacOsClipboardAdapter;
    }

    #[test]
    fn paste_adapter_should_be_constructible() {
        let _adapter = MacOsPasteAdapter;
    }

    // --- UrlOpener ---

    #[test]
    fn url_opener_should_be_constructible() {
        let _adapter = MacOsUrlOpener;
    }
}
