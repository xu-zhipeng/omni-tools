use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Duration, Utc};
use tracing::{debug, warn};

use crate::platform::{ClipboardAdapter, PasteAdapter};
use crate::repositories::ClipboardRepository;
use omni_core::clipboard::{detect_content_type, generate_preview, normalize_text};
use omni_core::{
    hash_bytes, hash_sha256, AppError, AppResult, ClipboardContentType, ClipboardItem,
    ClipboardSettings,
};

#[derive(Default)]
pub struct ClipboardFilter<'a> {
    pub query: Option<&'a str>,
    pub content_type: Option<ClipboardContentType>,
    pub favorite_only: bool,
    pub time_range: Option<&'a str>,
}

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
        repository: &impl ClipboardRepository,
        settings: &ClipboardSettings,
    ) -> AppResult<Option<ClipboardItem>> {
        if !settings.enabled || self.is_paused() {
            return Ok(None);
        }

        let now = Utc::now();

        // --- Try text first ---
        let mut recorded_text = None::<ClipboardItem>;

        if let Some(text) = self.adapter.read_text()? {
            if let Some(content) = normalize_text(&text, settings.max_text_length) {
                let content_hash = hash_sha256(content);

                // 自写内容 → 不记录文本，继续检查图片
                if !self.is_last_written(&content_hash) {
                    // 检查是否已存在
                    if let Some(mut existing) = repository.find_by_hash(&content_hash)? {
                        existing.mark_used(now);
                        repository.upsert(&existing)?;
                        debug!(id = %existing.id, use_count = existing.use_count, "updated existing clipboard item");
                        recorded_text = Some(existing);
                    } else {
                        // 新文本 → 记录并直接返回（一次 clipboard 变化最多一条记录）
                        let content_type = detect_content_type(content);
                        let preview = generate_preview(content);
                        let id = generate_id();

                        let item = ClipboardItem {
                            id,
                            content_type,
                            content: content.to_owned(),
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
            existing.mark_used(now);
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
        repository: &impl ClipboardRepository,
        filter: ClipboardFilter<'_>,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<ClipboardItem>> {
        let since = filter.time_range.and_then(resolve_time_range);
        repository.search(
            filter.query,
            filter.content_type,
            filter.favorite_only,
            since.as_deref(),
            limit,
            offset,
        )
    }

    pub fn copy_item(
        &self,
        repository: &impl ClipboardRepository,
        item_id: &str,
    ) -> AppResult<ClipboardItem> {
        let mut item = self.find_item_or_error(repository, item_id)?;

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
        item.mark_used(Utc::now());
        repository.upsert(&item)?;

        Ok(item)
    }

    pub fn copy_and_paste(
        &self,
        repository: impl ClipboardRepository,
        item_id: &str,
    ) -> AppResult<ClipboardItem> {
        let item = self.copy_item(&repository, item_id)?;
        // 等待目标应用恢复焦点期间，允许搜索和剪切板监听继续访问数据库。
        drop(repository);

        if let Err(error) = self.paste_adapter.paste() {
            warn!(%error, "auto paste failed, but item was copied to clipboard");
            return Err(error);
        }

        Ok(item)
    }

    pub fn toggle_favorite(
        &self,
        repository: &impl ClipboardRepository,
        item_id: &str,
    ) -> AppResult<bool> {
        let item = self.find_item_or_error(repository, item_id)?;
        let new_state = !item.is_favorite;

        repository.set_favorite(item_id, new_state)?;

        Ok(new_state)
    }

    pub fn delete_item(
        &self,
        repository: &impl ClipboardRepository,
        item_id: &str,
    ) -> AppResult<()> {
        // 仅查询待删除记录，避免加载整个历史列表。
        if let Some(path) = repository
            .find_by_id(item_id)?
            .and_then(|item| item.image_path)
        {
            let _ = std::fs::remove_file(path);
        }
        repository.delete_by_id(item_id)?;
        debug!(id = %item_id, "deleted clipboard item");
        Ok(())
    }

    pub fn clear_all(&self, repository: &impl ClipboardRepository) -> AppResult<()> {
        // 先清理缓存图片文件，再删除数据库记录
        for path in repository.list_image_paths()? {
            let _ = std::fs::remove_file(&path);
        }
        repository.clear_all()?;
        debug!("cleared all clipboard history");
        Ok(())
    }

    pub fn clear_non_favorite(&self, repository: &impl ClipboardRepository) -> AppResult<()> {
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
        repository: &impl ClipboardRepository,
        settings: &ClipboardSettings,
    ) -> AppResult<(usize, usize)> {
        let expired = repository.cleanup_expired_non_favorite(settings.retention_days)?;
        let trimmed = repository.trim_non_favorite_to_max_records(settings.max_records)?;

        // 清理孤立的图片缓存文件（数据库中已不存在的）
        if expired > 0 || trimmed > 0 {
            if let Ok(remaining) = repository.list_image_paths() {
                let remaining_set: std::collections::HashSet<_> = remaining.into_iter().collect();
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

    fn find_item_or_error(
        &self,
        repository: &impl ClipboardRepository,
        item_id: &str,
    ) -> AppResult<ClipboardItem> {
        repository
            .find_by_id(item_id)?
            .ok_or_else(|| omni_core::AppError::not_found("clipboard item", item_id))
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

    std::fs::write(&output_path, data)
        .map_err(|e| AppError::platform(format!("保存剪切板图片缓存失败：{e}")))?;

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
