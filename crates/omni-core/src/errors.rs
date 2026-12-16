use thiserror::Error;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AppError {
    #[error("字段 `{field}` 不能为空")]
    Required { field: &'static str },

    #[error("字段 `{field}` 长度不能超过 {max_length} 个字符")]
    MaxLength { field: &'static str, max_length: usize },

    #[error("快捷键不能为空")]
    HotkeyEmpty,

    #[error("快捷键至少需要一个修饰键")]
    HotkeyMissingModifier,

    #[error("快捷键至少需要一个非修饰键作为主键")]
    HotkeyMissingKey,

    #[error("应用路径和平台标识不能同时为空")]
    AppTargetRequired,

    #[error("自动获取图标已关闭")]
    IconFetchDisabled,

    #[error("内容已复制，未找到原应用，请手动按 ⌘V 粘贴。")]
    PasteTargetMissing,

    #[error("内容已复制，原应用未恢复焦点。请切回原输入框按 ⌘V 粘贴。")]
    PasteFocusTimeout,

    #[error("未找到 {entity}：{id}")]
    NotFound { entity: &'static str, id: String },

    #[error("资源冲突：{resource}，{message}")]
    Conflict { resource: &'static str, message: String },

    #[error("快捷键 `{hotkey}` 存在应用内部冲突")]
    HotkeyConflict { hotkey: String },

    #[error("URL 无效：{url}")]
    InvalidUrl { url: String },

    #[error("应用路径无效：{path}")]
    InvalidAppPath { path: String },

    #[error("权限不足：{message}")]
    PermissionDenied { message: String },

    #[error("读取缓存图片失败：{0}")]
    ImageCacheRead(String),

    #[error("保存剪切板图片缓存失败：{0}")]
    ImageCacheWrite(String),

    #[error("图片项缺少缓存文件路径")]
    MissingImagePath,

    #[error("获取网页失败：{0}")]
    FetchPage(String),

    #[error("读取网页内容失败：{0}")]
    ReadPage(String),

    #[error("下载图标失败：{0}")]
    DownloadIcon(String),

    #[error("保存图标文件失败：{0}")]
    SaveIcon(String),

    #[error("内容已复制。请在“系统设置 → 隐私与安全性 → 辅助功能”中允许 Omni Tools，然后重试。")]
    PasteAccessibilityRequired,

    #[error("数据库连接状态异常")]
    DatabaseUnavailable,

    #[error("快捷键服务状态异常")]
    HotkeyServiceUnavailable,

    #[error("平台能力失败：{message}")]
    Platform { message: String },

    #[error("数据库错误：{message}")]
    Database { message: String },
}

impl AppError {
    pub fn conflict(resource: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            resource,
            message: message.into(),
        }
    }

    pub fn hotkey_conflict(hotkey: impl Into<String>) -> Self {
        Self::HotkeyConflict {
            hotkey: hotkey.into(),
        }
    }

    pub fn platform(message: impl Into<String>) -> Self {
        Self::Platform {
            message: message.into(),
        }
    }

    pub fn database(message: impl Into<String>) -> Self {
        Self::Database {
            message: message.into(),
        }
    }

    pub fn permission_denied(message: impl Into<String>) -> Self {
        Self::PermissionDenied {
            message: message.into(),
        }
    }

    pub fn not_found(entity: &'static str, id: impl Into<String>) -> Self {
        Self::NotFound {
            entity,
            id: id.into(),
        }
    }
}
