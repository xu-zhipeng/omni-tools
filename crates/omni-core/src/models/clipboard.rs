use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardContentType {
    Text,
    Url,
    Code,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub content_type: ClipboardContentType,
    pub content: String,
    pub content_hash: String,
    pub preview: String,
    pub image_path: Option<String>,
    pub source_app: Option<String>,
    pub is_favorite: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub use_count: u32,
}

impl ClipboardItem {
    pub fn mark_used(&mut self, now: DateTime<Utc>) {
        self.use_count += 1;
        self.last_used_at = Some(now);
        self.updated_at = now;
    }
}
