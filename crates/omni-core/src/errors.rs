use thiserror::Error;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AppError {
    #[error("字段 `{field}` 校验失败：{message}")]
    Validation { field: &'static str, message: String },

    #[error("未找到 {entity}：{id}")]
    NotFound { entity: &'static str, id: String },

    #[error("资源冲突：{resource}，{message}")]
    Conflict { resource: &'static str, message: String },

    #[error("快捷键冲突：{message}")]
    HotkeyConflict { message: String },

    #[error("URL 无效：{url}")]
    InvalidUrl { url: String },

    #[error("应用路径无效：{path}")]
    InvalidAppPath { path: String },

    #[error("权限不足：{message}")]
    PermissionDenied { message: String },

    #[error("平台能力失败：{message}")]
    Platform { message: String },

    #[error("数据库错误：{message}")]
    Database { message: String },
}

impl AppError {
    pub fn validation(field: &'static str, message: impl Into<String>) -> Self {
        Self::Validation {
            field,
            message: message.into(),
        }
    }

    pub fn conflict(resource: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            resource,
            message: message.into(),
        }
    }

    pub fn hotkey_conflict(message: impl Into<String>) -> Self {
        Self::HotkeyConflict {
            message: message.into(),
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
