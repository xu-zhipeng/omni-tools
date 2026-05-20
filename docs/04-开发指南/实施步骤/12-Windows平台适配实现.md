---
title: Windows 平台适配实现
status: active
applies_to: v0.2+
last_reviewed: 2026-05-20
---

# 12 — Windows 平台适配实现

## 1. 目标

在 `crates/omni-platform/src/windows.rs` 中，将 6 个适配器从 Noop 空实现替换为基于 Win32 API 的真实实现，使 Omni Tools 在 Windows 上可完整运行剪切板历史、网页快开、应用启动、全局快捷键等全部功能。

## 2. 前置条件

- 已完成开发步骤 `00` 至 `11`（已归档至 `docs/已归档/`）
- 当前 `crates/omni-platform/src/windows.rs` 为 Noop re-export
- `crates/omni-platform/src/traits.rs` 中的 6 个 trait 定义已完成（无需修改）
- `crates/omni-core/src/errors.rs` 中的错误类型已覆盖平台失败场景

## 3. 新增依赖

编辑 `crates/omni-platform/Cargo.toml`，添加以下依赖：

```toml
[dependencies]
# 原有依赖保持不变
anyhow.workspace = true

# 新增：Microsoft 官方 Windows API 绑定（按需选取 feature 减小体积）
windows = { version = "0.58", features = [
    "Win32_Foundation",
    "Win32_System_DataExchange",
    "Win32_UI_Input_KeyboardAndMouse",
    "Win32_UI_WindowsAndMessaging",
    "Win32_Graphics_Gdi",
    "Win32_Storage_FileSystem",
] }
```

**说明：** `windows` crate 版本使用当前最新稳定版（`0.58` 及以上），并按需选取最小 feature 集以控制编译时间。

## 4. 小步骤拆解

### 4.1 窗口句柄管理（前置基础）

**任务描述：**

全局快捷键（`RegisterHotKey`）和某些剪切板操作需要有效的窗口句柄（`HWND`）。需要一个能够在后台接收 Windows 消息的隐藏窗口。

**实现方案：**

在 `windows.rs` 中创建一个模块级的消息窗口：

```rust
use std::sync::OnceLock;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 获取一个用于接收系统消息的隐藏窗口句柄。
/// 使用 `OnceLock` 实现懒初始化，应用生命周期内只创建一次。
fn message_window() -> HWND {
    static WINDOW: OnceLock<HWND> = OnceLock::new();
    *WINDOW.get_or_init(|| {
        unsafe {
            let hinstance = GetModuleHandleA(None).unwrap_or_default();
            // 注册窗口类
            const CLASS_NAME: &[u8] = b"OmniToolsMessageWindow\0";
            let wc = WNDCLASSA {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(message_window_proc),
                hInstance: hinstance,
                lpszClassName: CLASS_NAME.as_ptr(),
                ..Default::default()
            };
            RegisterClassA(&wc);
            // 创建隐藏窗口
            let hwnd = CreateWindowExA(
                WINDOW_EX_STYLE::default(),
                CLASS_NAME.as_ptr(),
                b"OmniTools\0".as_ptr(),
                WS_OVERLAPPEDWINDOW,
                0, 0, 0, 0,
                None,
                None,
                hinstance,
                None,
            );
            hwnd.unwrap_or_default()
        }
    })
}
```

**验收标准：**
- 模块初始化时能创建隐藏窗口
- 窗口能接收 `WM_HOTKEY` 消息
- 窗口可以接收 `WM_CLIPBOARDUPDATE` 消息（后续增强）

**注意事项：**
- 隐藏窗口必须运行在 STA 线程（Tauri 主线程满足此要求）
- 消息循环由 Tauri 的事件循环提供，隐藏窗口可以接收消息

---

### 4.2 WindowsClipboardAdapter 实现

**任务描述：**

实现 `ClipboardAdapter` trait，使用 Win32 剪切板 API 读写系统剪切板。

**文件位置：** `crates/omni-platform/src/windows.rs`

**实现细节：**

```rust
pub struct WindowsClipboardAdapter;

impl ClipboardAdapter for WindowsClipboardAdapter {
    fn read_text(&self) -> AppResult<Option<String>> {
        unsafe {
            // 打开剪切板（重试机制，应对其他应用占用）
            if !OpenClipboard(Some(message_window())).as_bool() {
                let error = GetLastError();
                return Err(AppError::platform(format!("打开剪切板失败: {error}")));
            }
            // 确保关闭剪切板的 RAII
            let _guard = ClipBoardGuard;

            // 尝试获取 Unicode 文本
            let handle = GetClipboardData(CF_UNICODETEXT).unwrap_or_default();
            if handle.is_invalid() {
                // 回退到 ANSI 文本
                let handle = GetClipboardData(CF_TEXT).unwrap_or_default();
                if handle.is_invalid() {
                    return Ok(None);
                }
                // 处理 ANSI 文本
                let ptr = GlobalLock(handle) as *const u8;
                if ptr.is_null() { return Ok(None); }
                let c_str = std::ffi::CStr::from_ptr(ptr as *const i8);
                let result = c_str.to_string_lossy().into_owned();
                GlobalUnlock(handle);
                return Ok(Some(result));
            }

            // 处理 Unicode 文本
            let ptr = GlobalLock(handle) as *const u16;
            if ptr.is_null() { return Ok(None); }
            let len = (GlobalSize(handle) / 2) as usize;
            let slice = std::slice::from_raw_parts(ptr, len);
            let trimmed = slice.iter()
                .take_while(|&&c| c != 0)
                .copied()
                .collect::<Vec<u16>>();
            let result = String::from_utf16_lossy(&trimmed);
            GlobalUnlock(handle);
            Ok(Some(result))
        }
    }

    fn write_text(&self, text: &str) -> AppResult<()> {
        unsafe {
            if !OpenClipboard(Some(message_window())).as_bool() {
                return Err(AppError::platform("打开剪切板失败"));
            }
            let _guard = ClipBoardGuard;

            // 清空当前剪切板内容
            if !EmptyClipboard().as_bool() {
                return Err(AppError::platform("清空剪切板失败"));
            }

            // 分配全局内存并写入 Unicode 文本
            let utf16: Vec<u16> = text.encode_utf16().collect();
            let buffer_size = (utf16.len() + 1) * 2; // +1 for null terminator
            let handle = GlobalAlloc(GMEM_MOVEABLE, buffer_size);
            if handle.is_invalid() {
                return Err(AppError::platform("分配全局内存失败"));
            }

            let ptr = GlobalLock(handle) as *mut u16;
            if ptr.is_null() {
                GlobalFree(handle);
                return Err(AppError::platform("锁定全局内存失败"));
            }
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
            *ptr.add(utf16.len()) = 0; // null terminate
            GlobalUnlock(handle);

            // 设置到剪切板
            if SetClipboardData(CF_UNICODETEXT, handle).is_err() {
                GlobalFree(handle); // 设置失败时释放内存
                let error = GetLastError();
                return Err(AppError::platform(format!("设置剪切板数据失败: {error}")));
            }
            // 注意：设置成功后，剪切板拥有内存所有权，不需要我们释放
            Ok(())
        }
    }

    fn current_change_token(&self) -> AppResult<Option<String>> {
        unsafe {
            let seq = GetClipboardSequenceNumber();
            Ok(Some(format!("clipboard:{}", seq)))
        }
    }
}

/// RAII guard: 离开作用域时自动关闭剪切板
struct ClipBoardGuard;

impl Drop for ClipBoardGuard {
    fn drop(&mut self) {
        unsafe { CloseClipboard(); }
    }
}
```

**验收标准：**
- 复制文本后 `read_text()` 能正确读取内容
- `write_text()` 写入后系统剪切板更新
- 中英文 Unicode 文本均能正常读写
- `current_change_token()` 在内容变化时返回不同的值
- 其他应用占用剪切板时不崩溃，返回可理解错误

---

### 4.3 WindowsHotkeyAdapter 实现

**任务描述：**

实现 `HotkeyAdapter` trait，使用 Win32 `RegisterHotKey` / `UnregisterHotKey` API 注册全局快捷键。

> **实现说明：** `WindowsHotkeyAdapter` 为应用层快捷键注册表（内存级维护），实际 OS 级注册在独立模块 `hotkey.rs` 中完成。详见第 6 节。

**实现细节：**

```rust
pub struct WindowsHotkeyAdapter {
    registry: Arc<Mutex<HashSet<String>>>,
    next_id: AtomicU32,
}

impl WindowsHotkeyAdapter {
    pub fn new() -> Self {
        Self {
            registry: Arc::new(Mutex::new(HashSet::new())),
            next_id: AtomicU32::new(1),
        }
    }

    /// 将快捷键字符串解析为 Win32 修饰符和虚拟键码
    fn parse_accelerator(accelerator: &str) -> AppResult<(u32, u16)> {
        let parts: Vec<&str> = accelerator.split('+').collect();
        if parts.is_empty() {
            return Err(AppError::validation("accelerator", "无效的快捷键格式"));
        }

        let mut modifiers = 0u32;
        let key_part = parts.last().ok_or_else(|| {
            AppError::validation("accelerator", "快捷键缺少按键")
        })?;

        // 解析修饰符
        for part in &parts[..parts.len() - 1] {
            match *part {
                "Ctrl" | "Control" => modifiers |= MOD_CONTROL.0,
                "Alt" | "Option" => modifiers |= MOD_ALT.0,
                "Shift" => modifiers |= MOD_SHIFT.0,
                "Win" | "Meta" | "Command" => modifiers |= MOD_WIN.0,
                _ => return Err(AppError::validation("accelerator",
                    format!("不支持的修饰键: {part}"))),
            }
        }

        // 解析按键
        let vk = virtual_key_code(key_part)?;

        Ok((modifiers, vk))
    }
}

impl HotkeyAdapter for WindowsHotkeyAdapter {
    fn register(&self, registration: &HotkeyRegistration) -> AppResult<()> {
        let mut registry = self.registry.lock()
            .map_err(|_| AppError::platform("快捷键注册表已损坏"))?;

        if registry.contains(&registration.accelerator) {
            return Err(AppError::hotkey_conflict(format!(
                "快捷键 `{}` 已在当前应用内注册",
                registration.accelerator
            )));
        }

        let (modifiers, vk) = Self::parse_accelerator(&registration.accelerator)?;
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);

        unsafe {
            if !RegisterHotKey(Some(message_window()), id, modifiers, vk).as_bool() {
                let error = GetLastError();
                return Err(AppError::platform(format!(
                    "注册全局快捷键 `{}` 失败: {error}",
                    registration.accelerator
                )));
            }
        }

        registry.insert(registration.accelerator.clone());
        // ... store id mapping
        Ok(())
    }

    fn unregister(&self, accelerator: &str) -> AppResult<()> {
        let mut registry = self.registry.lock()
            .map_err(|_| AppError::platform("快捷键注册表已损坏"))?;

        let (modifiers, vk) = Self::parse_accelerator(accelerator)?;
        // In a real implementation, store the mapping from accelerator to id
        unsafe {
            UnregisterHotKey(Some(message_window()), /* id */ 0);
        }
        registry.remove(accelerator);
        Ok(())
    }

    fn unregister_all(&self) -> AppResult<()> {
        // ... unregister all hotkeys
        let mut registry = self.registry.lock()
            .map_err(|_| AppError::platform("快捷键注册表已损坏"))?;
        registry.clear();
        Ok(())
    }
}

/// 将按键名称映射到虚拟键码
fn virtual_key_code(key: &str) -> AppResult<u16> {
    Ok(match key {
        // 字母键
        "A"..="Z" => key.as_bytes()[0] as u16,
        // 数字键
        "0"..="9" => VK_0.0 + (key.as_bytes()[0] - b'0') as u16,
        // 功能键
        "F1"..="F12" => VK_F1.0 + (key[1..].parse::<u16>().unwrap_or(1) - 1),
        // 特殊键
        "Space" => VK_SPACE.0,
        "Enter" | "Return" => VK_RETURN.0,
        "Tab" => VK_TAB.0,
        "Escape" => VK_ESCAPE.0,
        "Backspace" => VK_BACK.0,
        "Delete" | "Del" => VK_DELETE.0,
        "Insert" => VK_INSERT.0,
        "Home" => VK_HOME.0,
        "End" => VK_END.0,
        "PageUp" => VK_PRIOR.0,
        "PageDown" => VK_NEXT.0,
        "Up" => VK_UP.0,
        "Down" => VK_DOWN.0,
        "Left" => VK_LEFT.0,
        "Right" => VK_RIGHT.0,
        _ => return Err(AppError::validation("accelerator",
            format!("不支持的按键: {key}"))),
    })
}
```

**验收标准：**
- 注册成功的快捷键按下后，消息窗口能收到 `WM_HOTKEY` 消息
- 相同快捷键重复注册返回内部冲突错误
- 快捷键字符串解析正确处理 Ctrl、Alt、Shift、Win 组合
- 注销快捷键后不再触发回调
- 非法快捷键字符串返回格式错误

**与 Tauri 集成：**

`WM_HOTKEY` 消息需要在 Tauri 主窗口的窗口过程中处理。可以通过以下方式将热键事件转发给 Tauri：

```rust
// 在 message_window_proc 中
unsafe extern "system" fn message_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            let hotkey_id = wparam.0;
            // 通过 Tauri 的 AppHandle 触发事件
            // 或者发送一个自定义消息到主窗口
            LRESULT(0)
        }
        _ => DefWindowProcA(hwnd, msg, wparam, lparam),
    }
}
```

---

### 4.4 WindowsPasteAdapter 实现

**任务描述：**

实现 `PasteAdapter` trait，使用 Win32 `SendInput` API 模拟 `Ctrl+V` 粘贴。

**实现细节：**

```rust
pub struct WindowsPasteAdapter;

impl PasteAdapter for WindowsPasteAdapter {
    fn paste(&self) -> AppResult<()> {
        unsafe {
            // 构造 Ctrl 键按下事件
            let ctrl_down = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_CONTROL,
                        dwFlags: KEYBD_EVENT_FLAGS(0), // 按下
                        ..Default::default()
                    },
                },
            };

            // 构造 V 键按下事件
            let v_down = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_V_KEY.0,
                        dwFlags: KEYBD_EVENT_FLAGS(0), // 按下
                        ..Default::default()
                    },
                },
            };

            // 构造 V 键释放事件
            let v_up = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_V_KEY.0,
                        dwFlags: KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            };

            // 构造 Ctrl 键释放事件
            let ctrl_up = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_CONTROL,
                        dwFlags: KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            };

            let inputs = [ctrl_down, v_down, v_up, ctrl_up];
            let sent = SendInput(
                &inputs,
                std::mem::size_of::<INPUT>() as i32,
            );

            if sent == 0 {
                return Err(AppError::permission_denied(
                    "模拟粘贴失败，可能被系统安全策略阻止"
                ));
            }

            // 等待输入处理完成
            std::thread::sleep(std::time::Duration::from_millis(50));
            Ok(())
        }
    }
}
```

**验收标准：**
- 调用后当前焦点窗口收到 `Ctrl+V` 粘贴操作
- 记事本等编辑器能正常粘贴内容
- 安全敏感应用（密码框等）可能失败，返回可理解错误
- 连续多次粘贴调用正常

---

### 4.5 WindowsUrlOpener 实现

**任务描述：**

实现 `UrlOpener` trait，使用 Win32 `ShellExecuteW` 打开系统默认浏览器。

**实现细节：**

```rust
pub struct WindowsUrlOpener;

impl UrlOpener for WindowsUrlOpener {
    fn open_url(&self, url: &str) -> AppResult<()> {
        let url_wide: Vec<u16> = url.encode_utf16().collect();
        let operation: Vec<u16> = "open\0".encode_utf16().collect();
        let verb: Vec<u16> = "open\0".encode_utf16().collect();

        unsafe {
            let result = ShellExecuteW(
                None,
                &PCWSTR::from_raw(operation.as_ptr()),
                &PCWSTR::from_raw(url_wide.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );

            // ShellExecuteW 返回大于 32 的值表示成功
            if result.0 <= 32 {
                return Err(AppError::platform(format!(
                    "打开 URL 失败: {url}"
                )));
            }
        }

        Ok(())
    }
}
```

**验收标准：**
- 合法 URL 在默认浏览器中打开
- `https://` 和 `http://` 均正常工作
- 非法 URL 返回错误但不崩溃

---

### 4.6 WindowsAppLauncher 实现

**任务描述：**

实现 `AppLauncher` trait，支持通过路径启动应用，并尝试查找已运行窗口并切换前台。

**实现细节：**

```rust
pub struct WindowsAppLauncher;

impl AppLauncher for WindowsAppLauncher {
    fn launch_or_focus(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<()> {
        // 优先使用 app_identifier（进程名称）查找现有窗口并聚焦
        if let Some(identifier) = app_identifier
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            if try_focus_window(identifier) {
                return Ok(());
            }
        }

        // 使用 app_path 查找现有窗口并聚焦
        if let Some(path) = app_path.map(str::trim).filter(|v| !v.is_empty()) {
            if !std::path::Path::new(path).exists() {
                return Err(AppError::InvalidAppPath {
                    path: path.to_string(),
                });
            }

            // 尝试通过文件名查找窗口
            if let Some(file_name) = std::path::Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
            {
                if try_focus_window(file_name) {
                    return Ok(());
                }
            }

            // 启动应用
            let path_wide: Vec<u16> = path.encode_utf16().collect();
            let operation: Vec<u16> = "open\0".encode_utf16().collect();

            unsafe {
                let result = ShellExecuteW(
                    None,
                    &PCWSTR::from_raw(operation.as_ptr()),
                    &PCWSTR::from_raw(path_wide.as_ptr()),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );

                if result.0 <= 32 {
                    return Err(AppError::platform(format!(
                        "启动应用失败: {path}"
                    )));
                }
            }

            return Ok(());
        }

        Err(AppError::validation(
            "app_target",
            "应用路径和平台标识不能同时为空",
        ))
    }
}

/// 查找已运行的窗口并切换到前台
fn try_focus_window(name: &str) -> bool {
    unsafe {
        let mut found = false;
        let name_wide: Vec<u16> = name.encode_utf16().collect();

        // EnumWindows 回调
        extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let name_ptr = lparam.0 as *const u16;
                let mut buffer = [0u16; 1024];
                let len = GetWindowTextW(hwnd, &mut buffer);
                if len > 0 {
                    let title = String::from_utf16_lossy(&buffer[..len as usize]);
                    // 检查窗口标题是否包含目标名称
                    // 也可以使用 GetWindowModuleFileNameW 更精确匹配
                    if title.contains(&String::from_utf16_lossy(
                        std::slice::from_raw_parts(name_ptr, 255)
                    )) {
                        SetForegroundWindow(hwnd);
                        *(lparam.0 as *mut bool) = true;
                        return BOOL(0); // 停止枚举
                    }
                }
                BOOL(1) // 继续枚举
            }
        }

        let found_ptr = &mut found as *mut bool;
        EnumWindows(
            Some(enum_proc),
            LPARAM(found_ptr as isize),
        );

        found
    }
}
```

**验收标准：**
- 可执行路径合法时能正常启动应用（如 `C:\Windows\notepad.exe`）
- 应用已运行时能切换到前台
- 路径不存在时返回 `InvalidAppPath` 错误
- 快捷方式 `.lnk` 也能正常启动

---

### 4.7 WindowsAppMetadataReader 实现

**任务描述：**

实现 `AppMetadataReader` trait，从 Windows 可执行文件中读取应用元信息（名称、图标）。

**实现细节：**

```rust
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

        // 从可执行文件读取名称
        let name = normalized_path.as_deref()
            .and_then(|path| {
                let version_info = get_file_version_info(path)?;
                // 优先使用 FileDescription，其次 ProductName
                version_info.get("FileDescription")
                    .or_else(|| version_info.get("ProductName"))
                    .map(|s| s.to_string())
            })
            .or_else(|| {
                // 兜底：从文件名去掉扩展名
                normalized_path.as_deref()
                    .and_then(|p| std::path::Path::new(p).file_stem())
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
            })
            .or_else(|| bundle_identifier.clone());

        // 图标路径：直接返回应用路径，前端负责提取
        let icon_path = normalized_path.clone();

        Ok(AppMetadata {
            name,
            bundle_identifier,
            icon_path,
        })
    }
}

/// 从 PE 文件中读取 VERSIONINFO 资源
fn get_file_version_info(path: &str) -> Option<std::collections::HashMap<String, String>> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    unsafe {
        let path_wide: Vec<u16> = OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // 获取 VERSIONINFO 大小
        let mut handle: u32 = 0;
        let size = GetFileVersionInfoSizeW(
            PCWSTR(path_wide.as_ptr()),
            &mut handle,
        );
        if size == 0 {
            return None;
        }

        // 分配缓冲区并读取数据
        let mut buffer = vec![0u8; size as usize];
        if !GetFileVersionInfoW(
            PCWSTR(path_wide.as_ptr()),
            0,
            size,
            buffer.as_mut_ptr() as *mut std::ffi::c_void,
        ).as_bool() {
            return None;
        }

        // 查询 VerQueryValue
        let mut lang_charset: u32 = 0;
        let mut lang_len: u32 = 0;
        let lang_ptr = &mut lang_charset as *mut u32 as *mut std::ffi::c_void;

        if !VerQueryValueW(
            buffer.as_ptr() as *const std::ffi::c_void,
            &PCWSTR::from_raw("\\VarFileInfo\\Translation\0".encode_utf16().collect::<Vec<_>>().as_ptr()),
            &mut lang_ptr,
            &mut lang_len,
        ).as_bool() || lang_len == 0 {
            return None;
        }

        // 读取 StringFileInfo
        let lang = lang_charset;
        let sub_block = format!("\\StringFileInfo\\{:04X}{:04X}\\", lang & 0xFFFF, (lang >> 16) & 0xFFFF);
        let sub_block_wide: Vec<u16> = sub_block.encode_utf16().collect();

        let translations: [(&str, &str); 4] = [
            ("FileDescription",  "FileDescription\0"),
            ("ProductName",      "ProductName\0"),
            ("CompanyName",      "CompanyName\0"),
            ("FileVersion",      "FileVersion\0"),
        ];

        let mut result = std::collections::HashMap::new();

        for (key, value_path) in &translations {
            let full_path = format!("{}{}", sub_block, value_path);
            let full_path_wide: Vec<u16> = full_path.encode_utf16().collect();

            let mut value_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut value_len: u32 = 0;

            if VerQueryValueW(
                buffer.as_ptr() as *const std::ffi::c_void,
                &PCWSTR::from_raw(full_path_wide.as_ptr()),
                &mut value_ptr,
                &mut value_len,
            ).as_bool() && value_ptr != std::ptr::null_mut() {
                let string_slice = std::slice::from_raw_parts(
                    value_ptr as *const u16,
                    value_len as usize,
                );
                let trimmed: Vec<u16> = string_slice
                    .iter()
                    .take_while(|&&c| c != 0)
                    .copied()
                    .collect();
                let value = String::from_utf16_lossy(&trimmed);
                if !value.is_empty() {
                    result.insert(key.to_string(), value);
                }
            }
        }

        if result.is_empty() { None } else { Some(result) }
    }
}
```

**验收标准：**
- 合法 `.exe` 文件能读取到 `FileDescription` 或 `ProductName`
- VERSIONINFO 缺失时使用文件名作为兜底
- 读取失败不阻塞调用方，返回兜底名称
- 路径无效时返回兜底结果而非错误

---

### 4.8 模块集成与导出

**任务描述：**

将上述所有实现导出为 Windows 平台默认类型，替换当前的 Noop 导出。

**修改 `crates/omni-platform/src/windows.rs`：**

```rust
mod clipboard;
mod hotkey;
mod paste;
mod url_opener;
mod app_launcher;
mod app_metadata;
mod message_window;

pub use clipboard::WindowsClipboardAdapter;
pub use hotkey::WindowsHotkeyAdapter;
pub use paste::WindowsPasteAdapter;
pub use url_opener::WindowsUrlOpener;
pub use app_launcher::WindowsAppLauncher;
pub use app_metadata::WindowsAppMetadataReader;
pub use message_window::message_window;
```

或者保持单个大文件（MVP 推荐，简单直接）：

```rust
// crates/omni-platform/src/windows.rs
// 包含上述 6 个适配器 + 消息窗口 + 辅助函数的完整实现

pub use clipboard_adapter::WindowsClipboardAdapter;
// ... 其他导出

mod clipboard_adapter { /* ... */ }
mod hotkey_adapter { /* ... */ }
// ... 其他模块
```

**推荐方案：** 在 `src/windows/` 目录下创建每个适配器的单独文件，`windows.rs` 做模块声明和导出。

```
crates/omni-platform/src/
  windows/
    mod.rs           ← 模块导出、消息窗口
    clipboard.rs     ← WindowsClipboardAdapter
    hotkey.rs        ← WindowsHotkeyAdapter (+ 快捷键解析)
    paste.rs         ← WindowsPasteAdapter
    url_opener.rs    ← WindowsUrlOpener
    app_launcher.rs  ← WindowsAppLauncher (+ 窗口查找)
    app_metadata.rs  ← WindowsAppMetadataReader (+ VERSIONINFO 解析)
```

### 4.7 全局快捷键监听模块（hotkey.rs）

**文件位置：** `crates/omni-platform/src/windows/hotkey.rs`

**设计说明：**
- `WindowsHotkeyAdapter` 仅维护应用层注册表（内存级），不执行 OS 级注册。
- 实际 OS 级快捷键注册由独立模块 `hotkey::start_hotkey_listener()` 在后台线程完成。

**实现方式：**
- 后台线程在初始化时通过 `RegisterHotKey` 注册所有快捷键（HotKey ID 1-based）。
- 随即进入 `PeekMessageW` 消息循环，等待 `WM_HOTKEY` 消息。
- 收到消息后通过 `mpsc::channel` 将 `HotkeyEvent { action }` 发送给主线程。
- `RegisterHotKey` 与 `PeekMessageW` 必须在同一线程，确保消息正确送达。
- 单个快捷键注册失败不会导致整体崩溃，跳过失败项并记录 warn 日志。
- 启用 `MOD_NOREPEAT` 防止长按重复触发。

**与 Tauri 集成：**
- `main.rs` 的 `setup()` 回调中启动 `hotkey_listener_loop`。
- 从 `AppState` 读取 `HotkeyService` 中已注册的快捷键列表。
- 循环中收到事件时：先将 Tauri 窗口提到前台（unminimize + set_always_on_top + set_focus），再通过 `handle.emit()` 发送 `hotkey-triggered` 事件给前端。
- 前端 `App.tsx` 通过 `listen('hotkey-triggered')` 接收，`payload === 'open_search'` 时设置 `showOverlay = true`。

## 5. 错误处理策略

### 5.1 错误类型映射

| Win32 错误场景 | Rust 错误类型 | 用户提示 |
| --- | --- | --- |
| 剪切板被其他应用占用 | `AppError::platform()` | "剪切板暂时被其他应用占用，请稍后重试" |
| 快捷键已被其他应用注册 | `AppError::platform()` | "快捷键 `{shortcut}` 已被其他应用占用" |
| 应用路径不存在 | `AppError::invalid_app_path()` | "应用路径不存在：{path}" |
| 模拟粘贴被安全软件阻止 | `AppError::permission_denied()` | "自动粘贴被系统安全策略阻止" |
| URL 格式非法 | `AppError::validation()` | "URL 格式无效"（在调用前由 core 层校验） |

### 5.2 错误日志

- 所有平台适配器错误记录 `tracing::warn!` 或 `tracing::error!`
- 非关键操作（如应用元信息读取、图标获取）失败时，记录 warn 级别日志
- 关键操作（剪切板读写、快捷键注册）失败时，记录 error 级别日志
- 日志不应包含剪切板内容等敏感信息

## 6. 测试策略

### 6.1 单元测试

每个适配器添加单元测试：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_parse_valid_hotkey() {
        let (modifiers, vk) = WindowsHotkeyAdapter::parse_accelerator("Ctrl+Shift+V").unwrap();
        assert!(modifiers & MOD_CONTROL.0 != 0);
        assert!(modifiers & MOD_SHIFT.0 != 0);
        assert_eq!(vk, VK_V_KEY.0);
    }

    #[test]
    fn should_reject_invalid_hotkey() {
        assert!(WindowsHotkeyAdapter::parse_accelerator("").is_err());
        assert!(WindowsHotkeyAdapter::parse_accelerator("Invalid+Key").is_err());
    }

    #[test]
    fn should_parse_virtual_key_codes() {
        assert_eq!(virtual_key_code("A").unwrap(), 0x41);
        assert_eq!(virtual_key_code("Space").unwrap(), VK_SPACE.0);
        assert_eq!(virtual_key_code("F1").unwrap(), VK_F1.0);
    }

    // FlashWindow 基础工具函数测试
    // ShellExecuteW URL 打开测试（Mock/限制条件测试 URL 合法性）
}
```

### 6.2 集成测试（Windows 上手动执行）

因 Windows 平台适配器依赖实际系统 API，以下测试需在 Windows 环境中手动验证：

| 测试项 | 验证方法 |
| --- | --- |
| 剪切板读写 | 复制文本 → 应用能读取 → 写入文本 → 系统剪切板更新 |
| 快捷键注册 | 设置快捷键 → 按下触发 → 应用响应 |
| 模拟粘贴 | 复制内容 → 调用粘贴 → 焦点窗口收到粘贴内容 |
| URL 打开 | 调用 open_url → 默认浏览器打开目标页面 |
| 应用启动 | 调用 launch → 应用进程启动 |
| 应用切换 | 打开应用 → 再次调用 launch → 窗口切换到前台 |
| 应用元信息 | 读取 notepad.exe → 返回 "Notepad" |

### 6.3 回归测试

所有现有 Rust 单元测试必须在 Windows 上继续通过：

```bash
cargo test
```

## 7. 风险与注意事项

| 风险 | 影响 | 应对措施 |
| --- | --- | --- |
| winapi 在不同 Windows 版本行为差异 | 功能不稳定 | 基于 Win10+，标记最低系统要求 |
| 杀毒软件拦截 `SendInput` 模拟粘贴 | 自动粘贴不可用 | 返回明确错误，UI 显示引导说明 |
| `RegisterHotKey` 快捷键冲突 | 某些快捷键无法注册 | 提供冲突检测和用户提示 |
| Tauri v2 主窗口消息循环集成 | 快捷键消息无法到达 | 使用隐藏窗口接收消息 |
| `windows` crate 编译时间长 | 开发体验下降 | 精确选取 feature，限制编译范围 |
| UWP 应用启动复杂 | 无法启动部分应用 | MVP 只支持传统 Win32 应用 |

## 8. 验收清单

- [ ] `WindowsClipboardAdapter` 读写剪切板正常
- [ ] `WindowsClipboardAdapter` 变化标记正确反映内容变化
- [ ] `WindowsHotkeyAdapter` 快捷键注册、注销、冲突检测正常
- [ ] `WindowsHotkeyAdapter` 快捷键解析正确处理所有组合
- [ ] `WindowsPasteAdapter` `Ctrl+V` 模拟粘贴正常工作
- [ ] `WindowsPasteAdapter` 安全策略阻止时返回可理解错误
- [ ] `WindowsUrlOpener` 默认浏览器打开 URL 正常
- [ ] `WindowsAppLauncher` 通过路径启动、已运行切换前台正常
- [ ] `WindowsAppLauncher` 路径不存在时返回 `InvalidAppPath`
- [ ] `WindowsAppMetadataReader` 读取 `.exe` 元信息正常
- [ ] `WindowsAppMetadataReader` 读取失败时返回兜底名称
- [ ] 所有单元测试通过
- [ ] `cargo build --release` 编译成功
- [ ] 应用完整功能在 Windows 上可用

## 9. 建议实现顺序

| 步骤 | 适配器 | 周期估计 | 原因 |
| --- | --- | --- | --- |
| 4.1 | 消息窗口 | 0.5天 | 其他适配器的前置依赖 |
| 4.5 | WindowsUrlOpener | 0.3天 | 最简单，快速建立信心 |
| 4.2 | WindowsClipboardAdapter | 1天 | 剪切板核心功能，影响面大 |
| 4.3 | WindowsHotkeyAdapter | 1.5天 | 需要 Tauri 集成，复杂度中等 |
| 4.4 | WindowsPasteAdapter | 0.5天 | 依赖剪切板写入完成 |
| 4.6 | WindowsAppLauncher | 1天 | 窗口查找逻辑较复杂 |
| 4.7 | WindowsAppMetadataReader | 1天 | VERSIONINFO 解析较复杂 |
| 4.8 | 模块集成与测试 | 1天 | 修复编译错误，跑通测试 |

**总计估时：约 6.8 天**

建议按此顺序实施，每个适配器独立可测试，先完成简单的建立信心，再处理复杂度高的。
