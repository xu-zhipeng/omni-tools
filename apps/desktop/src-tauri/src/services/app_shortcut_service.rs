use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use rusqlite::Connection;
use tracing::{debug, warn};

use omni_core::{
    validation::{validate_app_target, validate_hotkey_format, validate_required_text},
    AppError, AppResult, AppShortcut, CreateAppShortcutInput, UpdateAppShortcutInput,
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
            validate_hotkey_format(hotkey)?;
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
                validate_hotkey_format(&hotkey)?;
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
        debug!(id = %existing.id, "updated app shortcut");

        Ok(existing)
    }

    pub fn delete(&self, connection: &Connection, id: &str) -> AppResult<()> {
        let repository = AppShortcutRepository::new(connection);
        repository.delete_by_id(id)?;
        debug!(id = %id, "deleted app shortcut");
        Ok(())
    }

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

        match self
            .metadata_reader
            .read_metadata(app_path, app_identifier)
        {
            Ok(metadata) => Ok(metadata),
            Err(error) => {
                warn!(%error, ?app_path, ?app_identifier, "metadata read failed, returning partial data");
                // Failure is non-blocking - return whatever we can
                Ok(AppMetadata {
                    name: app_path
                        .and_then(|p| std::path::Path::new(p).file_stem())
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_string()),
                    bundle_identifier: app_identifier.map(|s| s.to_string()),
                    icon_path: app_path.map(|s| s.to_string()),
                })
            }
        }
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
