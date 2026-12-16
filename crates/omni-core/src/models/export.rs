use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// 导出清单 —— 包含网页快开和应用启动的配置数据
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportManifest {
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    pub platform: String,
    pub quick_links: Vec<QuickLinkExportItem>,
    pub app_shortcuts: Vec<AppShortcutExportItem>,
}

/// 网页快开导出项（仅含配置字段，不含运行时统计）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickLinkExportItem {
    pub name: String,
    pub url: String,
    pub aliases: Vec<String>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub sort_weight: i32,
}

/// 应用启动导出项（仅含配置字段，不含运行时统计）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppShortcutExportItem {
    pub name: String,
    pub app_path: Option<String>,
    pub app_identifier: Option<String>,
    pub aliases: Vec<String>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub hotkey: Option<String>,
    pub sort_weight: i32,
}

impl QuickLinkExportItem {
    /// 预览和实际导入使用同一冲突规则。
    pub fn conflicts_with(&self, existing: &super::QuickLink) -> bool {
        self.name.eq_ignore_ascii_case(&existing.name)
            && self.url.eq_ignore_ascii_case(&existing.url)
    }
}

impl AppShortcutExportItem {
    /// 名称相同，且标识或路径至少有一项存在并相同。
    pub fn conflicts_with(&self, existing: &super::AppShortcut) -> bool {
        let same = |left: &Option<String>, right: &Option<String>| {
            matches!((left, right), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
        };
        self.name.eq_ignore_ascii_case(&existing.name)
            && (same(&self.app_identifier, &existing.app_identifier)
                || same(&self.app_path, &existing.app_path))
    }
}

/// 导入冲突处理策略
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictStrategy {
    Skip,
    Overwrite,
    Duplicate,
}

/// 导入阶段只记录问题类型和上下文，界面根据当前语言展示。
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", content = "params", rename_all = "snake_case")]
pub enum ImportWarning {
    PlatformMismatch { source_platform: String, current_platform: &'static str },
    AppPathMissing { name: String, path: String },
    InvalidHotkey { name: String, hotkey: String },
    AppTargetRequired { name: String },
    AppImportFailed { name: String, error: String },
}

/// 导入结果
#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub quick_links: ImportCounts,
    pub app_shortcuts: ImportCounts,
    pub warnings: Vec<ImportWarning>,
}

/// 导入计数
#[derive(Debug, Clone, Serialize, Default)]
pub struct ImportCounts {
    pub imported: u32,
    pub skipped: u32,
    pub overwritten: u32,
    pub errors: u32,
}

/// 导入预览
#[derive(Debug, Clone, Serialize)]
pub struct ImportPreview {
    pub quick_links: Vec<ImportPreviewItem>,
    pub app_shortcuts: Vec<ImportPreviewItem>,
    pub total_quick_links: u32,
    pub total_app_shortcuts: u32,
    pub warnings: Vec<ImportWarning>,
}

/// 导入预览单项
#[derive(Debug, Clone, Serialize)]
pub struct ImportPreviewItem {
    pub name: String,
    pub action: String, // "new" | "conflict" | "skip"
    pub existing_name: Option<String>,
}
