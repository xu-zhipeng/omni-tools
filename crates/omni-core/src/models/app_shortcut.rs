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
