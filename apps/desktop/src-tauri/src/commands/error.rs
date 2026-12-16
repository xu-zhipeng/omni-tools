use omni_core::AppError;
use serde::Serialize;
use serde_json::{json, Value};

pub type CommandResult<T> = Result<T, CommandError>;

/// 只有桌面边界知道翻译键，领域和应用服务只描述失败原因。
#[derive(Debug, Clone, Serialize)]
pub struct CommandError {
    message_key: &'static str,
    params: Value,
}

impl CommandError {
    pub fn new(message_key: &'static str, params: Value) -> Self {
        Self {
            message_key,
            params,
        }
    }

    pub fn detail(message_key: &'static str, error: impl std::fmt::Display) -> Self {
        Self::new(message_key, json!({ "detail": error.to_string() }))
    }
}

impl From<AppError> for CommandError {
    fn from(error: AppError) -> Self {
        use AppError::*;
        let (key, params) = match error {
            Required { field } => ("error.validation.required", json!({ "field": field })),
            MaxLength { field, max_length } => (
                "error.validation.max_length",
                json!({ "field": field, "max_length": max_length.to_string() }),
            ),
            HotkeyEmpty => ("error.validation.hotkey_empty", Value::Null),
            HotkeyMissingModifier => ("error.validation.hotkey_missing_modifier", Value::Null),
            HotkeyMissingKey => ("error.validation.hotkey_missing_key", Value::Null),
            AppTargetRequired => ("error.validation.app_target_required", Value::Null),
            IconFetchDisabled => ("error.quick_link.icon_fetch_disabled", Value::Null),
            NotFound { entity, id } => ("error.not_found", json!({ "entity": entity, "id": id })),
            Conflict { resource, message } => (
                "error.conflict",
                json!({ "resource": resource, "message": message }),
            ),
            HotkeyConflict { hotkey } => (
                "error.hotkey.internal_conflict",
                json!({ "hotkey": hotkey }),
            ),
            InvalidUrl { url } => ("error.invalid_url", json!({ "url": url })),
            InvalidAppPath { path } => ("error.invalid_app_path", json!({ "path": path })),
            PasteTargetMissing => ("error.paste.target_missing", Value::Null),
            PasteFocusTimeout => ("error.paste.focus_timeout", Value::Null),
            PermissionDenied { message } => {
                ("error.permission_denied", json!({ "message": message }))
            }
            ImageCacheRead(detail) => (
                "error.clipboard.cache_image_read_failed",
                json!({ "detail": detail }),
            ),
            ImageCacheWrite(detail) => (
                "error.clipboard.image_cache_save_failed",
                json!({ "detail": detail }),
            ),
            MissingImagePath => ("error.clipboard.image_path_missing", Value::Null),
            FetchPage(detail) => (
                "error.quick_link.fetch_page_failed",
                json!({ "detail": detail }),
            ),
            ReadPage(detail) => (
                "error.quick_link.read_page_failed",
                json!({ "detail": detail }),
            ),
            DownloadIcon(detail) => (
                "error.quick_link.download_icon_failed",
                json!({ "detail": detail }),
            ),
            SaveIcon(detail) => (
                "error.quick_link.save_icon_failed",
                json!({ "detail": detail }),
            ),
            PasteAccessibilityRequired => ("error.paste.accessibility", Value::Null),
            DatabaseUnavailable => ("error.database.connection_unavailable", Value::Null),
            HotkeyServiceUnavailable => ("error.hotkey.service_unavailable", Value::Null),
            Platform { message } => ("error.platform", json!({ "message": message })),
            Database { message } => ("error.database", json!({ "message": message })),
        };
        Self::new(key, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_hotkey_without_parsing_display_text() {
        let error = CommandError::from(AppError::hotkey_conflict("Command+Shift+V"));
        assert_eq!(
            json!(error),
            json!({
                "message_key": "error.hotkey.internal_conflict",
                "params": { "hotkey": "Command+Shift+V" }
            })
        );
    }

    #[test]
    fn serializes_validation_parameters() {
        let error = CommandError::from(AppError::MaxLength {
            field: "name",
            max_length: 80,
        });
        assert_eq!(error.message_key, "error.validation.max_length");
        assert_eq!(error.params, json!({ "field": "name", "max_length": "80" }));
    }
}
