use crate::{
    validation::{normalize_url, validate_required_text},
    AppResult,
};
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

impl QuickLink {
    pub fn new(id: String, input: CreateQuickLinkInput) -> AppResult<Self> {
        validate_required_text("name", &input.name)?;
        let url = normalize_url(&input.url)?;

        let now = Utc::now();
        Ok(Self {
            id,
            name: input.name.trim().to_string(),
            url,
            icon_path: input.icon_path.filter(|p| !p.trim().is_empty()),
            aliases: input.aliases,
            group: input.group.filter(|g| !g.trim().is_empty()),
            description: input.description.filter(|d| !d.trim().is_empty()),
            enabled: input.enabled,
            sort_weight: input.sort_weight,
            open_count: 0,
            last_opened_at: None,
            created_at: now,
            updated_at: now,
        })
    }

    /// 校验完成后返回新状态，失败时不会持久化部分修改。
    pub fn updated(mut self, input: UpdateQuickLinkInput) -> AppResult<Self> {
        if let Some(ref name) = input.name {
            validate_required_text("name", name)?;
            self.name = name.trim().to_string();
        }

        if let Some(ref raw_url) = input.url {
            self.url = normalize_url(raw_url)?;
        }

        if let Some(icon_path) = input.icon_path {
            self.icon_path = Some(icon_path);
        }

        if let Some(aliases) = input.aliases {
            self.aliases = aliases;
        }

        if let Some(ref group) = input.group {
            self.group = if group.trim().is_empty() {
                None
            } else {
                Some(group.trim().to_string())
            };
        }

        if let Some(ref description) = input.description {
            self.description = if description.trim().is_empty() {
                None
            } else {
                Some(description.trim().to_string())
            };
        }

        if let Some(enabled) = input.enabled {
            self.enabled = enabled;
        }

        if let Some(sort_weight) = input.sort_weight {
            self.sort_weight = sort_weight;
        }

        self.updated_at = Utc::now();
        Ok(self)
    }
}
