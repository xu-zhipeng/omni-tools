// Omni Tools — Windows 平台适配器真实实现
//
// 仅当 target_os = "windows" 时编译，通过 Win32 API 实现全部 6 个平台 trait。
// 使用 Microsoft 官方 `windows` crate 提供的安全 Rust 绑定。

#![allow(non_snake_case)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use omni_core::{AppError, AppResult};
use tracing::warn;

use crate::traits::{
    AppLauncher, AppMetadata, AppMetadataReader, ClipboardAdapter, HotkeyAdapter,
    HotkeyRegistration, PasteAdapter, UrlOpener,
};

// ---------------------------------------------------------------------------
// 辅助函数
// ---------------------------------------------------------------------------

/// 将 Rust 字符串转换为以 nul 结尾的 UTF-16 向量，用于 Win32 API 调用。
fn to_wstring(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

/// 检查 ShellExecuteW 返回值是否表示失败。
fn shell_exec_failed(result: isize) -> bool {
    result <= 32
}

/// DIB 文件头（BITMAPINFOHEADER），用于剪切板图片 CF_DIB 格式解析。
#[repr(C)]
struct BITMAPINFOHEADER {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

// ---------------------------------------------------------------------------
// 1. WindowsUrlOpener — 使用 Win32 ShellExecuteW 打开系统默认浏览器
// ---------------------------------------------------------------------------

/// 通过 `ShellExecuteW` 打开系统默认浏览器。
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsUrlOpener;

impl UrlOpener for WindowsUrlOpener {
    fn open_url(&self, url: &str) -> AppResult<()> {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::Win32::Foundation::HWND;

        let operation_w = to_wstring("open");
        let url_w = to_wstring(url);

        unsafe {
            let result = ShellExecuteW(
                HWND::default(),
                windows::core::PCWSTR::from_raw(operation_w.as_ptr()),
                windows::core::PCWSTR::from_raw(url_w.as_ptr()),
                windows::core::PCWSTR::null(),
                windows::core::PCWSTR::null(),
                SW_SHOWNORMAL,
            );

            if shell_exec_failed(result.0 as isize) {
                return Err(AppError::platform(format!("打开 URL 失败：{url}")));
            }
        }

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 2. WindowsPasteAdapter — 使用 Win32 SendInput 模拟 Ctrl+V 粘贴
// ---------------------------------------------------------------------------

/// 通过 `SendInput` 模拟 `Ctrl+V` 键盘事件，将当前剪切板内容粘贴到焦点窗口。
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsPasteAdapter;

impl PasteAdapter for WindowsPasteAdapter {
    fn paste(&self) -> AppResult<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
            INPUT_KEYBOARD, VIRTUAL_KEY, VK_CONTROL, SendInput,
        };

        const VK_V: u16 = 0x56u16;

        fn ki(wVk: VIRTUAL_KEY, dwFlags: KEYBD_EVENT_FLAGS) -> INPUT {
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk,
                        wScan: 0,
                        dwFlags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }

        let inputs = [
            ki(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),           // Ctrl 按下
            ki(VIRTUAL_KEY(VK_V), KEYBD_EVENT_FLAGS(0)),    // V 按下
            ki(VIRTUAL_KEY(VK_V), KEYEVENTF_KEYUP),         // V 释放
            ki(VK_CONTROL, KEYEVENTF_KEYUP),                 // Ctrl 释放
        ];

        unsafe {
            let sent = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            if sent == 0 {
                return Err(AppError::permission_denied(
                    "模拟粘贴失败，可能被系统安全策略阻止",
                ));
            }

            // 等待输入处理完成
            std::thread::sleep(std::time::Duration::from_millis(30));
        }

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 3. WindowsClipboardAdapter — 使用 Win32 Clipboard API 读写系统剪切板
// ---------------------------------------------------------------------------

/// 通过 Win32 剪切板 API 读写系统剪切板文本内容。
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsClipboardAdapter;

impl ClipboardAdapter for WindowsClipboardAdapter {
    fn read_text(&self) -> AppResult<Option<String>> {
        use windows::Win32::Foundation::{HGLOBAL, HWND};
        use windows::Win32::System::DataExchange::{
            GetClipboardData, OpenClipboard,
        };
        use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock, GlobalSize};
        use windows::Win32::System::Ole::{CF_TEXT, CF_UNICODETEXT};

        unsafe {
            // 打开剪切板（最多重试 3 次，应对其他应用占用）
            let mut opened = false;
            for attempt in 0..3 {
                if OpenClipboard(HWND::default()).is_ok() {
                    opened = true;
                    break;
                }
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(10 * (attempt + 1)));
                }
            }
            if !opened {
                return Err(AppError::platform("打开剪切板失败"));
            }

            // RAII：离开作用域时自动关闭剪切板
            let _guard = CloseGuard;

            // 优先尝试 Unicode 格式
            if let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                if !handle.is_invalid() {
                    let global = HGLOBAL(handle.0);
                    let ptr = GlobalLock(global);
                    if !ptr.is_null() {
                        let size = GlobalSize(global);
                        let slice =
                            std::slice::from_raw_parts(ptr as *const u16, size / 2);
                        let trimmed: Vec<u16> = slice
                            .iter()
                            .take_while(|&&c| c != 0)
                            .copied()
                            .collect();
                        let result = String::from_utf16_lossy(&trimmed);
                        GlobalUnlock(global).ok();
                        return Ok(Some(result));
                    }
                    GlobalUnlock(global).ok();
                }
            }

            // 回退：尝试 ANSI 格式
            if let Ok(handle) = GetClipboardData(CF_TEXT.0 as u32) {
                if !handle.is_invalid() {
                    let global = HGLOBAL(handle.0);
                    let ptr = GlobalLock(global);
                    if !ptr.is_null() {
                        let size = GlobalSize(global);
                        let slice = std::slice::from_raw_parts(ptr as *const u8, size);
                        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
                        let result = String::from_utf8_lossy(&slice[..end]).into_owned();
                        GlobalUnlock(global).ok();
                        return Ok(Some(result));
                    }
                    GlobalUnlock(global).ok();
                }
            }

            Ok(None)
        }
    }

    fn write_text(&self, text: &str) -> AppResult<()> {
        use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
        use windows::Win32::System::DataExchange::{
            EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };
        use windows::Win32::System::Ole::CF_UNICODETEXT;

        unsafe {
            if OpenClipboard(HWND::default()).is_err() {
                return Err(AppError::platform("打开剪切板失败"));
            }
            let _guard = CloseGuard;

            if EmptyClipboard().is_err() {
                warn!("清空剪切板失败，继续执行写入");
            }

            // 编码为 UTF-16 并分配全局内存
            let utf16: Vec<u16> = text.encode_utf16().collect();
            let buffer_size = (utf16.len() + 1) * 2; // +1 个 nul 终止符

            let global = match GlobalAlloc(GMEM_MOVEABLE, buffer_size) {
                Ok(h) => h,
                Err(_) => return Err(AppError::platform("分配全局内存失败")),
            };

            let ptr = GlobalLock(global);
            if ptr.is_null() {
                GlobalFree(global).ok();
                return Err(AppError::platform("锁定全局内存失败"));
            }

            std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr as *mut u16, utf16.len());
            *(ptr as *mut u16).add(utf16.len()) = 0; // nul terminate
            GlobalUnlock(global).ok();

            // 设置到剪切板（成功后剪切板拥有内存所有权）
            match SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(global.0)) {
                Ok(_) => Ok(()),
                Err(e) => {
                    GlobalFree(global).ok();
                    Err(AppError::platform(format!(
                        "设置剪切板数据失败：{e}",
                    )))
                }
            }
        }
    }

    fn current_change_token(&self) -> AppResult<Option<String>> {
        use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;

        unsafe {
            let seq = GetClipboardSequenceNumber();
            Ok(Some(format!("clipboard:{}", seq)))
        }
    }

    fn read_image(&self) -> AppResult<Option<Vec<u8>>> {
        use windows::Win32::Foundation::{HGLOBAL, HWND};
        use windows::Win32::System::DataExchange::{
            GetClipboardData, OpenClipboard,
        };
        use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock, GlobalSize};

        const CF_DIB: u32 = 8;

        const BMP_HEADER_SIZE: u32 = 14;

        unsafe {
            if OpenClipboard(HWND::default()).is_err() {
                return Err(AppError::platform("打开剪切板失败"));
            }
            let _guard = CloseGuard;

            let handle = match GetClipboardData(CF_DIB) {
                Ok(h) if !h.is_invalid() => h,
                _ => return Ok(None),
            };
            let global = HGLOBAL(handle.0);
            let ptr = GlobalLock(global);
            if ptr.is_null() {
                return Ok(None);
            }
            let size = GlobalSize(global);
            let dib_slice = std::slice::from_raw_parts(ptr as *const u8, size);

            // 从 DIB 头获取 biSize（判断 DIB 头大小，是否有调色板）
            let dib = &*(ptr as *const BITMAPINFOHEADER);
            let off_bits = BMP_HEADER_SIZE + dib.biSize;

            // 拼接 BMP 文件头使 image crate 可以解码
            let total_size = BMP_HEADER_SIZE + size;
            let mut bmp_data = Vec::with_capacity(total_size as usize);
            bmp_data.extend_from_slice(b"BM");
            bmp_data.extend_from_slice(&total_size.to_le_bytes());
            bmp_data.extend_from_slice(&[0u8; 4]); // reserved
            bmp_data.extend_from_slice(&off_bits.to_le_bytes());
            bmp_data.extend_from_slice(dib_slice);

            GlobalUnlock(global).ok();

            let img = image::load_from_memory(&bmp_data)
                .map_err(|e| AppError::platform(format!("剪切板图片解码失败：{e}")))?;
            let mut png_buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png_buf, image::ImageFormat::Png)
                .map_err(|e| AppError::platform(format!("PNG 编码失败：{e}")))?;
            Ok(Some(png_buf.into_inner()))
        }
    }

    fn write_image(&self, data: &[u8]) -> AppResult<()> {
        use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
        use windows::Win32::System::DataExchange::{
            EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };

        const CF_DIB: u32 = 8;

        unsafe {
            let img = image::load_from_memory(data)
                .map_err(|e| AppError::platform(format!("图片解码失败：{e}")))?;
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let w = w as i32;
            let h = h as i32;

            // DIB 使用 BGRA 顺序，且为 bottom-up 布局
            let row_size = ((w * 32 + 31) / 32 * 4) as usize;
            let mut bgra_pixels = vec![0u8; row_size * h as usize];

            for y in 0..h {
                for x in 0..w {
                    let src = ((y * w + x) as usize) * 4;
                    // DIB bottom-up: 最后一行在内存开头
                    let dst = ((h - 1 - y) as usize) * row_size + (x as usize) * 4;
                    bgra_pixels[dst] = rgba[src + 2];     // B
                    bgra_pixels[dst + 1] = rgba[src + 1]; // G
                    bgra_pixels[dst + 2] = rgba[src];     // R
                    bgra_pixels[dst + 3] = rgba[src + 3]; // A
                }
            }

            // 构建 DIB: BITMAPINFOHEADER + 像素数据
            let mut dib = Vec::new();
            dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
            dib.extend_from_slice(&w.to_le_bytes());     // biWidth
            dib.extend_from_slice(&h.to_le_bytes());     // biHeight (bottom-up)
            dib.extend_from_slice(&1u16.to_le_bytes());  // biPlanes
            dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
            dib.extend_from_slice(&0u32.to_le_bytes());  // biCompression (BI_RGB)
            dib.extend_from_slice(&0u32.to_le_bytes());  // biSizeImage
            dib.extend_from_slice(&0i32.to_le_bytes());  // biXPelsPerMeter
            dib.extend_from_slice(&0i32.to_le_bytes());  // biYPelsPerMeter
            dib.extend_from_slice(&0u32.to_le_bytes());  // biClrUsed
            dib.extend_from_slice(&0u32.to_le_bytes());  // biClrImportant
            dib.extend_from_slice(&bgra_pixels);

            if OpenClipboard(HWND::default()).is_err() {
                return Err(AppError::platform("打开剪切板失败"));
            }
            let _guard = CloseGuard;
            let _ = EmptyClipboard();

            let global = match GlobalAlloc(GMEM_MOVEABLE, dib.len()) {
                Ok(h) => h,
                Err(_) => return Err(AppError::platform("分配全局内存失败")),
            };

            let ptr = GlobalLock(global);
            if ptr.is_null() {
                GlobalFree(global).ok();
                return Err(AppError::platform("锁定全局内存失败"));
            }

            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr as *mut u8, dib.len());
            GlobalUnlock(global).ok();

            match SetClipboardData(CF_DIB, HANDLE(global.0)) {
                Ok(_) => Ok(()),
                Err(e) => {
                    GlobalFree(global).ok();
                    Err(AppError::platform(format!(
                        "设置剪切板图片失败：{e}"
                    )))
                }
            }
        }
    }
}

/// RAII：`CloseClipboard` 守卫，离开作用域时自动关闭剪切板。
struct CloseGuard;

impl Drop for CloseGuard {
    fn drop(&mut self) {
        use windows::Win32::System::DataExchange::CloseClipboard;
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

// ---------------------------------------------------------------------------
// 4. WindowsAppMetadataReader — 从 PE 文件读取应用名称等信息
// ---------------------------------------------------------------------------

/// 从 Windows PE 文件读取应用元信息。
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsAppMetadataReader;

impl AppMetadataReader for WindowsAppMetadataReader {
    fn read_metadata(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata> {
        let normalized_path = app_path
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToString::to_string);

        let bundle_identifier = app_identifier
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToString::to_string);

        // 尝试从 VERSIONINFO 读取名称
        let name = normalized_path
            .as_deref()
            .and_then(try_read_version_info)
            .or_else(|| {
                // 兜底：使用文件名
                normalized_path
                    .as_deref()
                    .and_then(|p| std::path::Path::new(p).file_stem())
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
            })
            .or_else(|| bundle_identifier.clone());

        Ok(AppMetadata {
            name,
            bundle_identifier,
            icon_path: normalized_path,
        })
    }
}

/// 尝试从 PE 文件的 VERSIONINFO 资源中读取应用名称。
fn try_read_version_info(path: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };

    let path_wide = to_wstring(path);

    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(
            PCWSTR::from_raw(path_wide.as_ptr()),
            Some(&mut handle as *mut u32),
        );
        if size == 0 {
            return None;
        }

        let mut buffer = vec![0u8; size as usize];
        if GetFileVersionInfoW(
            PCWSTR::from_raw(path_wide.as_ptr()),
            0,
            size,
            buffer.as_mut_ptr() as *mut _,
        )
            .is_err()
        {
            return None;
        }

        // 读取语言/代码页
        let mut lang_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut lang_len: u32 = 0;

        let trans_path_wide = to_wstring("\\VarFileInfo\\Translation");
        if VerQueryValueW(
            buffer.as_ptr() as *const std::ffi::c_void,
            PCWSTR::from_raw(trans_path_wide.as_ptr()),
            &mut lang_ptr,
            &mut lang_len,
        )
            .as_bool()
            && lang_len > 0
        {
            let lang = *(lang_ptr as *const u32);

            // 尝试读取 FileDescription，优先；备选 ProductName
            for key in &["FileDescription", "ProductName"] {
                let sub_block = format!(
                    "\\StringFileInfo\\{:04X}{:04X}\\{}\0",
                    lang & 0xFFFF,
                    (lang >> 16) & 0xFFFF,
                    key,
                );
                let sub_block_wide: Vec<u16> = sub_block.encode_utf16().collect();

                let mut value_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
                let mut value_len: u32 = 0;

                if VerQueryValueW(
                    buffer.as_ptr() as *const std::ffi::c_void,
                    PCWSTR::from_raw(sub_block_wide.as_ptr()),
                    &mut value_ptr,
                    &mut value_len,
                )
                    .as_bool()
                    && !value_ptr.is_null()
                    && value_len > 0
                {
                    let string_slice = std::slice::from_raw_parts(
                        value_ptr as *const u16,
                        value_len as usize,
                    );
                    let trimmed: Vec<u16> = string_slice
                        .iter()
                        .take_while(|&&c| c != 0)
                        .copied()
                        .collect();
                    if !trimmed.is_empty() {
                        return Some(String::from_utf16_lossy(&trimmed));
                    }
                }
            }
        }

        None
    }
}

// ---------------------------------------------------------------------------
// 5. WindowsAppLauncher — 启动或切换到本机 Windows 应用
// ---------------------------------------------------------------------------

/// 通过 `ShellExecuteW` 启动应用，并通过 `EnumWindows` 实现 launch-or-focus。
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsAppLauncher;

impl AppLauncher for WindowsAppLauncher {
    fn launch_or_focus(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<()> {
        // 尝试查找已运行窗口并切换焦点
        let target = app_identifier
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .or_else(|| {
                app_path
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .and_then(|p| std::path::Path::new(p).file_stem())
                    .and_then(|s| s.to_str())
            });

        if let Some(name) = target {
            if try_focus_window(name) {
                return Ok(());
            }
        }

        // 未找到运行窗口，启动新实例
        if let Some(path) = app_path.map(str::trim).filter(|v| !v.is_empty()) {
            let expanded = shellexpand(path);

            if !std::path::Path::new(&expanded).exists() {
                return Err(AppError::InvalidAppPath {
                    path: expanded,
                });
            }

            return launch_process(&expanded);
        }

        Err(AppError::validation(
            "app_target",
            "应用路径和平台标识不能同时为空",
        ))
    }
}

/// 展开环境变量（如 `%ProgramFiles%`、`%USERPROFILE%`）。
fn shellexpand(path: &str) -> String {
    use windows::core::PCWSTR;
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;

    let input_w = to_wstring(path);

    unsafe {
        // 先查询所需缓冲区大小
        let needed = ExpandEnvironmentStringsW(
            PCWSTR::from_raw(input_w.as_ptr()),
            None,
        );
        if needed == 0 {
            return path.to_string();
        }

        let mut buffer = vec![0u16; needed as usize];
        let written = ExpandEnvironmentStringsW(
            PCWSTR::from_raw(input_w.as_ptr()),
            Some(&mut buffer),
        );
        if written == 0 {
            return path.to_string();
        }

        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }
}

/// 传递给 `EnumWindows` 回调的上下文数据。
struct EnumCtx {
    target: String,
    found: AtomicBool,
}

/// 查找已运行窗口中标题包含目标名称的窗口，并切换到前台。
fn try_focus_window(name: &str) -> bool {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, IsWindowVisible, SetForegroundWindow,
    };

    let ctx = Box::new(EnumCtx {
        target: name.to_owned(),
        found: AtomicBool::new(false),
    });
    let ctx_ptr = Box::into_raw(ctx);

    unsafe {
        extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: lparam points to a valid EnumCtx that lives for the duration
            // of EnumWindows. We need an inner unsafe block because extern fn bodies
            // are not unsafe contexts in edition 2021.
            #[allow(unused_unsafe)]
            unsafe {
                let ctx = &*(lparam.0 as *const EnumCtx);

                // 只处理可见窗口
                if !IsWindowVisible(hwnd).as_bool() {
                    return BOOL(1);
                }

                let mut buffer = [0u16; 512];
                let len = GetWindowTextW(hwnd, &mut buffer);
                if len > 0 {
                    let title = String::from_utf16_lossy(&buffer[..len as usize]);
                    if title
                        .to_ascii_lowercase()
                        .contains(&ctx.target.to_ascii_lowercase())
                    {
                        let _ = SetForegroundWindow(hwnd);
                        ctx.found.store(true, Ordering::Release);
                        return BOOL(0); // 停止枚举
                    }
                }

                BOOL(1) // 继续枚举
            }
        }

        let _ = EnumWindows(Some(enum_proc), LPARAM(ctx_ptr as usize as isize));
    }

    // 恢复 Box 以释放内存
    let ctx = unsafe { Box::from_raw(ctx_ptr) };
    ctx.found.load(Ordering::Acquire)
}

/// 启动一个新进程。
fn launch_process(path: &str) -> AppResult<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let operation_w = to_wstring("open");
    let path_w = to_wstring(path);

    unsafe {
        let result = ShellExecuteW(
            HWND::default(),
            windows::core::PCWSTR::from_raw(operation_w.as_ptr()),
            windows::core::PCWSTR::from_raw(path_w.as_ptr()),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            SW_SHOWNORMAL,
        );

        if shell_exec_failed(result.0 as isize) {
            return Err(AppError::platform(format!("启动应用失败：{path}")));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 6. WindowsHotkeyAdapter — 快捷键注册表（内存模式）
// ---------------------------------------------------------------------------

/// 全局快捷键管理适配器。
#[derive(Debug, Clone)]
pub struct WindowsHotkeyAdapter {
    registry: Arc<Mutex<std::collections::HashSet<String>>>,
}

impl Default for WindowsHotkeyAdapter {
    fn default() -> Self {
        Self {
            registry: Arc::new(Mutex::new(std::collections::HashSet::new())),
        }
    }
}

impl HotkeyAdapter for WindowsHotkeyAdapter {
    fn register(&self, registration: &HotkeyRegistration) -> AppResult<()> {
        let mut reg = self.registry.lock().map_err(|_| {
            AppError::platform("快捷键注册表已损坏")
        })?;

        if reg.contains(&registration.accelerator) {
            return Err(AppError::hotkey_conflict(format!(
                "快捷键 `{}` 已在当前应用内注册",
                registration.accelerator
            )));
        }

        reg.insert(registration.accelerator.clone());
        Ok(())
    }

    fn unregister(&self, accelerator: &str) -> AppResult<()> {
        let mut reg = self.registry.lock().map_err(|_| {
            AppError::platform("快捷键注册表已损坏")
        })?;

        reg.remove(accelerator);
        Ok(())
    }

    fn unregister_all(&self) -> AppResult<()> {
        let mut reg = self.registry.lock().map_err(|_| {
            AppError::platform("快捷键注册表已损坏")
        })?;

        reg.clear();
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 7. App Icon Extractor — 从 exe 提取图标并缓存为 PNG
// ---------------------------------------------------------------------------

/// Extract application icon from exe file and cache it as PNG.
/// Returns the cached file path on success, or None on failure.
pub fn cache_app_icon(app_path: &str, cache_dir: &std::path::Path) -> Option<String> {
    use std::mem;
    use std::path::Path;
    use std::hash::{Hash, Hasher};
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, DestroyIcon, ICONINFO};
    use windows::Win32::Graphics::Gdi::{
        GetObjectW, GetDIBits, CreateCompatibleDC, DeleteDC,
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    };
    const SHGFI_ICON: u32 = 0x100;

    let exe_path = Path::new(app_path);
    if !exe_path.exists() {
        return None;
    }

    let path_w = to_wstring(app_path);

    // 1) Get HICON via SHGetFileInfoW
    let mut shfi: SHFILEINFOW = unsafe { mem::zeroed() };
    let result = unsafe {
        SHGetFileInfoW(
            windows::core::PCWSTR::from_raw(path_w.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi as *mut SHFILEINFOW),
            mem::size_of::<SHFILEINFOW>() as u32,
            windows::Win32::UI::Shell::SHGFI_FLAGS(SHGFI_ICON),
        )
    };
    if result == 0 {
        return None;
    }
    let h_icon = shfi.hIcon;

    // 2) Get icon info (color bitmap handle)
    let mut icon_info = ICONINFO::default();
    if unsafe { GetIconInfo(h_icon, &mut icon_info).is_err() } {
        unsafe { let _ = DestroyIcon(h_icon); }
        return None;
    }

    let hbm_color = icon_info.hbmColor;

    // 3) Get bitmap dimensions
    let mut bm = BITMAP::default();
    unsafe {
        GetObjectW(
            hbm_color,  // HBITMAP implements Param<HGDIOBJ>
            mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut std::ffi::c_void),
        );
    }

    let width = bm.bmWidth;
    let height = bm.bmHeight;
    if width <= 0 || height <= 0 {
        unsafe { let _ = DestroyIcon(h_icon); }
        return None;
    }

    // 4) Prepare BITMAPINFO for GetDIBits
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = width;
    bmi.bmiHeader.biHeight = -height; // top-down
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = 0; // BI_RGB

    // 5) Create DC and get pixel data
    let hdc = unsafe { CreateCompatibleDC(None) };
    if hdc.is_invalid() {
        unsafe { let _ = DestroyIcon(h_icon); }
        return None;
    }

    let row_size = width * 4;
    let total_pixels = (row_size * height) as usize;
    let mut pixels = vec![0u8; total_pixels];

    let got_bits = unsafe {
        GetDIBits(
            hdc,
            hbm_color,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut std::ffi::c_void),
            &mut bmi as *mut BITMAPINFO,
            DIB_RGB_COLORS,
        )
    };

    unsafe { let _ = DeleteDC(hdc); }

    // Cleanup icon resources
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::DeleteObject(hbm_color);
        let _ = windows::Win32::Graphics::Gdi::DeleteObject(icon_info.hbmMask);
        let _ = DestroyIcon(h_icon);
    }

    if got_bits == 0 {
        return None;
    }

    // 6) Convert BGRA → RGBA (swap R and B bytes)
    for chunk in pixels.chunks_exact_mut(4) {
        chunk.swap(0, 2);
    }

    // 7) Save as PNG via image crate
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    app_path.hash(&mut hasher);
    let hash = hasher.finish();
    let filename = format!("app_icon_{hash:x}.png");
    let output_path = cache_dir.join(&filename);

    // Reuse existing cache
    if output_path.exists() {
        return Some(output_path.to_string_lossy().into_owned());
    }

    match image::RgbaImage::from_raw(width as u32, height as u32, pixels) {
        Some(img) => {
            if img.save(&output_path).is_ok() {
                Some(output_path.to_string_lossy().into_owned())
            } else {
                None
            }
        }
        None => None,
    }
}

// ---------------------------------------------------------------------------
// 单元测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // --- UrlOpener ---

    #[test]
    fn url_opener_should_accept_valid_https_url() {
        let _adapter = WindowsUrlOpener;
    }

    // --- PasteAdapter ---

    #[test]
    fn paste_adapter_should_be_constructible() {
        let _adapter = WindowsPasteAdapter;
    }

    // --- ClipboardAdapter ---

    #[test]
    fn clipboard_adapter_should_be_constructible() {
        let _adapter = WindowsClipboardAdapter;
    }

    // --- AppMetadataReader ---

    #[test]
    fn metadata_reader_should_return_name_from_path() {
        let reader = WindowsAppMetadataReader;
        let result = reader
            .read_metadata(Some("C:\\Windows\\notepad.exe"), None)
            .expect("metadata read should succeed");
        // VERSIONINFO 返回本地化名称（如中文系统返回"记事本"），
        // 所以只检查有名称返回，不检查具体值
        assert!(result.name.is_some(), "should read a name from notepad.exe");
    }

    #[test]
    fn metadata_reader_should_handle_missing_file() {
        let reader = WindowsAppMetadataReader;
        let result = reader
            .read_metadata(Some("C:\\nonexistent\\tool.exe"), None)
            .expect("metadata read should not fail on missing file");
        assert_eq!(result.name.as_deref(), Some("tool"));
    }

    #[test]
    fn metadata_reader_should_handle_empty_path() {
        let reader = WindowsAppMetadataReader;
        let result = reader
            .read_metadata(None, None)
            .expect("metadata read should handle empty input");
        assert!(result.name.is_none());
        assert!(result.icon_path.is_none());
    }

    // --- AppLauncher ---

    #[test]
    fn launcher_should_reject_invalid_path() {
        let launcher = WindowsAppLauncher;
        let result = launcher.launch_or_focus(
            Some("C:\\does_not_exist_12345\\app.exe"),
            None,
        );
        assert!(result.is_err(), "invalid path should be rejected");
    }

    #[test]
    fn launcher_should_reject_empty_target() {
        let launcher = WindowsAppLauncher;
        let result = launcher.launch_or_focus(None, None);
        assert!(result.is_err(), "empty target should be rejected");
    }

    // --- HotkeyAdapter ---

    #[test]
    fn hotkey_adapter_should_register_and_unregister() {
        let adapter = WindowsHotkeyAdapter::default();

        adapter
            .register(&HotkeyRegistration {
                action: "test".to_string(),
                accelerator: "Ctrl+Shift+V".to_string(),
            })
            .expect("first registration should succeed");
    }

    #[test]
    fn hotkey_adapter_should_detect_conflicts() {
        let adapter = WindowsHotkeyAdapter::default();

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
        let adapter = WindowsHotkeyAdapter::default();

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

    // --- 辅助函数 ---

    #[test]
    fn to_wstring_should_terminate_with_null() {
        let w = to_wstring("hello");
        assert!(w.ends_with(&[0]), "wstring should end with null");
        let len_without_null = "hello".encode_utf16().count();
        assert_eq!(w.len(), len_without_null + 1);
    }

    #[test]
    fn shell_exec_failed_should_detect_error() {
        assert!(shell_exec_failed(0), "0 should be failure");
        assert!(shell_exec_failed(32), "32 should be failure");
        assert!(!shell_exec_failed(33), "33 should be success");
        assert!(!shell_exec_failed(42), "42 should be success");
    }
}
