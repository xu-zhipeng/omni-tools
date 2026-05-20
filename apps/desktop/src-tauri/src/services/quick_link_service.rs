use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use rusqlite::Connection;
use tracing::{debug, warn};

use omni_core::{
    validation::{normalize_url, validate_required_text},
    AppError, AppResult, ConflictStrategy, CreateQuickLinkInput, ImportCounts, QuickLink,
    QuickLinkExportItem, QuickLinkSettings, UpdateQuickLinkInput,
};
use omni_platform::UrlOpener;
use omni_storage::{icon_cache_dir, QuickLinkRepository};

pub struct QuickLinkService {
    url_opener: Box<dyn UrlOpener>,
}

impl QuickLinkService {
    pub fn new(url_opener: Box<dyn UrlOpener>) -> Self {
        Self { url_opener }
    }

    pub fn create(
        &self,
        connection: &Connection,
        input: CreateQuickLinkInput,
    ) -> AppResult<QuickLink> {
        validate_required_text("name", &input.name)?;
        let url = normalize_url(&input.url)?;

        let now = Utc::now();
        let item = QuickLink {
            id: generate_id(),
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
        };

        let repository = QuickLinkRepository::new(connection);
        repository.save(&item)?;
        debug!(id = %item.id, name = %item.name, "created quick link");

        Ok(item)
    }

    pub fn update(
        &self,
        connection: &Connection,
        id: &str,
        input: UpdateQuickLinkInput,
    ) -> AppResult<QuickLink> {
        let repository = QuickLinkRepository::new(connection);
        let mut existing = repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("quick link", id))?;

        if let Some(ref name) = input.name {
            validate_required_text("name", name)?;
            existing.name = name.trim().to_string();
        }

        if let Some(ref raw_url) = input.url {
            existing.url = normalize_url(raw_url)?;
        }

        if let Some(ref icon_path) = input.icon_path {
            existing.icon_path = Some(icon_path.clone());
        }

        if let Some(ref aliases) = input.aliases {
            existing.aliases = aliases.clone();
        }

        if let Some(ref group) = input.group {
            existing.group = if group.trim().is_empty() {
                None
            } else {
                Some(group.trim().to_string())
            };
        }

        if let Some(ref description) = input.description {
            existing.description = if description.trim().is_empty() {
                None
            } else {
                Some(description.trim().to_string())
            };
        }

        if let Some(enabled) = input.enabled {
            existing.enabled = enabled;
        }

        if let Some(sort_weight) = input.sort_weight {
            existing.sort_weight = sort_weight;
        }

        existing.updated_at = Utc::now();
        repository.save(&existing)?;
        debug!(id = %existing.id, "updated quick link");

        Ok(existing)
    }

    pub fn delete(&self, connection: &Connection, id: &str) -> AppResult<()> {
        let repository = QuickLinkRepository::new(connection);

        // 获取旧图标路径，在删库前先拿到
        let old_icon = repository
            .find_by_id(id)?
            .and_then(|item| item.icon_path);

        repository.delete_by_id(id)?;

        // 清理不再被引用的图标缓存文件
        if let Some(ref path) = old_icon {
            let remaining = repository.count_by_icon_path(path)?;
            if remaining == 0 {
                let _ = std::fs::remove_file(path);
            }
        }

        debug!(id = %id, "deleted quick link");
        Ok(())
    }

    #[allow(dead_code)]
    pub fn get(&self, connection: &Connection, id: &str) -> AppResult<QuickLink> {
        let repository = QuickLinkRepository::new(connection);
        repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("quick link", id))
    }

    pub fn list(
        &self,
        connection: &Connection,
        query: Option<&str>,
        group: Option<&str>,
        enabled_only: bool,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<QuickLink>> {
        let repository = QuickLinkRepository::new(connection);
        repository.search(query, group, enabled_only, limit, offset)
    }

    pub fn list_all(&self, connection: &Connection) -> AppResult<Vec<QuickLink>> {
        let repository = QuickLinkRepository::new(connection);
        repository.list_all()
    }

    pub fn open(
        &self,
        connection: &Connection,
        id: &str,
        settings: &QuickLinkSettings,
    ) -> AppResult<QuickLink> {
        let repository = QuickLinkRepository::new(connection);
        let item = repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("quick link", id))?;

        self.url_opener.open_url(&item.url)?;

        repository.record_opened(id, Utc::now())?;
        debug!(id = %id, url = %item.url, "opened quick link");

        // Auto-fetch icon on open if enabled and no icon yet
        if settings.auto_fetch_icon && item.icon_path.is_none() {
            if let Ok(Some(icon_path)) = try_fetch_icon(&item.url) {
                let mut updated = item.clone();
                updated.icon_path = Some(icon_path);
                updated.updated_at = Utc::now();
                let _ = repository.save(&updated);
                debug!(id = %id, "auto-fetched icon on open");
                return repository
                    .find_by_id(id)?
                    .ok_or_else(|| AppError::not_found("quick link", id));
            }
        }

        // Re-read to get updated stats
        repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("quick link", id))
    }

    pub fn fetch_icon(
        &self,
        connection: &Connection,
        id: &str,
        settings: &QuickLinkSettings,
    ) -> AppResult<QuickLink> {
        if !settings.auto_fetch_icon {
            return Err(AppError::validation("icon", "自动获取图标已关闭"));
        }

        let repository = QuickLinkRepository::new(connection);
        let item = repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("quick link", id))?;

        match try_fetch_icon(&item.url) {
            Ok(Some(icon_path)) => {
                let old_icon_path = item.icon_path.clone();
                let mut updated = item;
                updated.icon_path = Some(icon_path);
                updated.updated_at = Utc::now();
                repository.save(&updated)?;

                // 图标路径变更时清理旧缓存文件
                if let Some(ref old_path) = old_icon_path {
                    if updated.icon_path.as_deref() != Some(old_path) {
                        let remaining = repository.count_by_icon_path(old_path)?;
                        if remaining == 0 {
                            let _ = std::fs::remove_file(old_path);
                        }
                    }
                }

                debug!(id = %updated.id, "icon fetched and saved");
                Ok(updated)
            }
            Ok(None) => {
                debug!(id = %id, "no icon found");
                Ok(item)
            }
            Err(error) => {
                warn!(%error, url = %item.url, "icon fetch failed");
                Ok(item) // Failure is non-blocking
            }
        }
    }

    pub fn export_all(&self, connection: &Connection) -> AppResult<Vec<QuickLinkExportItem>> {
        let repository = QuickLinkRepository::new(connection);
        let items = repository.list_all()?;
        Ok(items
            .into_iter()
            .map(|item| QuickLinkExportItem {
                name: item.name,
                url: item.url,
                aliases: item.aliases,
                group: item.group,
                description: item.description,
                enabled: item.enabled,
                sort_weight: item.sort_weight,
            })
            .collect())
    }

    pub fn import_items(
        &self,
        connection: &Connection,
        items: Vec<QuickLinkExportItem>,
        strategy: &ConflictStrategy,
    ) -> AppResult<ImportCounts> {
        let repository = QuickLinkRepository::new(connection);
        let existing = repository.list_all()?;
        let mut counts = ImportCounts::default();

        for item in items {
            // 重复检测：name + url 完全相同
            let duplicate = existing.iter().find(|e| {
                e.name.eq_ignore_ascii_case(&item.name)
                    && e.url.eq_ignore_ascii_case(&item.url)
            });

            match (duplicate, strategy) {
                (Some(_), ConflictStrategy::Skip) => {
                    counts.skipped += 1;
                    continue;
                }
                (Some(existing_item), ConflictStrategy::Overwrite) => {
                    // 更新已有项
                    let now = Utc::now();
                    let mut updated = existing_item.clone();
                    updated.name = item.name;
                    updated.url = item.url;
                    updated.aliases = item.aliases;
                    updated.group = item.group;
                    updated.description = item.description;
                    updated.enabled = item.enabled;
                    updated.sort_weight = item.sort_weight;
                    updated.updated_at = now;
                    repository.save(&updated)?;
                    counts.overwritten += 1;
                }
                _ => {
                    // Duplicate 或无冲突：创建新项
                    match self.create(
                        connection,
                        CreateQuickLinkInput {
                            name: item.name.clone(),
                            url: item.url.clone(),
                            icon_path: None,
                            aliases: item.aliases.clone(),
                            group: item.group.clone(),
                            description: item.description.clone(),
                            enabled: item.enabled,
                            sort_weight: item.sort_weight,
                        },
                    ) {
                        Ok(_) => counts.imported += 1,
                        Err(e) => {
                            warn!(%e, name = %item.name, "import quick link failed");
                            counts.errors += 1;
                        }
                    }
                }
            }
        }

        Ok(counts)
    }
}

fn try_fetch_icon(page_url: &str) -> AppResult<Option<String>> {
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
        return download_and_cache_icon(&icon_url);
    }

    // Fallback to /favicon.ico
    let favicon_url = format!("{origin}/favicon.ico");
    download_and_cache_icon(&favicon_url)
}

fn extract_icon_url(html: &str, origin: &str) -> Option<String> {
    let lower = html.to_lowercase();

    // Search for common icon link patterns in order of preference
    let patterns = [
        "apple-touch-icon",
        "icon",
        "shortcut icon",
    ];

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

fn download_and_cache_icon(icon_url: &str) -> AppResult<Option<String>> {
    let cache_dir = icon_cache_dir()?;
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

fn generate_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("ql_{nanos:x}")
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
        let result = extract_href_from_tag("<link rel=\"icon\" href=\"https://example.com/favicon.ico\">");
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

    #[test]
    fn should_generate_unique_ids() {
        let id1 = generate_id();
        std::thread::sleep(std::time::Duration::from_millis(1));
        let id2 = generate_id();
        assert_ne!(id1, id2);
    }
}
