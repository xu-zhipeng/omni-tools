use omni_core::{AppError, AppResult};
use std::io::Read;
use std::path::Path;

pub fn fetch_favicon(page_url: &str, cache_dir: &Path) -> AppResult<Option<String>> {
    let parsed = url::Url::parse(page_url).map_err(|_| AppError::InvalidUrl {
        url: page_url.to_string(),
    })?;
    let origin = format!("{}://{}", parsed.scheme(), parsed.host_str().unwrap_or(""));

    // Fetch the page HTML with timeout
    let response = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(3))
        .timeout_read(std::time::Duration::from_secs(5))
        .build()
        .get(page_url)
        .set("User-Agent", "Omni Tools/0.1 (favicon fetcher)")
        .call()
        .map_err(|error| AppError::platform(format!("获取网页失败：{error}")))?;

    let mut html = String::new();
    response
        .into_reader()
        .take(256 * 1024) // Limit HTML read to 256KB
        .read_to_string(&mut html)
        .map_err(|error| AppError::platform(format!("读取网页内容失败：{error}")))?;

    // Try to find icon URL from HTML
    if let Some(icon_url) = extract_icon_url(&html, &origin) {
        return download_and_cache_icon(&icon_url, cache_dir);
    }

    // Fallback to /favicon.ico
    let favicon_url = format!("{origin}/favicon.ico");
    download_and_cache_icon(&favicon_url, cache_dir)
}

fn extract_icon_url(html: &str, origin: &str) -> Option<String> {
    let lower = html.to_lowercase();

    // Search for common icon link patterns in order of preference
    let patterns = ["apple-touch-icon", "icon", "shortcut icon"];

    for pattern in &patterns {
        if let Some(href) = find_link_href(&lower, pattern) {
            return Some(resolve_url(href.trim(), origin));
        }
    }

    None
}

fn find_link_href(html: &str, rel_value: &str) -> Option<String> {
    // Find <link ... rel="<rel_value>" ... href="<url>" ... >
    let search_rel = format!("rel=\"{rel_value}\"");
    let search_rel_alt = format!("rel='{rel_value}'");

    // Look for link tags containing the rel value
    let mut remaining = html;
    while let Some(link_start) = remaining.find("<link") {
        let link_segment = &remaining[link_start..];
        let link_end = link_segment.find('>')?;
        let link_tag = &link_segment[..=link_end];

        let is_match = link_tag.to_lowercase().contains(&search_rel)
            || link_tag.to_lowercase().contains(&search_rel_alt);

        if is_match {
            // Extract href
            if let Some(href) = extract_href_from_tag(link_tag) {
                return Some(href);
            }
        }

        remaining = &link_segment[link_end..];
    }

    None
}

fn extract_href_from_tag(tag: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let href_pos = lower.find("href=")?;
    let after_href = &tag[href_pos + 5..];

    let delimiter = after_href.chars().next()?;
    if delimiter != '"' && delimiter != '\'' {
        // Unquoted value
        let end = after_href
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(after_href.len());
        return Some(after_href[..end].to_string());
    }

    // Quoted value
    let value_start = 1; // skip opening quote
    let value_end = after_href[value_start..].find(delimiter)?;
    Some(after_href[value_start..value_start + value_end].to_string())
}

fn resolve_url(href: &str, origin: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        href.to_string()
    } else if href.starts_with("//") {
        format!("https:{href}")
    } else if href.starts_with('/') {
        format!("{origin}{href}")
    } else {
        format!("{origin}/{href}")
    }
}

fn download_and_cache_icon(icon_url: &str, cache_dir: &Path) -> AppResult<Option<String>> {
    let filename = hash_filename(icon_url);
    let file_path = cache_dir.join(&filename);

    // Skip if already cached
    if file_path.exists() {
        return Ok(Some(file_path.to_string_lossy().into_owned()));
    }

    let response = match ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(2))
        .timeout_read(std::time::Duration::from_secs(3))
        .build()
        .get(icon_url)
        .set("User-Agent", "Omni Tools/0.1 (favicon fetcher)")
        .call()
    {
        Ok(resp) => resp,
        Err(_) => return Ok(None),
    };

    let mut data = Vec::new();
    response
        .into_reader()
        .take(512 * 1024) // Max 512KB for icon
        .read_to_end(&mut data)
        .map_err(|error| AppError::platform(format!("下载图标失败：{error}")))?;

    if data.is_empty() {
        return Ok(None);
    }

    std::fs::write(&file_path, &data)
        .map_err(|error| AppError::platform(format!("保存图标文件失败：{error}")))?;

    Ok(Some(file_path.to_string_lossy().into_owned()))
}

fn hash_filename(input: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    input.hash(&mut hasher);
    let hash = hasher.finish();
    format!("favicon_{hash:x}.ico")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_resolve_absolute_url() {
        assert_eq!(
            resolve_url("https://example.com/icon.png", "https://site.com"),
            "https://example.com/icon.png"
        );
    }

    #[test]
    fn should_resolve_protocol_relative_url() {
        assert_eq!(
            resolve_url("//cdn.example.com/favicon.ico", "https://site.com"),
            "https://cdn.example.com/favicon.ico"
        );
    }

    #[test]
    fn should_resolve_path_relative_url() {
        assert_eq!(
            resolve_url("/favicon.ico", "https://example.com"),
            "https://example.com/favicon.ico"
        );
    }

    #[test]
    fn should_resolve_relative_url() {
        assert_eq!(
            resolve_url("static/icon.png", "https://example.com"),
            "https://example.com/static/icon.png"
        );
    }

    #[test]
    fn should_extract_href_from_tag_double_quoted() {
        let result =
            extract_href_from_tag("<link rel=\"icon\" href=\"https://example.com/favicon.ico\">");
        assert_eq!(result.as_deref(), Some("https://example.com/favicon.ico"));
    }

    #[test]
    fn should_extract_icon_url_from_html() {
        let html = r#"<html><head><link rel="icon" href="/favicon.ico"></head></html>"#;
        let result = extract_icon_url(html, "https://example.com");
        assert_eq!(result.as_deref(), Some("https://example.com/favicon.ico"));
    }

    #[test]
    fn should_prefer_apple_touch_icon() {
        let html = r#"<link rel="apple-touch-icon" href="/apple.png"><link rel="icon" href="/favicon.ico">"#;
        let result = extract_icon_url(html, "https://example.com");
        assert_eq!(result.as_deref(), Some("https://example.com/apple.png"));
    }
}
