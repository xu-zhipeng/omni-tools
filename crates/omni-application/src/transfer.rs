use crate::repositories::{AppShortcutRepository, QuickLinkRepository};
use crate::{AppShortcutService, QuickLinkService};
use omni_core::{
    AppResult, ConflictStrategy, ExportManifest, ImportPreview, ImportPreviewItem, ImportResult,
    ImportWarning, TargetPlatform,
};

fn platform_str(platform: TargetPlatform) -> &'static str {
    match platform {
        TargetPlatform::Windows => "windows",
        TargetPlatform::MacOs => "macos",
        TargetPlatform::Linux => "linux",
    }
}

pub fn export_shortcuts(
    repositories: impl QuickLinkRepository + AppShortcutRepository,
    links: &QuickLinkService,
    apps: &AppShortcutService,
    platform: TargetPlatform,
    kind: Option<&str>,
) -> AppResult<ExportManifest> {
    let quick_links = if matches!(kind, None | Some("quick_links")) {
        links.export_all(&repositories)?
    } else {
        Vec::new()
    };
    let app_shortcuts = if matches!(kind, None | Some("app_shortcuts")) {
        apps.export_all(&repositories)?
    } else {
        Vec::new()
    };
    Ok(ExportManifest {
        version: 1,
        exported_at: chrono::Utc::now(),
        platform: platform_str(platform).to_owned(),
        quick_links,
        app_shortcuts,
    })
}

pub fn preview_import(
    repositories: impl QuickLinkRepository + AppShortcutRepository,
    manifest: ExportManifest,
    platform: TargetPlatform,
) -> AppResult<ImportPreview> {
    let platform = platform_str(platform);
    let existing_links = QuickLinkRepository::list_all(&repositories)?;
    let existing_apps = AppShortcutRepository::list_all(&repositories)?;
    drop(repositories);

    let mut warnings = Vec::new();
    let preview = |name: &str, conflict: bool| ImportPreviewItem {
        name: name.to_owned(),
        action: if conflict { "conflict" } else { "new" }.into(),
        existing_name: conflict.then(|| name.to_owned()),
    };
    let quick_links = manifest
        .quick_links
        .iter()
        .map(|item| {
            preview(
                &item.name,
                existing_links.iter().any(|link| item.conflicts_with(link)),
            )
        })
        .collect();
    let app_shortcuts = manifest
        .app_shortcuts
        .iter()
        .map(|item| {
            preview(
                &item.name,
                existing_apps.iter().any(|app| item.conflicts_with(app)),
            )
        })
        .collect();

    if manifest.platform != platform {
        warnings.push(ImportWarning::PlatformMismatch {
            source_platform: manifest.platform,
            current_platform: platform,
        });
    }

    // 检查 app_shortcuts 路径有效性
    for item in &manifest.app_shortcuts {
        if let Some(ref path) = item.app_path {
            if !std::path::Path::new(path).exists() {
                warnings.push(ImportWarning::AppPathMissing {
                    name: item.name.clone(),
                    path: path.clone(),
                });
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

pub fn import_shortcuts(
    repositories: &(impl QuickLinkRepository + AppShortcutRepository),
    links: &QuickLinkService,
    apps: &AppShortcutService,
    manifest: ExportManifest,
    strategy: ConflictStrategy,
    platform: TargetPlatform,
) -> AppResult<ImportResult> {
    let ql_counts = links.import_items(repositories, manifest.quick_links, &strategy)?;
    let (app_counts, mut warnings) =
        apps.import_items(repositories, manifest.app_shortcuts, &strategy)?;

    let current_platform = platform_str(platform);
    if manifest.platform != current_platform {
        warnings.push(ImportWarning::PlatformMismatch {
            source_platform: manifest.platform,
            current_platform,
        });
    }

    Ok(ImportResult {
        quick_links: ql_counts,
        app_shortcuts: app_counts,
        warnings,
    })
}
