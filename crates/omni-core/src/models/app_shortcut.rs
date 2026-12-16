use crate::{
    validation::{validate_app_target, validate_required_text, validate_shortcut_format},
    AppResult,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppShortcut {
    pub id: String,
    pub name: String,
    pub app_path: Option<String>,
    pub app_identifier: Option<String>,
    pub icon_path: Option<String>,
    pub aliases: Vec<String>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub hotkey: Option<String>,
    pub sort_weight: i32,
    pub launch_count: u32,
    pub last_launched_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateAppShortcutInput {
    pub name: String,
    pub app_path: Option<String>,
    pub app_identifier: Option<String>,
    pub icon_path: Option<String>,
    pub aliases: Vec<String>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub hotkey: Option<String>,
    pub sort_weight: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateAppShortcutInput {
    pub name: Option<String>,
    pub app_path: Option<String>,
    pub app_identifier: Option<String>,
    pub icon_path: Option<String>,
    pub aliases: Option<Vec<String>>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: Option<bool>,
    pub hotkey: Option<String>,
    pub sort_weight: Option<i32>,
}

impl AppShortcut {
    pub fn new(id: String, input: CreateAppShortcutInput) -> AppResult<Self> {
        validate_required_text("name", &input.name)?;
        validate_app_target(input.app_path.as_deref(), input.app_identifier.as_deref())?;

        if let Some(ref hotkey) = input.hotkey {
            validate_shortcut_format(hotkey)?;
        }

        let now = Utc::now();
        Ok(Self {
            id,
            name: input.name.trim().to_string(),
            app_path: input.app_path.filter(|p| !p.trim().is_empty()),
            app_identifier: input.app_identifier.filter(|id| !id.trim().is_empty()),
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
        })
    }

    /// 校验完成后返回新状态，失败时不会持久化部分修改。
    pub fn updated(mut self, input: UpdateAppShortcutInput) -> AppResult<Self> {
        if let Some(ref name) = input.name {
            validate_required_text("name", name)?;
            self.name = name.trim().to_string();
        }

        // Re-validate target if either path or identifier changed
        let path_changed = input.app_path.is_some();
        let id_changed = input.app_identifier.is_some();
        if path_changed || id_changed {
            let path = input.app_path.as_deref().or(self.app_path.as_deref());
            let identifier = input
                .app_identifier
                .as_deref()
                .or(self.app_identifier.as_deref());
            validate_app_target(path, identifier)?;
        }

        if let Some(app_path) = input.app_path {
            self.app_path = if app_path.trim().is_empty() {
                None
            } else {
                Some(app_path.trim().to_string())
            };
        }

        if let Some(app_identifier) = input.app_identifier {
            self.app_identifier = if app_identifier.trim().is_empty() {
                None
            } else {
                Some(app_identifier.trim().to_string())
            };
        }

        if let Some(icon_path) = input.icon_path {
            self.icon_path = Some(icon_path);
        }

        if let Some(aliases) = input.aliases {
            self.aliases = aliases;
        }

        if let Some(group) = input.group {
            self.group = if group.trim().is_empty() {
                None
            } else {
                Some(group.trim().to_string())
            };
        }

        if let Some(description) = input.description {
            self.description = if description.trim().is_empty() {
                None
            } else {
                Some(description.trim().to_string())
            };
        }

        if let Some(enabled) = input.enabled {
            self.enabled = enabled;
        }

        if let Some(hotkey) = input.hotkey {
            if !hotkey.trim().is_empty() {
                validate_shortcut_format(&hotkey)?;
                self.hotkey = Some(hotkey.trim().to_string());
            } else {
                self.hotkey = None;
            }
        }

        if let Some(sort_weight) = input.sort_weight {
            self.sort_weight = sort_weight;
        }

        self.updated_at = Utc::now();
        Ok(self)
    }
}
