use std::sync::MutexGuard;

use rusqlite::Connection;
use tauri::State;

use crate::state::AppState;
use omni_core::{
    AppError, ConflictStrategy, ExportManifest, ImportPreview, ImportPreviewItem, ImportResult,
    TargetPlatform,
};

fn lock_connection(state: &AppState) -> Result<MutexGuard<'_, Connection>, String> {
    state
        .connection
        .lock()
        .map_err(|_| AppError::database("数据库连接状态异常").to_string())
}

fn platform_str(platform: TargetPlatform) -> &'static str {
    match platform {
        TargetPlatform::Windows => "windows",
        TargetPlatform::MacOs => "macos",
        TargetPlatform::Linux => "linux",
    }
}

#[tauri::command]
pub fn export_shortcuts(state: State<'_, AppState>, kind: Option<String>) -> Result<String, String> {
    let connection = lock_connection(&state)?;
    let platform = platform_str(state.platform);

    let export_ql = kind.is_none() || kind.as_deref() == Some("quick_links");
    let export_app = kind.is_none() || kind.as_deref() == Some("app_shortcuts");

    let quick_links = if export_ql {
        state
            .quick_link_service
            .export_all(&connection)
            .map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };

    let app_shortcuts = if export_app {
        state
            .app_shortcut_service
            .export_all(&connection)
            .map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };

    let manifest = ExportManifest {
        version: 1,
        exported_at: chrono::Utc::now(),
        platform: platform.to_string(),
        quick_links,
        app_shortcuts,
    };

    serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("序列化导出数据失败：{e}"))
}

#[tauri::command]
pub fn preview_import(
    state: State<'_, AppState>,
    json: String,
) -> Result<ImportPreview, String> {
    let manifest: ExportManifest =
        serde_json::from_str(&json).map_err(|e| format!("解析导入文件失败：{e}"))?;

    if manifest.version != 1 {
        return Err(format!(
            "不支持的导入文件版本：{}（当前仅支持版本 1）",
            manifest.version
        ));
    }

    let platform = platform_str(state.platform);

    let connection = lock_connection(&state)?;

    // 获取已存在的项目用于冲突检测
    let existing_ql = state
        .quick_link_service
        .list_all(&connection)
        .map_err(|e| e.to_string())?;
    let existing_app = state
        .app_shortcut_service
        .list_all(&connection)
        .map_err(|e| e.to_string())?;

    let mut warnings: Vec<String> = Vec::new();

    let quick_links: Vec<ImportPreviewItem> = manifest
        .quick_links
        .iter()
        .map(|item| {
            let is_dup = existing_ql.iter().any(|ql| {
                ql.name.eq_ignore_ascii_case(&item.name)
                    && ql.url.eq_ignore_ascii_case(&item.url)
            });
            ImportPreviewItem {
                name: item.name.clone(),
                action: if is_dup { "conflict" } else { "new" }.into(),
                existing_name: if is_dup { Some(item.name.clone()) } else { None },
            }
        })
        .collect();

    let app_shortcuts: Vec<ImportPreviewItem> = manifest
        .app_shortcuts
        .iter()
        .map(|item| {
            let is_dup = existing_app.iter().any(|app| {
                if !app.name.eq_ignore_ascii_case(&item.name) {
                    return false;
                }
                if let (Some(ref a), Some(ref b)) = (&item.app_identifier, &app.app_identifier) {
                    if a.eq_ignore_ascii_case(b) {
                        return true;
                    }
                }
                if let (Some(ref a), Some(ref b)) = (&item.app_path, &app.app_path) {
                    if a.eq_ignore_ascii_case(b) {
                        return true;
                    }
                }
                false
            });
            ImportPreviewItem {
                name: item.name.clone(),
                action: if is_dup { "conflict" } else { "new" }.into(),
                existing_name: if is_dup { Some(item.name.clone()) } else { None },
            }
        })
        .collect();

    if manifest.platform != platform {
        warnings.push(format!(
            "导入文件来自 {} 平台，当前为 {}，应用路径可能需要调整",
            manifest.platform, platform
        ));
    }

    // 检查 app_shortcuts 路径有效性
    for item in &manifest.app_shortcuts {
        if let Some(ref path) = item.app_path {
            if !std::path::Path::new(path).exists() {
                warnings.push(format!(
                    "{}: 应用路径 \"{}\" 在当前系统中不存在，导入后可能无法直接启动",
                    item.name, path
                ));
            }
        }
    }

    Ok(ImportPreview {
        quick_links,
        app_shortcuts,
        total_quick_links: manifest.quick_links.len() as u32,
        total_app_shortcuts: manifest.app_shortcuts.len() as u32,
        warnings,
    })
}

#[tauri::command]
pub fn import_shortcuts(
    state: State<'_, AppState>,
    json: String,
    strategy: Option<String>,
) -> Result<ImportResult, String> {
    let manifest: ExportManifest =
        serde_json::from_str(&json).map_err(|e| format!("解析导入文件失败：{e}"))?;

    if manifest.version != 1 {
        return Err(format!(
            "不支持的导入文件版本：{}（当前仅支持版本 1）",
            manifest.version
        ));
    }

    let strategy = match strategy.as_deref() {
        Some("overwrite") => ConflictStrategy::Overwrite,
        Some("duplicate") => ConflictStrategy::Duplicate,
        _ => ConflictStrategy::Skip,
    };

    let connection = lock_connection(&state)?;

    let ql_counts = state
        .quick_link_service
        .import_items(&connection, manifest.quick_links, &strategy)
        .map_err(|e| e.to_string())?;

    let (app_counts, app_warnings) = state
        .app_shortcut_service
        .import_items(&connection, manifest.app_shortcuts, &strategy)
        .map_err(|e| e.to_string())?;

    // 导入完成后刷新热键
    drop(connection);
    state.refresh_app_hotkeys().map_err(|e| e.to_string())?;

    // 合并 warnings（加上跨平台提示）
    let mut warnings = app_warnings;
    let current_platform = platform_str(state.platform);
    if manifest.platform != current_platform {
        warnings.push(format!(
            "导入文件来自 {} 平台，当前为 {}，应用路径可能需要在导入后手动调整",
            manifest.platform, current_platform
        ));
    }

    Ok(ImportResult {
        quick_links: ql_counts,
        app_shortcuts: app_counts,
        warnings,
    })
}

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, &content).map_err(|e| format!("文件写入失败：{e}"))
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("文件读取失败：{e}"))
}
