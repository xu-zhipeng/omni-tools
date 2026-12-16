use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use tracing::{debug, warn};

use super::AppHotkeyBinding;
use crate::platform::{AppLauncher, AppMetadata, AppMetadataReader};
use crate::repositories::AppShortcutRepository;
use omni_core::{
    validation::{validate_app_target, validate_shortcut_format},
    AppError, AppResult, AppShortcut, AppShortcutExportItem, ConflictStrategy,
    CreateAppShortcutInput, ImportCounts, UpdateAppShortcutInput,
};

pub struct AppShortcutService {
    launcher: Box<dyn AppLauncher>,
    metadata_reader: Box<dyn AppMetadataReader>,
    cache_icon: fn(&str) -> Option<String>,
}

impl AppShortcutService {
    pub fn new(
        launcher: Box<dyn AppLauncher>,
        metadata_reader: Box<dyn AppMetadataReader>,
        cache_icon: fn(&str) -> Option<String>,
    ) -> Self {
        Self {
            launcher,
            metadata_reader,
            cache_icon,
        }
    }

    pub fn create(
        &self,
        repository: &impl AppShortcutRepository,
        input: CreateAppShortcutInput,
    ) -> AppResult<AppShortcut> {
        let item = AppShortcut::new(generate_id(), input)?;
        repository.save(&item)?;
        debug!(id = %item.id, name = %item.name, "created app shortcut");

        Ok(item)
    }

    pub fn update(
        &self,
        repository: &impl AppShortcutRepository,
        id: &str,
        input: UpdateAppShortcutInput,
    ) -> AppResult<AppShortcut> {
        let item = self.get(repository, id)?;
        // 仅在替换图标时保留旧路径，用于保存后清理缓存。
        let old_icon_path = input
            .icon_path
            .as_ref()
            .and_then(|_| item.icon_path.clone());
        let existing = item.updated(input)?;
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

    pub fn delete(&self, repository: &impl AppShortcutRepository, id: &str) -> AppResult<()> {
        // 获取旧图标路径，在删库前先拿到
        let old_icon = repository.find_by_id(id)?.and_then(|item| item.icon_path);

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

    fn get(&self, repository: &impl AppShortcutRepository, id: &str) -> AppResult<AppShortcut> {
        repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("app shortcut", id))
    }

    pub fn list(
        &self,
        repository: &impl AppShortcutRepository,
        query: Option<&str>,
        group: Option<&str>,
        enabled_only: bool,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<AppShortcut>> {
        repository.search(query, group, enabled_only, limit, offset)
    }

    pub fn collect_hotkey_bindings(
        &self,
        repository: &impl AppShortcutRepository,
    ) -> AppResult<Vec<AppHotkeyBinding>> {
        let items = repository.list_enabled_with_hotkey()?;

        Ok(items
            .into_iter()
            .filter_map(|item| {
                item.hotkey.map(|accelerator| AppHotkeyBinding {
                    app_id: item.id,
                    accelerator,
                })
            })
            .collect())
    }

    pub fn launch(
        &self,
        repository: &impl AppShortcutRepository,
        id: &str,
    ) -> AppResult<AppShortcut> {
        let item = self.get(repository, id)?;

        validate_app_target(item.app_path.as_deref(), item.app_identifier.as_deref())?;

        self.launcher
            .launch_or_focus(item.app_path.as_deref(), item.app_identifier.as_deref())?;

        repository.record_launched(id, Utc::now())?;
        debug!(id = %id, name = %item.name, "launched app shortcut");

        self.get(repository, id)
    }

    pub fn read_metadata(
        &self,
        app_path: Option<&str>,
        app_identifier: Option<&str>,
    ) -> AppResult<AppMetadata> {
        let has_path = app_path.map(str::trim).filter(|v| !v.is_empty()).is_some();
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

        let mut metadata = match self.metadata_reader.read_metadata(app_path, app_identifier) {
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
        if let Some(cached) = metadata.icon_path.as_deref().and_then(self.cache_icon) {
            metadata.icon_path = Some(cached);
        }

        Ok(metadata)
    }

    pub fn export_all(
        &self,
        repository: &impl AppShortcutRepository,
    ) -> AppResult<Vec<AppShortcutExportItem>> {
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
        repository: &impl AppShortcutRepository,
        items: Vec<AppShortcutExportItem>,
        strategy: &ConflictStrategy,
    ) -> AppResult<(ImportCounts, Vec<String>)> {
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
            if validate_app_target(item.app_path.as_deref(), item.app_identifier.as_deref())
                .is_err()
            {
                counts.errors += 1;
                warnings.push(format!("{}: 应用路径和标识不能同时为空", item.name));
                continue;
            }

            let duplicate = existing.iter().find(|entry| item.conflicts_with(entry));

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
                        repository,
                        CreateAppShortcutInput {
                            name: item.name.clone(),
                            app_path: item.app_path,
                            app_identifier: item.app_identifier,
                            icon_path: None,
                            aliases: item.aliases,
                            group: item.group,
                            description: item.description,
                            enabled: item.enabled,
                            hotkey: item.hotkey,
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
