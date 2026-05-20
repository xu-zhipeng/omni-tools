---
title: ADR-002: 多 Crate Workspace 结构
status: active
date: 2026-05-17
---

# ADR-002: 多 Crate Workspace 结构

## 背景

核心业务逻辑需要与 Tauri 框架解耦，方便未来复用（如 HarmonyOS 客户端）。

## 结构

```
crates/
├── omni-core/      业务逻辑（搜索、校验、模型、设置） 无平台依赖
├── omni-storage/   SQLite 数据访问和迁移
├── omni-platform/  平台差异能力适配层
apps/
└── desktop/        Tauri 桌面客户端
```

## 决策

采用三层分离：omni-core（纯业务） → omni-storage（数据） → omni-platform（平台），Tauri 层只做胶水。

## 理由

1. omni-core 不依赖 Tauri 和任何平台 API
2. 平台适配通过 trait 抽象，新增平台只需实现 trait
3. 未来 HarmonyOS 可复用 omni-core 的搜索、校验、模型逻辑
4. 单元测试更方便，不依赖 Tauri 运行时
