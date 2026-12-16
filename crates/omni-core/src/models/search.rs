use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchResultType {
    Clipboard,
    QuickLink,
    AppShortcut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchAction {
    CopyClipboard,
    OpenUrl,
    LaunchApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchScope {
    All,
    Clipboard,
    QuickLink,
    AppShortcut,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: String,
    pub result_type: SearchResultType,
    pub title: String,
    pub subtitle: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipboard_type: Option<super::ClipboardContentType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipboard_updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub icon_path: Option<String>,
    pub score: f64,
    pub action: SearchAction,
    pub source_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub query: String,
    pub scope: SearchScope,
    pub limit: usize,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            scope: SearchScope::All,
            limit: 20,
        }
    }
}
