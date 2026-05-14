use std::path::Path;

use url::Url;

use crate::errors::{AppError, AppResult};

pub fn normalize_url(input: &str) -> AppResult<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("url", "URL 不能为空"));
    }

    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };

    match Url::parse(&normalized) {
        Ok(parsed) if parsed.scheme() == "http" || parsed.scheme() == "https" => Ok(normalized),
        _ => Err(AppError::InvalidUrl {
            url: input.to_string(),
        }),
    }
}

pub fn validate_required_text(field: &'static str, value: &str) -> AppResult<()> {
    if value.trim().is_empty() {
        return Err(AppError::validation(field, "不能为空"));
    }

    Ok(())
}

pub fn validate_text_length(field: &'static str, value: &str, max_length: usize) -> AppResult<()> {
    if value.chars().count() > max_length {
        return Err(AppError::validation(
            field,
            format!("长度不能超过 {max_length} 个字符"),
        ));
    }

    Ok(())
}

pub fn contains_sensitive_keyword(content: &str, keywords: &[String]) -> bool {
    let normalized_content = content.to_ascii_lowercase();
    keywords
        .iter()
        .map(|keyword| keyword.trim().to_ascii_lowercase())
        .filter(|keyword| !keyword.is_empty())
        .any(|keyword| normalized_content.contains(&keyword))
}

pub fn validate_hotkey_format(input: &str) -> AppResult<()> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("hotkey", "快捷键不能为空"));
    }

    let parts: Vec<&str> = trimmed
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();

    if parts.len() < 2 {
        return Err(AppError::validation(
            "hotkey",
            "快捷键至少需要一个修饰键和一个主键",
        ));
    }

    Ok(())
}

pub fn validate_app_target(app_path: Option<&str>, app_identifier: Option<&str>) -> AppResult<()> {
    let normalized_path = app_path.map(str::trim).filter(|value| !value.is_empty());
    let normalized_identifier = app_identifier
        .map(str::trim)
        .filter(|value| !value.is_empty());

    if normalized_path.is_none() && normalized_identifier.is_none() {
        return Err(AppError::validation(
            "app_target",
            "应用路径和平台标识不能同时为空",
        ));
    }

    if let Some(path) = normalized_path {
        if !Path::new(path).exists() {
            return Err(AppError::InvalidAppPath {
                path: path.to_string(),
            });
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        contains_sensitive_keyword, normalize_url, validate_hotkey_format, validate_text_length,
    };

    #[test]
    fn should_complete_https_for_url_without_scheme() {
        let normalized = normalize_url("example.com/docs").expect("url should be normalized");
        assert_eq!(normalized, "https://example.com/docs");
    }

    #[test]
    fn should_keep_existing_http_scheme() {
        let normalized = normalize_url("http://example.com").expect("url should stay valid");
        assert_eq!(normalized, "http://example.com");
    }

    #[test]
    fn should_detect_sensitive_keyword_case_insensitively() {
        let matched = contains_sensitive_keyword(
            "Authorization Token: abc123",
            &["token".to_string(), "password".to_string()],
        );
        assert!(matched);
    }

    #[test]
    fn should_reject_invalid_hotkey_without_modifier() {
        let error = validate_hotkey_format("Space").expect_err("hotkey should be invalid");
        assert!(error.to_string().contains("快捷键至少需要一个修饰键"));
    }

    #[test]
    fn should_reject_text_longer_than_limit() {
        let error =
            validate_text_length("content", "123456", 5).expect_err("text should be too long");
        assert!(error.to_string().contains("长度不能超过 5 个字符"));
    }
}
