---
title: Git 提交规范与 CI/CD 流程
status: active
applies_to: v0.1+
last_reviewed: 2026-05-21
---

# Git 提交规范与 CI/CD 流程

## 分支管理

| 分支 | 用途 | 来源 | 合并目标 |
| --- | --- | --- | --- |
| `main` | 稳定发布分支，始终可构建 | — | — |
| `feat/*` | 新功能开发 | `main` | `main` |
| `fix/*` | Bug 修复 | `main` | `main` |
| `chore/*` | 构建、CI、文档等杂项维护 | `main` | `main` |

- 功能分支完成后及时删除
- `main` 应保持线性历史，优先使用 `rebase` 而非 `merge`

## 提交信息格式

```
<type>: <简要描述>

<详细说明（可选，多行时用空行分隔）>
```

**Type 取值：**

| Type | 说明 |
| --- | --- |
| `feat` | 新功能 |
| `fix` | Bug 修复 |
| `docs` | 文档变更 |
| `refactor` | 重构（既不修复 bug 也不添加功能） |
| `chore` | 构建、CI、工具链 |
| `test` | 测试变更 |

**规则：**

- 标题不超过 72 字符
- 使用中文描述
- 时态使用现在时（"修复" 不是 "修复了"）
- 标题首字母不大写，末尾不加句号

**示例：**

```
fix: 快捷键替换叠加触发问题——保存时清空旧注册再全量注册
```

```
docs: 补充 Webview 层快捷键存在的跨平台原因

macOS NSEvent 不捕获本应用事件，需要通过 webview 层补丁同步。
```

## 提交前检查清单

- [ ] 代码通过 `cargo build` 编译
- [ ] 新增功能有对应单元测试
- [ ] 无 `dbg!`、`println!` 等调试残留
- [ ] 无 `dead_code` 警告（允许 `#[allow(dead_code)]` 显式标注）
- [ ] 无硬编码的敏感信息（token、密钥等）

## CI/CD

当前使用 Tauri 2.x 标准构建流程，无独立 CI 配置（如 GitHub Actions）。

### 构建命令

```bash
# 开发模式
cargo tauri dev

# 生产构建
cargo tauri build

# 仅运行 Rust 测试
cargo test

# 运行前端 lint
cd apps/desktop && pnpm lint
```

### 发布流程

1. 在 `main` 分支上确保所有测试通过
2. 更新 `docs/05-迭代/版本规划.md` 标记已发布版本
3. 创建新版本目录 `docs/05-迭代/v0.x.x/` 记录变更
4. 运行 `cargo tauri build` 生成平台安装包
5. 打 Git tag：`git tag v0.x.x`

### 未来计划

- 接入 GitHub Actions：PR 自动运行 `cargo test` + `pnpm lint`
- 版本发布时自动构建各平台安装包并上传 Release
