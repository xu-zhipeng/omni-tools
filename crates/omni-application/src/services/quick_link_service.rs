use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use tracing::{debug, warn};

use crate::platform::UrlOpener;
use crate::repositories::QuickLinkRepository;
use omni_core::{
    AppError, AppResult, ConflictStrategy, CreateQuickLinkInput, ImportCounts, QuickLink,
    QuickLinkExportItem, QuickLinkSettings, UpdateQuickLinkInput,
};

pub struct QuickLinkService {
    url_opener: Box<dyn UrlOpener>,
    fetch_favicon: fn(&str) -> AppResult<Option<String>>,
}

impl QuickLinkService {
    pub fn new(
        url_opener: Box<dyn UrlOpener>,
        fetch_favicon: fn(&str) -> AppResult<Option<String>>,
    ) -> Self {
        Self {
            url_opener,
            fetch_favicon,
        }
    }

    pub fn create(
        &self,
        repository: &impl QuickLinkRepository,
        input: CreateQuickLinkInput,
    ) -> AppResult<QuickLink> {
        let item = QuickLink::new(generate_id(), input)?;
        repository.save(&item)?;
        debug!(id = %item.id, name = %item.name, "created quick link");

        Ok(item)
    }

    pub fn update(
        &self,
        repository: &impl QuickLinkRepository,
        id: &str,
        input: UpdateQuickLinkInput,
    ) -> AppResult<QuickLink> {
        let item = self.get(repository, id)?;
        let existing = item.updated(input)?;
        repository.save(&existing)?;
        debug!(id = %existing.id, "updated quick link");

        Ok(existing)
    }

    pub fn delete(&self, repository: &impl QuickLinkRepository, id: &str) -> AppResult<()> {
        // 获取旧图标路径，在删库前先拿到
        let old_icon = repository.find_by_id(id)?.and_then(|item| item.icon_path);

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

    fn get(&self, repository: &impl QuickLinkRepository, id: &str) -> AppResult<QuickLink> {
        repository
            .find_by_id(id)?
            .ok_or_else(|| AppError::not_found("quick link", id))
    }

    pub fn list(
        &self,
        repository: &impl QuickLinkRepository,
        query: Option<&str>,
        group: Option<&str>,
        enabled_only: bool,
        limit: usize,
        offset: usize,
    ) -> AppResult<Vec<QuickLink>> {
        repository.search(query, group, enabled_only, limit, offset)
    }

    pub fn open<R: QuickLinkRepository>(
        &self,
        repositories: impl Fn() -> AppResult<R>,
        id: &str,
        settings: &QuickLinkSettings,
    ) -> AppResult<QuickLink> {
        let mut opened = {
            let repository = repositories()?;
            let item = self.get(&repository, id)?;
            self.url_opener.open_url(&item.url)?;
            repository.record_opened(id, Utc::now())?;
            self.get(&repository, id)?
        };
        debug!(%id, "opened quick link");

        // 网页已打开，图标保存失败不影响主流程。
        if settings.auto_fetch_icon && opened.icon_path.is_none() {
            if let Err(error) = self.refresh_icon(repositories, &mut opened) {
                warn!(%id, %error, "failed to save fetched icon");
            }
        }
        Ok(opened)
    }

    pub fn fetch_icon<R: QuickLinkRepository>(
        &self,
        repositories: impl Fn() -> AppResult<R>,
        id: &str,
        settings: &QuickLinkSettings,
    ) -> AppResult<QuickLink> {
        if !settings.auto_fetch_icon {
            return Err(AppError::validation("icon", "自动获取图标已关闭"));
        }

        let mut item = self.get(&repositories()?, id)?;
        self.refresh_icon(repositories, &mut item)?;
        Ok(item)
    }

    fn refresh_icon<R: QuickLinkRepository>(
        &self,
        repositories: impl FnOnce() -> AppResult<R>,
        item: &mut QuickLink,
    ) -> AppResult<()> {
        // 网络请求期间释放共享连接，写回前重新读取，保留并发编辑和打开统计。
        let path = match (self.fetch_favicon)(&item.url) {
            Ok(Some(path)) => path,
            Ok(None) => return Ok(()),
            Err(_) => {
                warn!(id = %item.id, "icon fetch failed");
                return Ok(());
            }
        };

        let repository = repositories()?;
        let mut current = self.get(&repository, &item.id)?;
        if current.url != item.url || current.icon_path != item.icon_path {
            *item = current;
            return Ok(());
        }

        let old_path = current.icon_path.replace(path);
        current.updated_at = Utc::now();
        repository.save(&current)?;
        *item = current;

        // 图标路径变更时清理旧缓存文件。
        if let Some(old) = old_path {
            if item.icon_path.as_ref() != Some(&old) && repository.count_by_icon_path(&old)? == 0 {
                let _ = std::fs::remove_file(old);
            }
        }
        Ok(())
    }

    pub fn export_all(
        &self,
        repository: &impl QuickLinkRepository,
    ) -> AppResult<Vec<QuickLinkExportItem>> {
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
        repository: &impl QuickLinkRepository,
        items: Vec<QuickLinkExportItem>,
        strategy: &ConflictStrategy,
    ) -> AppResult<ImportCounts> {
        let existing = repository.list_all()?;
        let mut counts = ImportCounts::default();

        for item in items {
            let duplicate = existing.iter().find(|entry| item.conflicts_with(entry));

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
                        repository,
                        CreateQuickLinkInput {
                            name: item.name.clone(),
                            url: item.url,
                            icon_path: None,
                            aliases: item.aliases,
                            group: item.group,
                            description: item.description,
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

fn generate_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("ql_{nanos:x}")
}

#[cfg(test)]
mod tests {
    use super::generate_id;

    #[test]
    fn should_generate_unique_ids() {
        let id1 = generate_id();
        std::thread::sleep(std::time::Duration::from_millis(1));
        let id2 = generate_id();
        assert_ne!(id1, id2);
    }
}
