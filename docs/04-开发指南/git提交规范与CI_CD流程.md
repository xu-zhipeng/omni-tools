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

[Desktop Release](../../.github/workflows/release.yml) 在 Windows 和 macOS 上运行 Rust 测试，构建 Windows x64 的 EXE、MSI 和 macOS Apple Silicon、Intel 各自的 DMG。全部构建成功后自动上传四个安装包及 `SHA256SUMS.txt`，无需配置签名证书。

- **手动打包**：工作流进入默认分支后，在 GitHub 的 Actions → Desktop Release → Run workflow 选择分支。每次更新同一个 `preview` 预发布版，并将专用标签 `preview` 移到本次构建的提交。
- **正式发布**：推送以 `v` 开头的标签，例如 `git tag v0.1.0` 后执行 `git push origin v0.1.0`。工作流直接发布对应版本，安装包内部版本沿用项目配置。
- **重复打包**：在原运行页面选择 Re-run all jobs 可重新构建原提交，替换同名附件，保留发布说明。要打包分支的最新提交，请重新选择 Run workflow。重复覆盖需要仓库允许修改已发布的附件。
