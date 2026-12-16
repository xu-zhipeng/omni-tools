use super::{CommandError, CommandResult};
use tauri::State;

use crate::state::AppState;
use omni_application::transfer;
use omni_core::{ConflictStrategy, ExportManifest, ImportPreview, ImportResult};

fn parse_manifest(json: &str) -> CommandResult<ExportManifest> {
    let manifest: ExportManifest =
        serde_json::from_str(json).map_err(|e| CommandError::detail("error.import.invalid_json", e))?;

    if manifest.version != 1 {
        return Err(CommandError::new(
            "error.import.unsupported_version",
            serde_json::json!({ "version": manifest.version.to_string() }),
        ));
    }

    Ok(manifest)
}

#[tauri::command]
pub fn export_shortcuts(
    state: State<'_, AppState>,
    kind: Option<String>,
) -> CommandResult<String> {
    let manifest = transfer::export_shortcuts(
        state.repositories()?,
        &state.quick_link_service,
        &state.app_shortcut_service,
        state.platform,
        kind.as_deref(),
    )?;

    serde_json::to_string_pretty(&manifest).map_err(|e| CommandError::detail("error.export.serialize_failed", e))
}

#[tauri::command]
pub fn preview_import(state: State<'_, AppState>, json: String) -> CommandResult<ImportPreview> {
    let manifest = parse_manifest(&json)?;
    transfer::preview_import(state.repositories()?, manifest, state.platform)
        .map_err(Into::into)
}

#[tauri::command]
pub fn import_shortcuts(
    state: State<'_, AppState>,
    json: String,
    strategy: Option<String>,
) -> CommandResult<ImportResult> {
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
        .map_err(Into::into)
}

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> CommandResult<()> {
    std::fs::write(&path, &content).map_err(|e| CommandError::detail("error.file.write_failed", e))
}

#[tauri::command]
pub fn read_text_file(path: String) -> CommandResult<String> {
    std::fs::read_to_string(&path).map_err(|e| CommandError::detail("error.file.read_failed", e))
}
