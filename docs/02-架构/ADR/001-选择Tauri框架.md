---
title: ADR-001: 选择 Tauri 2.x 作为桌面框架
status: active
date: 2026-05-17
---

# ADR-001: 选择 Tauri 2.x 作为桌面框架

## 背景

需要选择一个跨平台桌面应用框架，满足 macOS/Windows/Linux 三平台支持，以 Rust 为核心语言，资源占用低，适合常驻后台效率工具。

## 选项

| 方案 | 优缺点 |
| --- | --- |
| **Tauri 2.x** | Rust 原生后端，包体小，资源低，跨平台，Web UI 生态成熟 |
| Electron | 生态成熟但资源占用高、包体大，与 Rust 主方向不匹配 |
| Slint/egui/Iced | Rust 原生 UI 但复杂度高、生态弱、管理后台开发效率低 |
| Flutter Desktop | UI 一致性强但 Rust 集成成本高 |

## 决策

选用 **Tauri 2.x**。

## 理由

1. Rust 后端 + Web UI 的组合最优
2. 比 Electron 更轻，适合常驻后台场景
3. macOS/Windows/Linux 打包成熟
4. 核心能力可沉淀到 Rust 层，未来可复用
