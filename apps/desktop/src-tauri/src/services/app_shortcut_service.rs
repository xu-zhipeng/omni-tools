use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use rusqlite::Connection;
use tracing::{debug, warn};

use omni_core::{
    validation::{validate_app_target, validate_required_text, validate_shortcut_format},
    AppError, AppResult, AppShortcut, AppShortcutExportItem, ConflictStrategy, CreateAppShortcutInput,
    ImportCounts, UpdateAppShortcutInput,
};
use omni_platform::{AppLauncher, AppMetadata, AppMetadataReader};
use omni_storage::AppShortcutRepository;

pub struct AppShortcutService {
    launcher: Box<dyn AppLauncher>,
    metadata_reader: Box<dyn AppMetadataReader>,
}

impl AppShortcutService {
    pub fn new(
        launcher: Box<dyn AppLauncher>,
        metadata_reader: Box<dyn AppMetadataReader>,
    ) -> Self {
        Self {
            launcher,
            metadata_reader,
        }
    }

    pub fn create(
        &self,
        connection: &Connection,
        input: CreateAppShortcutInput,
    ) -> AppResult<AppShortcut> {
        validate_required_text("name", &input.name)?;
        validate_app_target(
            input.app_path.as_deref(),
            input.app_identifier.as_deref(),
        )?;

        if let Some(ref hotkey) = input.hotkey {
            validate_shortcut_format(hotkey)?;
        }

        let now = Utc::now();
        let item = AppShortcut {
            id: generate_id(),
            name: input.name.trim().to_string(),
            app_path: input
                .app_path
                .filter(|p| !p.trim().is_empty()),
            app_identifier: input
                .app_identifier
                .filter(|id| !id.trim().is_empty()),
            icon_path: input.icon_path.filter(|p| !p.trim().is_empty()),
            aliases: input.aliases,
            group: input.group.filter(|g| !g.trim().is_empty()),
            description: input.description.filter(|d| !d.trim().is_empty()),
            enabled: input.enabled,
            hotkey: input.hotkey.filter(|h| !h.trim().is_empty()),
            sort_weight: input.sort_weight,
            launch_count: 0,
            last_launched_at: None,
            created_at: now,
            updated_at: now,
        };

        let repository = AppShortcutRepository::new(connection);
        repository.save(&item)?;
        debug!(id = %item.id, name = %item.name, "created app shortcut");

        Ok(item)
    }

    pub fn update(
        &self,
        connection: &Connection,
        id: &str,
        input: UpdateAppShortcutInput,
    ) -> AppResult<AppShortcut> {
        let repository = AppShortcutRepository::new(connection);
        let mut existing = repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("app shortcut", id))?;

        if let Some(ref name) = input.name {
            validate_required_text("name", name)?;
            existing.name = name.trim().to_string();
        }

        // Re-validate target if either path or identifier changed
        let path_changed = input.app_path.is_some();
        let id_changed = input.app_identifier.is_some();
        if path_changed || id_changed {
            let path = input.app_path.as_deref().or(existing.app_path.as_deref());
            let identifier = input
                .app_identifier
                .as_deref()
                .or(existing.app_identifier.as_deref());
            validate_app_target(path, identifier)?;
        }

        if let Some(app_path) = input.app_path {
            existing.app_path = if app_path.trim().is_empty() {
                None
            } else {
                Some(app_path.trim().to_string())
            };
        }

        if let Some(app_identifier) = input.app_identifier {
            existing.app_identifier = if app_identifier.trim().is_empty() {
                None
            } else {
                Some(app_identifier.trim().to_string())
            };
        }

        // 记录旧图标路径，用于后续清理
        let old_icon_path = existing.icon_path.clone();

        if let Some(icon_path) = input.icon_path {
            existing.icon_path = Some(icon_path);
        }

        if let Some(aliases) = input.aliases {
            existing.aliases = aliases;
        }

        if let Some(group) = input.group {
            existing.group = if group.trim().is_empty() {
                None
            } else {
                Some(group.trim().to_string())
            };
        }

        if let Some(description) = input.description {
            existing.description = if description.trim().is_empty() {
                None
            } else {
                Some(description.trim().to_string())
            };
        }

        if let Some(enabled) = input.enabled {
            existing.enabled = enabled;
        }

        if let Some(hotkey) = input.hotkey {
            if !hotkey.trim().is_empty() {
                validate_shortcut_format(&hotkey)?;
                existing.hotkey = Some(hotkey.trim().to_string());
            } else {
                existing.hotkey = None;
            }
        }

        if let Some(sort_weight) = input.sort_weight {
            existing.sort_weight = sort_weight;
        }

        existing.updated_at = Utc::now();
        repository.save(&existing)?;

        // 图标路径变更时清理旧缓存文件
        if let Some(ref old_path) = old_icon_path {
            if existing.icon_path.as_deref() != Some(old_path) {
                let remaining = repository.count_by_icon_path(old_path)?;
                if remaining == 0 {
                    let _ = std::fs::remove_file(old_path);
                }
            }
        }

        debug!(id = %existing.id, "updated app shortcut");

        Ok(existing)
    }

    pub fn delete(&self, connection: &Connection, id: &str) -> AppResult<()> {
        let repository = AppShortcutRepository::new(connection);

        // 获取旧图标路径，在删库前先拿到
        let old_icon = repository
            .find_by_id(id)?
            .and_then(|item| item.icon_path);

        repository.delete_by_id(id)?;

        // 清理不再被引用的图标缓存文件
        if let Some(ref path) = old_icon {
            let remaining = repository.count_by_icon_path(path)?;
            if remaining == 0 {
                let _ = std::fs::remove_file(path);
            }
        }

        debug!(id = %id, "deleted app shortcut");
        Ok(())
    }

    #[allow(dead_code)]
    pub fn get(&self, connection: &Connection, id: &str) -> AppResult<AppShortcut> {
        let repository = AppShortcutRepository::new(connection);
        repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("app shortcut", id))
    }

    pub fn list(
        &self,
        connection: &Connection,
        query: Option<&str>,
        group: Option<&str>,
        enabled_only: bool,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<AppShortcut>> {
        let repository = AppShortcutRepository::new(connection);
        repository.search(query, group, enabled_only, limit, offset)
    }

    pub fn list_all(&self, connection: &Connection) -> AppResult<Vec<AppShortcut>> {
        let repository = AppShortcutRepository::new(connection);
        repository.list_all()
    }

    pub fn collect_hotkey_bindings(
        &self,
        connection: &Connection,
    ) -> AppResult<Vec<crate::services::hotkey_service::AppHotkeyBinding>> {
        let repository = AppShortcutRepository::new(connection);
        let items = repository.list_enabled_with_hotkey()?;

        Ok(items
            .into_iter()
            .filter_map(|item| {
                item.hotkey.map(|accelerator| {
                    crate::services::hotkey_service::AppHotkeyBinding {
                        app_id: item.id.clone(),
                        accelerator,
                    }
                })
            })
            .collect())
    }

    pub fn launch(&self, connection: &Connection, id: &str) -> AppResult<AppShortcut> {
        let repository = AppShortcutRepository::new(connection);
        let item = repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("app shortcut", id))?;

        validate_app_target(item.app_path.as_deref(), item.app_identifier.as_deref())?;

        self.launcher
            .launch_or_focus(item.app_path.as_deref(), item.app_identifier.as_deref())?;

        repository.record_launched(id, Utc::now())?;
        debug!(id = %id, name = %item.name, "launched app shortcut");

        repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("app shortcut", id))
    }

    pub fn read_metadata(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata> {
        let has_path = app_path
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .is_some();
        let has_id = app_identifier
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .is_some();

        if !has_path && !has_id {
            return Err(AppError::validation(
                "app_target",
                "应用路径和平台标识不能同时为空",
            ));
        }

        let mut metadata = match self
            .metadata_reader
            .read_metadata(app_path, app_identifier)
        {
            Ok(metadata) => metadata,
            Err(error) => {
                warn!(%error, ?app_path, ?app_identifier, "metadata read failed, returning partial data");
                // Failure is non-blocking - return whatever we can
                AppMetadata {
                    name: app_path
                        .and_then(|p| std::path::Path::new(p).file_stem())
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_string()),
                    bundle_identifier: app_identifier.map(|s| s.to_string()),
                    icon_path: app_path.map(|s| s.to_string()),
                }
            }
        };

        // Try to extract and cache the icon as a proper image file (e.g. from .exe)
        if let Some(ref p) = metadata.icon_path.clone() {
            if let Ok(cache_dir) = omni_storage::icon_cache_dir() {
                if let Some(cached) = omni_platform::cache_app_icon(p, &cache_dir) {
                    metadata.icon_path = Some(cached);
                }
            }
        }

        Ok(metadata)
    }

    pub fn export_all(&self, connection: &Connection) -> AppResult<Vec<AppShortcutExportItem>> {
        let repository = AppShortcutRepository::new(connection);
        let items = repository.list_all()?;
        Ok(items
            .into_iter()
            .map(|item| AppShortcutExportItem {
                name: item.name,
                app_path: item.app_path,
                app_identifier: item.app_identifier,
                aliases: item.aliases,
                group: item.group,
                description: item.description,
                enabled: item.enabled,
                hotkey: item.hotkey,
                sort_weight: item.sort_weight,
            })
            .collect())
    }

    pub fn import_items(
        &self,
        connection: &Connection,
        items: Vec<AppShortcutExportItem>,
        strategy: &ConflictStrategy,
    ) -> AppResult<(ImportCounts, Vec<String>)> {
        let repository = AppShortcutRepository::new(connection);
        let existing = repository.list_all()?;
        let mut counts = ImportCounts::default();
        let mut warnings: Vec<String> = Vec::new();

        for item in items {
            // 验证热键格式
            if let Some(ref hotkey) = item.hotkey {
                if let Err(e) = validate_shortcut_format(hotkey) {
                    counts.errors += 1;
                    warnings.push(format!("{}: 热键格式无效 ({e})", item.name));
                    continue;
                }
            }

            // 验证 app target
            if let Err(_) = validate_app_target(
                item.app_path.as_deref(),
                item.app_identifier.as_deref(),
            ) {
                counts.errors += 1;
                warnings.push(format!("{}: 应用路径和标识不能同时为空", item.name));
                continue;
            }

            // 重复检测: name 匹配 AND (app_identifier 匹配 OR app_path 匹配)
            let duplicate = existing.iter().find(|e| {
                if !e.name.eq_ignore_ascii_case(&item.name) {
                    return false;
                }
                if let (Some(ref a), Some(ref b)) = (&item.app_identifier, &e.app_identifier) {
                    if a.eq_ignore_ascii_case(b) {
                        return true;
                    }
                }
                if let (Some(ref a), Some(ref b)) = (&item.app_path, &e.app_path) {
                    if a.eq_ignore_ascii_case(b) {
                        return true;
                    }
                }
                false
            });

            match (duplicate, strategy) {
                (Some(_), ConflictStrategy::Skip) => {
                    counts.skipped += 1;
                    continue;
                }
                (Some(existing_item), ConflictStrategy::Overwrite) => {
                    let now = Utc::now();
                    let mut updated = existing_item.clone();
                    updated.name = item.name;
                    updated.app_path = item.app_path;
                    updated.app_identifier = item.app_identifier;
                    updated.aliases = item.aliases;
                    updated.group = item.group;
                    updated.description = item.description;
                    updated.enabled = item.enabled;
                    updated.hotkey = item.hotkey;
                    updated.sort_weight = item.sort_weight;
                    updated.updated_at = now;
                    repository.save(&updated)?;
                    counts.overwritten += 1;
                }
                _ => {
                    match self.create(
                        connection,
                        CreateAppShortcutInput {
                            name: item.name.clone(),
                            app_path: item.app_path.clone(),
                            app_identifier: item.app_identifier.clone(),
                            icon_path: None,
                            aliases: item.aliases.clone(),
                            group: item.group.clone(),
                            description: item.description.clone(),
                            enabled: item.enabled,
                            hotkey: item.hotkey.clone(),
                            sort_weight: item.sort_weight,
                        },
                    ) {
                        Ok(_) => counts.imported += 1,
                        Err(e) => {
                            warn!(%e, name = %item.name, "import app shortcut failed");
                            counts.errors += 1;
                            warnings.push(format!("{}: 导入失败 ({e})", item.name));
                        }
                    }
                }
            }
        }

        Ok((counts, warnings))
    }
}

fn generate_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("app_{nanos:x}")
}

#[cfg(test)]
mod tests {
    use super::generate_id;

    #[test]
    fn should_generate_unique_ids() {
        let id1 = generate_id();
        std::thread::sleep(std::time::Duration::from_millis(1));
        let id2 = generate_id();
        assert_ne!(id1, id2);
    }
}
