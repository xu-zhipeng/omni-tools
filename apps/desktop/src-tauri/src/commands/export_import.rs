use tauri::State;

use crate::state::AppState;
use omni_application::transfer;
use omni_core::{ConflictStrategy, ExportManifest, ImportPreview, ImportResult};

fn parse_manifest(json: &str) -> Result<ExportManifest, String> {
    let manifest: ExportManifest =
        serde_json::from_str(json).map_err(|e| format!("解析导入文件失败：{e}"))?;

    if manifest.version != 1 {
        return Err(format!(
            "不支持的导入文件版本：{}（当前仅支持版本 1）",
            manifest.version
        ));
    }

    Ok(manifest)
}

#[tauri::command]
pub fn export_shortcuts(
    state: State<'_, AppState>,
    kind: Option<String>,
) -> Result<String, String> {
    let manifest = transfer::export_shortcuts(
        state.repositories()?,
        &state.quick_link_service,
        &state.app_shortcut_service,
        state.platform,
        kind.as_deref(),
    )
    .map_err(|e| e.to_string())?;

    serde_json::to_string_pretty(&manifest).map_err(|e| format!("序列化导出数据失败：{e}"))
}

#[tauri::command]
pub fn preview_import(state: State<'_, AppState>, json: String) -> Result<ImportPreview, String> {
    let manifest = parse_manifest(&json)?;
    transfer::preview_import(state.repositories()?, manifest, state.platform)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_shortcuts(
    state: State<'_, AppState>,
    json: String,
    strategy: Option<String>,
) -> Result<ImportResult, String> {
    let manifest = parse_manifest(&json)?;
    let strategy = match strategy.as_deref() {
        Some("overwrite") => ConflictStrategy::Overwrite,
        Some("duplicate") => ConflictStrategy::Duplicate,
        _ => ConflictStrategy::Skip,
    };

    state
        .with_hotkey_update(|repositories| {
            transfer::import_shortcuts(
                repositories,
                &state.quick_link_service,
                &state.app_shortcut_service,
                manifest,
                strategy,
                state.platform,
            )
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, &content).map_err(|e| format!("文件写入失败：{e}"))
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("文件读取失败：{e}"))
}
