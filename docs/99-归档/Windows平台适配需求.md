> **注意**：本文档已移至 `06-平台适配/Windows/适配需求.md`。此文件保留用于追溯。

# Omni Tools — Windows 平台适配需求

## 1. 文档目标

当前项目已完成 macOS 平台的完整适配和全部业务功能开发（剪切板历史、网页快开、应用启动、统一搜索、设置管理）。Windows 平台适配层目前为 **Noop 空实现**，所有平台能力调用均返回错误。

本文档定义在 Windows 上实现完整功能所需的适配工作，以便 Omni Tools 能在 Windows 上正常使用全部功能。

## 2. 当前状态

| 平台 | 适配状态 |
| --- | --- |
| macOS | ✅ 全部 6 个适配器完整实现（剪切板、快捷键、粘贴、URL 打开、应用启动、元信息读取） |
| **Windows** | ❌ **全部 6 个适配器均为 Noop 空桩**，所有功能调用均返回 `"当前平台暂未实现..."` 错误 |
| Linux | ❌ 全部 6 个适配器均为 Noop 空桩（后续阶段处理） |

### 2.1 Windows 当前文件结构

```
crates/omni-platform/src/
  windows.rs        ← 仅 6 行，全部 re-export noop
  noop.rs           ← 所有适配器返回错误
  traits.rs         ← trait 定义（已完成，无需改动）
  macos.rs          ← 完整实现（参考用）
```

### 2.2 受影响的功能

当在 Windows 上运行时，以下功能全部不可用：

| 功能 | 影响 | 原因 |
| --- | --- | --- |
| 剪切板自动记录 | ❌ 完全不可用 | `ClipboardAdapter::read_text()` 返回错误 |
| 从历史复制 | ❌ 完全不可用 | `ClipboardAdapter::write_text()` 返回错误 |
| 自动粘贴 (Ctrl+V) | ❌ 完全不可用 | `PasteAdapter::paste()` 返回错误 |
| 打开网页快开链接 | ❌ 完全不可用 | `UrlOpener::open_url()` 返回错误 |
| 启动/切换应用 | ❌ 完全不可用 | `AppLauncher::launch_or_focus()` 返回错误 |
| 读取应用元信息 | ⚠️ 返回空数据 | `AppMetadataReader::read_metadata()` 返回空结构体 |
| 全局快捷键注册 | ❌ 完全不可用 | `HotkeyAdapter::register()` 返回错误 |
| 应用专属快捷键 | ❌ 完全不可用 | 依赖 `HotkeyAdapter` |
| 设置中的快捷键录制 | ❌ 可录制但无法实际注册 | 录制 UI 工作正常，但注册到系统失败 |
| 数据库存储 | ✅ 正常工作 | 纯 SQLite 操作，与平台无关 |
| 前端 UI | ✅ 正常工作 | React 页面渲染不受平台层影响 |

## 3. 需要实现的 6 个适配器

### 3.1 ClipboardAdapter（剪切板读写）

**trait 定义：**
```rust
pub trait ClipboardAdapter: Send + Sync {
    fn read_text(&self) -> AppResult<Option<String>>;
    fn write_text(&self, text: &str) -> AppResult<()>;
    fn current_change_token(&self) -> AppResult<Option<String>>;
}
```

**需求：**
- 读取系统剪切板文本内容
- 写入文本到系统剪切板
- 提供变化标记（change token）用于去重检测，避免写入后重复记录
- 使用 Win32 `OpenClipboard` / `GetClipboardData` / `SetClipboardData` API
- 处理 `CF_UNICODETEXT` 格式
- 处理多格式回退（`CF_TEXT` 作为兜底）
- 正确处理窗口消息和超时

**参考实现：** macOS 使用 `pbpaste` / `pbcopy` 外部命令；Windows 使用 Win32 API 更高效可靠。

### 3.2 HotkeyAdapter（全局快捷键注册）

**trait 定义：**
```rust
pub trait HotkeyAdapter: Send + Sync {
    fn register(&self, registration: &HotkeyRegistration) -> AppResult<()>;
    fn unregister(&self, accelerator: &str) -> AppResult<()>;
    fn unregister_all(&self) -> AppResult<()>;
}
```

**需求：**
- 使用 Win32 `RegisterHotKey` / `UnregisterHotKey` API
- 解析快捷键字符串（如 `Ctrl+Shift+V`）为 Win32 修饰符 + 虚拟键码
- 维护已注册快捷键的映射表，检测内部冲突
- 支持以下修饰键：`Ctrl`、`Alt`、`Shift`、`Win`
- 支持所有可见字符键和功能键
- 注意：`RegisterHotKey` 是全局钩子，需要处理快捷键冲突（已被其他应用占用）
- 注意：`GDK` 组合键不能超过 3 个修饰符的 Win32 限制
- 提供消息窗口或使用 Tauri 的事件机制将快捷键触发传递到应用逻辑

**注意事项：**
- `RegisterHotKey` 需要一个有效的窗口句柄接收 `WM_HOTKEY` 消息
- 在 Tauri 中，需要获得主窗口句柄或将快捷键事件桥接到 Tauri 的事件系统
- 系统级快捷键冲突（如 `Ctrl+C`）应优雅处理
- 系统级快捷键（打开搜索、剪切板历史、网页快开、应用启动）允许为空或无效值，启动时遇到无效配置应跳过并记录警告而非崩溃；应用专属快捷键仍需强制校验

### 3.3 PasteAdapter（模拟粘贴）

**trait 定义：**
```rust
pub trait PasteAdapter: Send + Sync {
    fn paste(&self) -> AppResult<()>;
}
```

**需求：**
- 模拟 `Ctrl+V` 键盘按键，将当前剪切板内容粘贴到当前焦点窗口
- 使用 Win32 `SendInput` API 模拟按键事件
- 先发送 `VK_CONTROL` 按下，再发送 `V` 键按下，然后释放
- 需要处理按键顺序和延迟，确保目标窗口正确接收
- 注意：某些安全敏感应用（密码框、终端等）可能阻止模拟输入
- 注意：某些杀毒软件可能拦截模拟按键

**参考实现：** macOS 使用 `osascript` 模拟 `Command+V`；Windows 使用 `SendInput` 更直接可靠。

### 3.4 UrlOpener（打开 URL）

**trait 定义：**
```rust
pub trait UrlOpener: Send + Sync {
    fn open_url(&self, url: &str) -> AppResult<()>;
}
```

**需求：**
- 使用系统默认浏览器打开 URL
- 使用 Win32 `ShellExecuteW` API，操作为 `"open"`，文件类型为 URL
- 支持 `https://`、`http://`、`ftp://` 等常见协议
- 不支持 `file://` 或本地文件路径（安全考虑）
- 打开失败时返回可理解错误信息

### 3.5 AppLauncher（启动/切换应用）

**trait 定义：**
```rust
pub trait AppLauncher: Send + Sync {
    fn launch_or_focus(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<()>;
}
```

**需求：**
- 支持通过 `.exe` 完整路径启动应用
- 支持通过快捷方式（`.lnk`）路径启动
- 支持通过进程名称查找并切换到已运行的应用（launch-or-focus）
- 使用 Win32 `ShellExecuteW` API 启动应用
- 使用 Win32 `FindWindow` / `EnumWindows` 查找已运行的窗口并置前
- 使用 `SetForegroundWindow` 将窗口切换到前台
- 路径不存在时返回明确的 `InvalidAppPath` 错误
- 考虑 UWP 应用启动（使用 `shell:AppsFolder` 协议，后续增强）

**参考实现：** macOS 使用 `open -a <path>` 和 `open -b <bundle_id>`；Windows 需要更复杂的进程/窗口查找逻辑。

### 3.6 AppMetadataReader（应用元信息读取）

**trait 定义：**
```rust
pub trait AppMetadataReader: Send + Sync {
    fn read_metadata(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata>;
}
```

**返回结构体：**
```rust
pub struct AppMetadata {
    pub name: Option<String>,
    pub bundle_identifier: Option<String>,
    pub icon_path: Option<String>,
}
```

**需求：**
- 从 `.exe` 文件的 VERSIONINFO 资源中读取应用名称（`FileDescription` 或 `ProductName`）
- 应用路径作为包标识符的替代
- 尝试提取 `.exe` 图标并缓存到本地（从 `RT_GROUP_ICON` / `RT_ICON` 资源中提取）
- 读取失败时使用方案名（`Path::file_stem`）作为兜底名称
- 读取失败不应阻塞应用保存

## 4. 外部依赖选择

### 推荐方案：使用 `windows` crate（Microsoft 官方 Rust Windows API 绑定）

**理由：**
- Microsoft 官方维护，长期可靠
- 安全 Rust 绑定，类型安全
- 支持按需选取 feature 控制编译体积
- 可以覆盖所有 6 个适配器的需要

**需要的 `windows` crate features：**

```toml
windows = { version = "0.58", features = [
    "Win32_Foundation",
    "Win32_System_DataExchange",       # 剪切板：OpenClipboard, GetClipboardData, SetClipboardData
    "Win32_UI_Input_KeyboardAndMouse",  # SendInput 模拟粘贴
    "Win32_UI_WindowsAndMessaging",     # RegisterHotKey, FindWindow, SetForegroundWindow, ShellExecuteW
    "Win32_Graphics_Gdi",              # 图标提取
    "Win32_Storage_FileSystem",        # 文件系统查询
]}  
```

### 备选方案对比

| 适配器 | 推荐方案 | 备选方案 |
| --- | --- | --- |
| ClipboardAdapter | `windows` crate Win32 API | `clipboard-win` crate（更轻量，但功能受限） |
| HotkeyAdapter | `windows` crate `RegisterHotKey` | 无可靠替代（必须使用 Win32 API） |
| PasteAdapter | `windows` crate `SendInput` | `enigo` crate（跨平台，但控制力弱） |
| UrlOpener | `windows` crate `ShellExecuteW` | `open` crate（跨平台，最简单） |
| AppLauncher | `windows` crate `ShellExecuteW` + `EnumWindows` | `open` crate（不支持 launch-or-focus） |
| AppMetadataReader | `windows` crate VERSIONINFO API | 无可靠替代 |

## 5. 不做范围

- Linux 平台适配（后续阶段处理）
- UWP 应用启动支持（后续增强）
- 应用图标提取为 `.ico` 文件的完整缓存（MVP 返回原始路径即可）
- Windows 通知/Toast 集成
- 系统托盘图标的闪烁/动画效果
- 开机自启动配置（后续由 Tauri 配置处理）

## 6. 验收标准

- [ ] 在 Windows 上打开应用能正常启动，不因平台能力报错
- [ ] 复制文本后，剪切板历史能在 1 秒内显示新记录
- [ ] 点击剪切板历史中的复制按钮，内容能写入系统剪切板
- [ ] 开启自动粘贴后，选择历史项能模拟 `Ctrl+V` 粘贴到当前应用
- [ ] 设置快捷键（如 `Ctrl+Shift+V`）后，按下该组合键能触发对应操作
- [ ] 添加快捷链接后，点击打开能用默认浏览器打开 URL
- [ ] 添加应用启动项（如 `notepad.exe`），点击启动或搜索后能打开应用
- [ ] 应用已运行时，再次启动能将其窗口切换到前台
- [ ] 添加应用时读取元信息能获取到应用名称
- [ ] 路径不存在的应用启动时返回明确的错误提示
- [ ] 快捷键冲突时有合理的错误处理
- [ ] 所有测试用例通过
