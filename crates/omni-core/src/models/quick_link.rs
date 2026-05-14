use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickLink {
    pub id: String,
    pub name: String,
    pub url: String,
    pub icon_path: Option<String>,
    pub aliases: Vec<String>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub sort_weight: i32,
    pub open_count: u32,
    pub last_opened_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateQuickLinkInput {
    pub name: String,
    pub url: String,
    pub icon_path: Option<String>,
    pub aliases: Vec<String>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub sort_weight: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateQuickLinkInput {
    pub name: Option<String>,
    pub url: Option<String>,
    pub icon_path: Option<String>,
    pub aliases: Option<Vec<String>>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: Option<bool>,
    pub sort_weight: Option<i32>,
}
