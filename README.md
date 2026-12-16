# Omni Tools

Omni Tools 是一个面向开发者与效率用户的跨平台桌面效率工具集合。  
当前项目采用 **Tauri 2 + Rust + React/TypeScript**，MVP 重点支持：

- 剪切板历史
- 网页快开
- 应用启动
- 统一搜索入口与全局快捷键唤起

## 仓库结构

- `apps/desktop`：桌面端前端工程
- `apps/desktop/src-tauri`：Tauri Rust 入口与桌面壳
- `crates/omni-core`：领域模型、校验和搜索评分
- `crates/omni-application`：应用服务、仓储接口和平台接口
- `crates/omni-storage`：SQLite 与存储层
- `crates/omni-platform`：平台能力适配层
- `docs`：产品、架构与变更文档

## 开发环境

- Rust stable
- Node.js
- pnpm
- macOS / Windows（当前以 macOS 为主要开发平台）

## 本地开发

### 前端

```bash
cd apps/desktop
pnpm install
pnpm dev
```

### 桌面端联调

```bash
cd apps/desktop
pnpm tauri dev
```

## 构建说明

### 1. `cargo build --release` 会产出什么

如果你在仓库根目录执行：

```bash
cargo build --release
```

当前得到的是 **Rust 可执行文件**，不是系统安装包。

本仓库当前可直接看到的产物位置是：

```bash
target/release/omni-tools-desktop
```

这代表：

- 这是一个可执行程序；
- **不等于** macOS 的 `.app` / `.dmg` 安装包；
- 也**不会自动执行** `tauri.conf.json` 里的 `beforeBuildCommand`，因此它不等同于完整的 Tauri 发布构建流程。

### 2. `cargo build --release` 产物怎么用

在 macOS 下，可以直接在终端里运行：

```bash
./target/release/omni-tools-desktop
```

或者先给它执行权限（一般默认已有）：

```bash
chmod +x ./target/release/omni-tools-desktop
./target/release/omni-tools-desktop
```

这种方式适合：

- 本机开发自测
- 快速验证 release 构建是否正常
- 不需要正式安装流程时临时运行

不太适合：

- 发给普通用户直接安装
- 作为最终交付包

## 正式打包 / 安装包生成

如果你想生成 **可以安装的桌面包**，应使用 Tauri 的构建命令，而不是只跑 `cargo build --release`。

在 `apps/desktop` 目录执行：

```bash
pnpm install
pnpm tauri build
```

或等价地：

```bash
cd apps/desktop
pnpm tauri build
```

这时会走完整流程：

1. 执行前端构建（`beforeBuildCommand: pnpm build`）
2. 编译 Tauri 桌面程序
3. 按 Tauri bundler 生成安装产物

## 打好的包一般在哪

Tauri 安装包通常会出现在以下目录之一：

```bash
apps/desktop/src-tauri/target/release/bundle/
```

如果当前工作区共用了根目录 `target`，也可能出现在：

```bash
target/release/bundle/
```

具体以你本机实际产物目录为准。

## macOS 下常见产物与安装方式

如果是通过 `pnpm tauri build` 生成的正式产物，macOS 下常见文件包括：

- `.app`
- `.dmg`
- `.app.tar.gz`

常见安装方式：

### `.app`

如果拿到的是 `.app`：

1. 找到生成的 `Omni Tools.app`
2. 拖到 `/Applications`
3. 从“应用程序”里启动

### `.dmg`

如果拿到的是 `.dmg`：

1. 双击打开 `.dmg`
2. 按窗口提示把 `Omni Tools.app` 拖到 `Applications`
3. 再从“应用程序”中启动

## 第一次启动怎么用

启动后建议先确认以下几点：

1. 主窗口是否能正常打开
2. 托盘图标是否显示正常
3. 统一搜索快捷键是否可用
4. 剪切板历史、网页快开、应用启动功能是否正常

如果是 macOS：

- 某些能力可能依赖系统授权；
- 若遇到窗口无法抢焦点、快捷键不生效、应用切换异常等问题，优先检查系统权限与快捷键冲突。

## 一句话结论

- **`cargo build --release`**：得到的是可执行文件，适合开发/自测运行
- **`pnpm tauri build`**：得到的是可分发、可安装的桌面包

## 数据存储与系统权限

### 数据存储路径

所有数据存储在应用本地数据目录下各平台不同：

| 平台 | 路径 |
|------|------|
| **macOS** | `~/Library/Application Support/com.omni.Omni Tools/` |
| **Linux** | `~/.local/share/omni-tools/` |
| **Windows** | `C:\Users\<用户名>\AppData\Local\omni\Omni Tools\data\` |

#### 数据库

```
{data_dir}/omni-tools.db
```

包含剪切板历史、快速链接、应用快捷键、应用设置等全部持久化数据。

#### 图片缓存

```
{data_dir}/clipboard_images/
```

剪切板图片以 PNG 格式缓存于此，文件名格式为 `{sha256_hash}.png`。

#### 图标缓存

```
{data_dir}/icons/
```

应用图标缓存目录。

### 日志

日志使用 Rust `tracing` 框架输出到 **stderr**，打包后不直接显示。可通过终端手动启动查看：

```bash
# macOS 打包后查看日志
/Applications/Omni\ Tools.app/Contents/MacOS/omni-tools-desktop 2>&1

# 带关键字过滤
/Applications/Omni\ Tools.app/Contents/MacOS/omni-tools-desktop 2>&1 | grep -i clip

# 保存到文件
/Applications/Omni\ Tools.app/Contents/MacOS/omni-tools-desktop 2> /tmp/omni.log
```

调试模式下日志直接输出到终端：
```bash
cargo tauri dev
```

### 系统权限

| 功能 | macOS | Linux | Windows |
|------|-------|-------|---------|
| **剪切板读取/写入** | 无需额外权限（NSPasteboard API） | 需安装 `wl-paste`/`wl-copy`（Wayland）或 `xclip`（X11） | 无需额外权限 |
| **自动粘贴** | 需要**辅助功能权限**（System Settings → Privacy & Security → Accessibility） | 需安装 `ydotool`、`xdotool` 或 `wtype` | 无需额外权限 |
| **全局快捷键** | 需要**辅助功能权限** | 需安装 `ydotool` 或 `xdotool` | 无需额外权限 |

#### macOS 辅助功能权限

如需使用自动粘贴或全局快捷键功能，需在系统设置中授予权限：

1. 打开 **System Settings** → **Privacy & Security** → **Accessibility**
2. 点击 + 添加 `Omni Tools.app`
3. 如果重新打包过应用，可能需要重新授权

## 相关文档

- `docs/产品需求文档.md`
- `docs/技术架构选型文档.md`
- `docs/macOS全局快捷键修复变更日志.md`
