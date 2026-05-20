> **注意**：本文档已移至 `06-平台适配/Linux/适配实现.md`。此文件保留用于追溯。

# Linux 平台适配实现

## Context

跨平台审查发现 Linux 平台 6/7 特性为 Noop 桩实现（仅 hotkey listener 是真实的）。本方案覆盖全部缺失功能的补齐。

## 架构概览

采用与 macOS 相同的 **CLI 命令模式**——通过 `std::process::Command` 调用 Linux 标准命令行工具，无需额外 Rust 编译依赖。

```
crates/omni-platform/src/linux/
├── mod.rs      # 模块根 + cfg-gated 子模块声明
├── imp.rs      # 6 个适配器 + cache_app_icon + 单元测试
└── hotkey.rs   # [已有] xdg-desktop-portal D-Bus 快捷键监听
```

### 外部依赖

| 功能 | 首选工具 | 回退工具 | 检测方式 |
|---|---|---|---|
| 剪切板读写 (Wayland) | `wl-paste` / `wl-copy` | `xclip` (X11) | `$WAYLAND_DISPLAY` |
| 模拟粘贴 | `ydotool key` | `xdotool key` → `wtype` | 检查命令退出码 |
| 打开 URL | `xdg-open` | — | 通用，所有 DE 可用 |
| 启动应用 | `gtk-launch` | 直接 `Command::new(path).spawn()` | 检查 desktop-id |
| 窗口聚焦 | `wmctrl -a` | `xdotool search --name windowactivate` | 检查命令退出码 |
| 读取应用元数据 | 解析 `.desktop` 文件 | — | 纯文本 INI 格式 |
| 图标转换 | `rsvg-convert` (SVG) / `convert` (ImageMagick) | 直接复制 PNG | 按图标格式选择 |

## 适配器实现细节

### LinuxClipboardAdapter

- **读**：`wl-paste`（Wayland）或 `xclip -o -selection clipboard`（X11）
- **写**：管道写入 `wl-copy` 或 `xclip -selection clipboard`
- **变更令牌**：使用 `DefaultHasher` 对文本内容取哈希，返回 `clipboard:{hash:x}`

### LinuxHotkeyAdapter

与 macOS/Windows 完全相同的纯内存注册表模式：

```rust
pub struct LinuxHotkeyAdapter {
    registry: Arc<Mutex<HashSet<String>>>,
}
```

- `register`：检查 HashSet 冲突后插入
- `unregister`：从 HashSet 移除
- `unregister_all`：清空 HashSet

### LinuxPasteAdapter

模拟 Ctrl+V 的回退链：

1. `ydotool key 29:1 47:1 47:0 29:0`（通用，支持 X11/Wayland）
2. `xdotool key ctrl+v`（X11）
3. `wtype -k ctrl+v`（Wayland wlroots）

### LinuxUrlOpener

```rust
Command::new("xdg-open").arg(url).status()
```

### LinuxAppLauncher

参照 macOS "先聚焦，后启动" 模式：

1. 从 `app_identifier` 或 `app_path`（.desktop 文件）推导 desktop-id
2. 尝试聚焦：`wmctrl -a <name>` → `xdotool search --name <name> windowactivate`
3. 聚焦失败则启动：`gtk-launch <desktop-id>` → 直接 `Command::new(path).spawn()`
4. 路径有效性检查，空目标时返回验证错误

### LinuxAppMetadataReader

**数据来源**：直接解析 freedesktop.org `.desktop` 文件（INI 格式）。

**搜索策略**：

1. `app_path` 直接指向 `.desktop` 文件 → 直接解析
2. 按 `app_identifier` 搜索：`~/.local/share/applications/{id}.desktop`、`/usr/share/applications/{id}.desktop`
3. 按 `Exec=` 匹配：遍历标准目录，匹配可执行文件名

**解析字段**：

| 字段 | 说明 |
|---|---|
| `Name=` | 显示名称（优先匹配 `Name[{LANG}]` 本地化） |
| `Icon=` | 图标引用（主题名称或路径） |
| 文件名 | `bundle_identifier`（去掉 `.desktop` 后缀） |

### cache_app_icon

**图标解析链**：直接路径 → `.desktop` 解析 → 图标主题搜索

**图标主题搜索路径**：
- `~/.local/share/icons/{size}/apps/`
- `/usr/share/icons/hicolor/{size}/apps/`
- `/usr/share/pixmaps/`

**格式转换**：
- PNG → 直接复制
- SVG → `rsvg-convert -o output.png input.svg`
- XPM/ICO/BMP/GIF/JPEG → `convert input output.png` (ImageMagick)

## 文件变更清单

| 操作 | 文件 | 说明 |
|---|---|---|
| 新增 | `crates/omni-platform/src/linux/imp.rs` | 6 个适配器 + cache_app_icon + 测试 |
| 新增 | `crates/omni-platform/src/linux/mod.rs` | 模块根，cfg-gated 声明 |
| 修改 | `crates/omni-platform/src/lib.rs` | 添加 Linux `cache_app_icon` 分支 |
| 删除 | `crates/omni-platform/src/linux.rs` | 替换为 `mod.rs` |

## 关键设计决策

| 决策 | 选择 | 原因 |
|---|---|---|
| 实现模式 | CLI 命令 | 与 macOS 一致，无编译依赖，易维护 |
| 剪切板变更检测 | 内容哈希 | Linux 无系统级序列号，这是唯一可移植方案 |
| Paste 工具链 | ydotool 优先 | 同时支持 X11 和 Wayland |
| App 元数据来源 | 解析 `.desktop` 文件 | INI 格式简单可靠，无需 GLib 依赖 |
| 图标缓存 | rsvg-convert + ImageMagick | 覆盖 SVG/XPM/PNG 主要格式 |
| HotkeyAdapter | 纯内存注册表 | 与 macOS/Windows 一致 |
| 不需新增 Rust 依赖 | 全部 CLI | Cargo.toml 不变，编译快 |

## 验证方法

1. `cargo check --workspace` 确保不影响其他平台编译
2. Linux 环境运行 `cargo test -p omni-platform` 验证单元测试
3. 实际功能测试需要在 Linux destkop（Wayland 或 X11）上运行
