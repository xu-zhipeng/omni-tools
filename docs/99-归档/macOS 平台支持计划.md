> **注意**：本文档已移至 `06-平台适配/macOS/适配计划.md`。此文件保留用于追溯。

# macOS 平台支持计划

## 当前状态总览

| 适配器 | 状态 | 说明 |
|--------|------|------|
| ClipboardAdapter (读取) | ✅ 可用 | 通过 `pbpaste` 实现，每次调用生成进程 |
| ClipboardAdapter (写入) | ✅ 可用 | 通过 `pbcopy` 实现，每次调用生成进程 |
| ClipboardAdapter (变化检测) | ⚠️ 存根 | 读取全文后做哈希，性能差；应使用 NSPasteboard changeCount |
| PasteAdapter | ⚠️ 可用但脆弱 | 通过 `osascript` 模拟 Command+V，需辅助功能权限 |
| UrlOpener | ✅ 可用 | 通过 `open` 命令 |
| AppLauncher | ⚠️ 部分缺失 | 能通过 `open -a/-b` 启动，但**无法聚焦已有窗口** |
| AppMetadataReader | ❌ 存根 | 仅提取文件名，未解析 Info.plist 或 Launch Services |
| HotkeyAdapter | ❌ 存根 | register 仅在内存中记录，**不做 OS 级注册** |
| start_hotkey_listener | ❌ 完全不可用 | 空线程轮询 stop 标志，**永不发送事件** |
| platform_ready() | ❌ 误导 | 始终返回 true，隐藏了存根实现 |

## 阻塞性问题（必须修复，否则 macOS 不可用）

### 1. 全局快捷键完全不可用

**影响**: 应用的核心交互方式——全局快捷键唤出搜索——在 macOS 上完全无效。

**根因**: `macos.rs` 中的 `start_hotkey_listener` 是一个空线程，创建 channel 后永不发送事件。`MacOsHotkeyAdapter::register` 只做内存记录，不注册 OS 级热键。

**方案**: 
- 引入 `core-graphics` + `objc2` crate，通过 `CGEventTapCreate` 监听全局键盘事件
- 或通过 Carbon FFI 使用 `RegisterEventHotKey` API（已废弃但仍可用）
- `MacOsHotkeyAdapter::register` 存储注册信息供事件过滤器使用
- 解析快捷键字符串为 macOS 键码 + 修饰键掩码

### 2. 应用启动无法聚焦已有窗口

**影响**: 「应用启动」功能只能打开应用，不能把已运行的应用前置，与用户预期不符。

**根因**: `MacOsAppLauncher::launch_or_focus` 只有启动逻辑，没有聚焦逻辑。

**方案**:
- 通过 `osascript` 按 bundle identifier 查找并激活运行中的应用：
  ```
  tell application "System Events"
      set frontApp to first application process whose bundle identifier is "com.apple.Safari"
      set frontmost of frontApp to true
  end tell
  ```
- 启动时先尝试聚焦，聚焦失败再执行 `open -b/-a`

## 高优先级问题

### 3. 应用元数据读取缺失

**影响**: 添加应用快捷键时显示「未知」名称，用户体验差。

**根因**: `MacOsAppMetadataReader::read_metadata` 只从路径提取文件名。

**方案**:
- 使用 `mdls` 命令读取应用的 `kMDItemCFBundleIdentifier`、`kMDItemDisplayName`
- 或解析 `.app/Contents/Info.plist` 的 `CFBundleDisplayName`、`CFBundleIdentifier`

### 4. 剪贴板变化检测性能差

**影响**: 每 500ms 轮询触发一次 `pbpaste` 进程 + 全文哈希，大内容时 CPU 开销大。

**方案**:
- 通过 `osascript` 查询 `clipboard info` 获取变化计数，避免读取全文
- 或使用 Swift/ObjC 桥接调用 `NSPasteboard.changeCount`

## 中优先级

### 5. 粘贴适配器改用原生 API

**影响**: 当前 osascript 方式需辅助功能权限且延迟较高。

**方案**:
- 使用 `CGEventPost` (core-graphics) 模拟 Command+V
- 或使用 Accessibility API 的 `AXUIElementPerformAction`

### 6. platform_ready() 返回真实状态

**影响**: 启动日志显示平台就绪，实际功能不可用。

**方案**: 检查关键组件是否真正可用，返回准确状态。

## 实现路线图

```
Phase 1 (阻塞 → 功能可用)
  ├── 添加 macOS 原生依赖 (objc2, core-graphics, core-foundation)
  ├── 实现全局快捷键监听器 (start_hotkey_listener + HotkeyAdapter)
  └── 实现应用聚焦逻辑 (AppLauncher)

Phase 2 (高优 → 体验完善)
  ├── 实现应用元数据读取 (AppMetadataReader + mdls)
  └── 优化剪贴板变化检测

Phase 3 (优化 → 性能与优雅)
  ├── 粘贴适配器改用原生 API
  ├── platform_ready() 真实状态检测
  └── 代码清理与测试
```
