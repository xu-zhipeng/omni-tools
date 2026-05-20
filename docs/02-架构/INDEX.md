---
title: 架构文档索引
status: active
last_reviewed: 2026-05-20
---

# 架构文档索引

## 技术选型与总体架构

| 文档 | 状态 | 说明 |
| --- | --- | --- |
| [技术选型](./技术选型.md) | active | 技术方案对比、选型结论、架构分层、风险与应对 |
| [项目结构](./项目结构.md) | active | Rust workspace 组织、crate 职责、目录说明 |
| [数据模型](./数据模型.md) | active | 核心实体定义及字段说明 |
| [数据库设计](./数据库设计.md) | active | SQLite 表结构、索引、迁移策略 |

## 接口契约

| 文档 | 状态 | 说明 |
| --- | --- | --- |
| [前后端通信](./接口契约.md) | active | Tauri Command 和 Event 定义 |

## 架构决策记录 (ADR)

| 文档 | 状态 | 说明 |
| --- | --- | --- |
| [ADR-001: 选择Tauri框架](./ADR/001-选择Tauri框架.md) | active | 选择 Tauri 2.x 作为桌面框架的决策记录 |
| [ADR-002: 多Crate工作区](./ADR/002-多Crate工作区.md) | active | 三层 crate 结构（core/storage/platform）的决策记录 |
| [ADR-003: 平台抽象层](./ADR/003-平台抽象层.md) | active | 平台能力通过 trait 抽象的决策记录 |
