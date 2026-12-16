use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Duration, Utc};
use rusqlite::Connection;
use tracing::{debug, warn};

use omni_core::{
    hash_bytes, hash_sha256, AppError, AppResult, ClipboardContentType, ClipboardItem,
    ClipboardSettings,
};
use omni_platform::{ClipboardAdapter, PasteAdapter};
use omni_storage::ClipboardRepository;

pub struct ClipboardService {
    adapter: Box<dyn ClipboardAdapter>,
    paste_adapter: Box<dyn PasteAdapter>,
    paused: AtomicBool,
    last_written_hash: Mutex<Option<String>>,
    cache_dir: PathBuf,
}

impl ClipboardService {
    pub fn new(
        adapter: Box<dyn ClipboardAdapter>,
        paste_adapter: Box<dyn PasteAdapter>,
        cache_dir: PathBuf,
    ) -> Self {
        Self {
            adapter,
            paste_adapter,
            paused: AtomicBool::new(false),
            last_written_hash: Mutex::new(None),
            cache_dir,
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
        debug!(paused, "clipboard recording state changed");
    }

    pub fn current_change_token(&self) -> AppResult<Option<String>> {
        self.adapter.current_change_token()
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    fn is_last_written(&self, hash: &str) -> bool {
        let last_written = self.last_written_hash.lock().unwrap();
        last_written.as_deref() == Some(hash)
    }

    /// Reads the system clipboard and records the content if it's new.
    /// 先处理文本（仅新文本直接返回以避免双记录），
    /// 再处理图片（确保截图的图片不被残留文本阻塞）。
    pub fn record_if_new(
        &self,
        connection: &Connection,
        settings: &ClipboardSettings,
    ) -> AppResult<Option<ClipboardItem>> {
        if !settings.enabled || self.is_paused() {
            return Ok(None);
        }

        let now = Utc::now();
        let repository = ClipboardRepository::new(connection);

        // --- Try text first ---
        let mut recorded_text = None::<ClipboardItem>;

        if let Some(mut content) = self.adapter.read_text()? {
            let trimmed = content.trim().to_string();
            if !trimmed.is_empty() {
                // Length check
                let char_count = trimmed.chars().count();
                if char_count > settings.max_text_length {
                    content = trimmed.chars().take(settings.max_text_length).collect();
                } else {
                    content = trimmed;
                }

                let content_hash = hash_sha256(&content);

                // 自写内容 → 不记录文本，继续检查图片
                if !self.is_last_written(&content_hash) {
                    // 检查是否已存在
                    if let Some(mut existing) = repository.find_by_hash(&content_hash)? {
                        existing.use_count += 1;
                        existing.updated_at = now;
                        existing.last_used_at = Some(now);
                        repository.upsert(&existing)?;
                        debug!(id = %existing.id, use_count = existing.use_count, "updated existing clipboard item");
                        recorded_text = Some(existing);
                    } else {
                        // 新文本 → 记录并直接返回（一次 clipboard 变化最多一条记录）
                        let content_type = detect_content_type(&content);
                        let preview = generate_preview(&content);
                        let id = generate_id();

                        let item = ClipboardItem {
                            id,
                            content_type,
                            content,
                            content_hash,
                            preview,
                            image_path: None,
                            source_app: None,
                            is_favorite: false,
                            created_at: now,
                            updated_at: now,
                            last_used_at: Some(now),
                            use_count: 1,
                        };

                        repository.upsert(&item)?;
                        debug!(id = %item.id, "recorded new clipboard item");
                        return Ok(Some(item));
                    }
                }
            }
        }

        // --- Try image ---
        let image_data = match self.adapter.read_image()? {
            Some(data) if !data.is_empty() => data,
            _ => {
                // 没有图片，返回文本记录结果（可能有已更新的重复文本，也可能 None）
                return Ok(recorded_text);
            }
        };

        let image_hash = hash_bytes(&image_data);

        // Skip self-written image
        if self.is_last_written(&image_hash) {
            return Ok(recorded_text);
        }

        // Check existing
        if let Some(mut existing) = repository.find_by_hash(&image_hash)? {
            existing.use_count += 1;
            existing.updated_at = now;
            existing.last_used_at = Some(now);
            repository.upsert(&existing)?;
            debug!(id = %existing.id, use_count = existing.use_count, "updated existing clipboard image");
            return Ok(Some(existing));
        }

        // Save image to cache
        let image_path = save_clipboard_image(&image_data, &self.cache_dir, &image_hash)?;

        let id = generate_id();
        let item = ClipboardItem {
            id,
            content_type: ClipboardContentType::Image,
            content: image_hash.clone(),
            content_hash: image_hash,
            preview: "[图片]".to_string(),
            image_path: Some(image_path),
            source_app: None,
            is_favorite: false,
            created_at: now,
            updated_at: now,
            last_used_at: Some(now),
            use_count: 1,
        };

        repository.upsert(&item)?;
        debug!(id = %item.id, "recorded new clipboard image");

        Ok(Some(item))
    }

    pub fn list_items(
        &self,
        connection: &Connection,
        query: Option<&str>,
        content_type: Option<ClipboardContentType>,
        favorite_only: bool,
        time_range: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<ClipboardItem>> {
        let repository = ClipboardRepository::new(connection);
        let since = time_range.and_then(resolve_time_range);
        repository.search(query, content_type, favorite_only, since.as_deref(), limit, offset)
    }

    pub fn copy_item(&self, connection: &Connection, item_id: &str) -> AppResult<ClipboardItem> {
        let item = self.find_item_or_error(connection, item_id)?;

        if item.content_type == ClipboardContentType::Image {
            // 图片项：从缓存文件读取并写入系统剪切板
            if let Some(ref img_path) = item.image_path {
                let image_data = std::fs::read(img_path)
                    .map_err(|e| AppError::platform(format!("读取缓存图片失败：{e}")))?;
                self.adapter.write_image(&image_data)?;
            } else {
                return Err(AppError::platform("图片项缺少缓存文件路径"));
            }
        } else {
            self.adapter.write_text(&item.content)?;
        }

        // Mark as self-written to avoid re-recording
        let hash = item.content_hash.clone();
        {
            let mut last_written = self.last_written_hash.lock().unwrap();
            *last_written = Some(hash);
        }

        // Update use stats
        let repository = ClipboardRepository::new(connection);
        let mut updated = item.clone();
        updated.use_count += 1;
        updated.last_used_at = Some(Utc::now());
        updated.updated_at = Utc::now();
        repository.upsert(&updated)?;

        Ok(updated)
    }

    pub fn copy_and_paste(
        &self,
        connection: MutexGuard<'_, Connection>,
        item_id: &str,
    ) -> AppResult<ClipboardItem> {
        let item = self.copy_item(&connection, item_id)?;
        // 等待目标应用恢复焦点期间，允许搜索和剪切板监听继续访问数据库。
        drop(connection);

        if let Err(error) = self.paste_adapter.paste() {
            warn!(%error, "auto paste failed, but item was copied to clipboard");
            return Err(error);
        }

        Ok(item)
    }

    pub fn toggle_favorite(&self, connection: &Connection, item_id: &str) -> AppResult<bool> {
        let item = self.find_item_or_error(connection, item_id)?;
        let new_state = !item.is_favorite;

        let repository = ClipboardRepository::new(connection);
        repository.set_favorite(item_id, new_state)?;

        Ok(new_state)
    }

    pub fn delete_item(&self, connection: &Connection, item_id: &str) -> AppResult<()> {
        let repository = ClipboardRepository::new(connection);
        // 先查找图片路径以便删除缓存文件
        if let Ok(item) = repository.list_recent(1000) {
            if let Some(found) = item.iter().find(|i| i.id == item_id) {
                if let Some(ref img_path) = found.image_path {
                    let _ = std::fs::remove_file(img_path);
                }
            }
        }
        repository.delete_by_id(item_id)?;
        debug!(id = %item_id, "deleted clipboard item");
        Ok(())
    }

    pub fn clear_all(&self, connection: &Connection) -> AppResult<()> {
        let repository = ClipboardRepository::new(connection);
        // 先清理缓存图片文件，再删除数据库记录
        for path in repository.list_image_paths()? {
            let _ = std::fs::remove_file(&path);
        }
        repository.clear_all()?;
        debug!("cleared all clipboard history");
        Ok(())
    }

    pub fn clear_non_favorite(&self, connection: &Connection) -> AppResult<()> {
        let repository = ClipboardRepository::new(connection);
        // 先清理非收藏项的缓存图片文件
        for path in repository.list_non_favorite_image_paths()? {
            let _ = std::fs::remove_file(&path);
        }
        repository.clear_non_favorite()?;
        debug!("cleared non-favorite clipboard history");
        Ok(())
    }

    pub fn run_cleanup(
        &self,
        connection: &Connection,
        settings: &ClipboardSettings,
    ) -> AppResult<(usize, usize)> {
        let repository = ClipboardRepository::new(connection);
        let expired = repository.cleanup_expired_non_favorite(settings.retention_days)?;
        let trimmed = repository.trim_non_favorite_to_max_records(settings.max_records)?;

        // 清理孤立的图片缓存文件（数据库中已不存在的）
        if expired > 0 || trimmed > 0 {
            if let Ok(remaining) = repository.list_image_paths() {
                let remaining_set: std::collections::HashSet<_> =
                    remaining.into_iter().collect();
                if let Ok(entries) = std::fs::read_dir(&self.cache_dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        let path_str = path.to_string_lossy().into_owned();
                        if path_str.ends_with(".png") && !remaining_set.contains(&path_str) {
                            let _ = std::fs::remove_file(&path);
                        }
                    }
                }
            }
        }

        debug!(expired, trimmed, "clipboard cleanup completed");
        Ok((expired, trimmed))
    }

    fn find_item_or_error(&self, connection: &Connection, item_id: &str) -> AppResult<ClipboardItem> {
        let repository = ClipboardRepository::new(connection);
        // Search through recent items to find by id
        // We use a reasonable limit since ids are typically recent
        let items = repository.list_recent(1000)?;
        items
            .into_iter()
            .find(|item| item.id == item_id)
            .ok_or_else(|| omni_core::AppError::not_found("clipboard item", item_id))
    }
}

fn detect_content_type(content: &str) -> ClipboardContentType {
    let trimmed = content.trim();

    // URL detection
    if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && trimmed.len() < 2048
        && url::Url::parse(trimmed).is_ok()
    {
        return ClipboardContentType::Url;
    }

    // Code detection: contains common code patterns
    if looks_like_code(trimmed) {
        return ClipboardContentType::Code;
    }

    ClipboardContentType::Text
}

fn looks_like_code(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().take(10).collect();
    if lines.len() < 2 {
        return false;
    }

    let code_indicators: &[&str] = &[
        "{", "}", ";", "fn ", "function ", "def ", "class ",
        "import ", "from ", "const ", "let ", "var ", "public ",
        "private ", "impl ", "struct ", "use ", "mod ",
    ];

    let mut score = 0u32;
    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        for indicator in code_indicators {
            if trimmed.contains(indicator) {
                score += 1;
            }
        }
        // Lines with indentation are common in code
        if line.starts_with(' ') || line.starts_with('\t') {
            score += 1;
        }
    }

    score >= 3
}

fn generate_preview(content: &str) -> String {
    let max_len = 150usize;
    let single_line: String = content
        .chars()
        .take(max_len + 50) // Read extra to detect truncation
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();

    let trimmed = single_line.trim();
    if trimmed.chars().count() <= max_len {
        trimmed.to_string()
    } else {
        trimmed.chars().take(max_len).collect::<String>() + "…"
    }
}

fn generate_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("clip_{nanos:x}")
}

/// 保存剪切板图片字节到缓存目录，返回保存后的文件路径。
fn save_clipboard_image(data: &[u8], cache_dir: &std::path::Path, hash: &str) -> AppResult<String> {
    let filename = format!("{hash}.png");
    let output_path = cache_dir.join(&filename);

    if output_path.exists() {
        return Ok(output_path.to_string_lossy().into_owned());
    }

    std::fs::write(&output_path, data).map_err(|e| {
        AppError::platform(format!("保存剪切板图片缓存失败：{e}"))
    })?;

    Ok(output_path.to_string_lossy().into_owned())
}

fn resolve_time_range(range: &str) -> Option<String> {
    let now = Utc::now();
    let since = match range {
        "today" => now.date_naive().and_hms_opt(0, 0, 0).map(|dt| dt.and_utc()),
        "7days" => Some(now - Duration::days(7)),
        "30days" => Some(now - Duration::days(30)),
        _ => None,
    };
    since.map(|dt| dt.to_rfc3339())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_denied_keeps_copy_and_reports_error() {
        struct TextClipboard;

        impl ClipboardAdapter for TextClipboard {
            fn read_text(&self) -> AppResult<Option<String>> {
                Ok(Some("sample".into()))
            }

            fn write_text(&self, text: &str) -> AppResult<()> {
                assert_eq!(text, "sample");
                Ok(())
            }

            fn current_change_token(&self) -> AppResult<Option<String>> {
                Ok(None)
            }
        }

        struct DeniedPaste(std::sync::Arc<Mutex<Connection>>);

        impl PasteAdapter for DeniedPaste {
            fn paste(&self) -> AppResult<()> {
                assert!(self.0.try_lock().is_ok(), "粘贴时不应占用数据库锁");
                Err(AppError::permission_denied("缺少辅助功能权限"))
            }
        }

        let connection = std::sync::Arc::new(Mutex::new(
            omni_storage::open_in_memory_database().unwrap(),
        ));
        let service = ClipboardService::new(
            Box::new(TextClipboard),
            Box::new(DeniedPaste(connection.clone())),
            PathBuf::new(),
        );
        let db = connection.lock().unwrap();
        let item = service
            .record_if_new(&db, &ClipboardSettings::default())
            .unwrap()
            .unwrap();

        assert!(matches!(
            service.copy_and_paste(db, &item.id),
            Err(AppError::PermissionDenied { .. })
        ));
        assert!(service.is_last_written(&item.content_hash));
        assert!(service.copy_item(&connection.lock().unwrap(), &item.id).is_ok());
    }

    #[test]
    fn should_detect_url_content_type() {
        assert_eq!(
            detect_content_type("https://example.com/path"),
            ClipboardContentType::Url
        );
        assert_eq!(
            detect_content_type("http://localhost:3000"),
            ClipboardContentType::Url
        );
    }

    #[test]
    fn should_detect_code_content_type() {
        let code = "fn main() {\n    println!(\"hello\");\n}";
        assert_eq!(detect_content_type(code), ClipboardContentType::Code);
    }

    #[test]
    fn should_default_to_text() {
        assert_eq!(
            detect_content_type("hello world"),
            ClipboardContentType::Text
        );
    }

    #[test]
    fn should_generate_short_preview() {
        let preview = generate_preview("hello world");
        assert_eq!(preview, "hello world");
    }

    #[test]
    fn should_truncate_long_content_in_preview() {
        let long_text = "a".repeat(200);
        let preview = generate_preview(&long_text);
        assert!(preview.chars().count() <= 151); // 150 + '…'
        assert!(preview.ends_with('…'));
    }

    #[test]
    fn should_replace_newlines_in_preview() {
        let preview = generate_preview("hello\nworld\r\nfoo");
        assert_eq!(preview, "hello world  foo");
    }

    #[test]
    fn should_generate_unique_ids() {
        let id1 = generate_id();
        std::thread::sleep(std::time::Duration::from_millis(1));
        let id2 = generate_id();
        assert_ne!(id1, id2);
    }

    #[test]
    fn should_resolve_today_time_range() {
        let result = resolve_time_range("today");
        assert!(result.is_some());
    }

    #[test]
    fn should_resolve_7days_time_range() {
        let result = resolve_time_range("7days");
        assert!(result.is_some());
    }

    #[test]
    fn should_return_none_for_unknown_range() {
        assert_eq!(resolve_time_range("unknown"), None);
    }
}
