// 用内存 SQLite 和替身适配器验证桌面端组装，不访问系统剪切板、网络或真实应用。
use omni_application::{
    transfer, AppShortcutService, ClipboardService, QuickLinkService, SearchService,
};
use omni_core::{
    AppResult, AppSettings, ConflictStrategy, ExportManifest, SearchAction, SearchQuery,
    SearchScope, TargetPlatform,
};
use omni_platform::{
    noop::{NoopAppMetadataReader, NoopPasteAdapter},
    AppLauncher, ClipboardAdapter, UrlOpener,
};
use omni_storage::open_in_memory_database;

struct TestPlatform;

impl ClipboardAdapter for TestPlatform {
    fn read_text(&self) -> AppResult<Option<String>> {
        Ok(Some("  example text  ".into()))
    }
    fn write_text(&self, text: &str) -> AppResult<()> {
        assert_eq!(text, "example text");
        Ok(())
    }
    fn read_image(&self) -> AppResult<Option<Vec<u8>>> {
        Ok(None)
    }
    fn current_change_token(&self) -> AppResult<Option<String>> {
        Ok(None)
    }
}

impl UrlOpener for TestPlatform {
    fn open_url(&self, url: &str) -> AppResult<()> {
        assert_eq!(url, "https://example.com");
        Ok(())
    }
}

impl AppLauncher for TestPlatform {
    fn launch_or_focus(&self, path: Option<&str>, identifier: Option<&str>) -> AppResult<()> {
        assert!(path.is_none());
        assert_eq!(identifier, Some("com.example.editor"));
        Ok(())
    }
}

fn shortcuts() -> (QuickLinkService, AppShortcutService) {
    (
        QuickLinkService::new(Box::new(TestPlatform), |_| Ok(None)),
        AppShortcutService::new(
            Box::new(TestPlatform),
            Box::new(NoopAppMetadataReader),
            |_| None,
        ),
    )
}

fn manifest() -> ExportManifest {
    serde_json::from_str(r#"{
        "version":1,"platform":"macos","exported_at":"2026-01-01T00:00:00Z",
        "quick_links":[{"name":"Example","url":"https://example.com","enabled":true,"aliases":[],"sort_weight":0}],
        "app_shortcuts":[{"name":"Example Editor","app_identifier":"com.example.editor","enabled":true,
            "aliases":[],"sort_weight":0,"hotkey":"Command+Shift+E"}]
    }"#).unwrap()
}

#[test]
fn conflicting_hotkeys_roll_back_settings() -> AppResult<()> {
    use omni_application::{repositories::SettingsRepository, HotkeyService};
    use omni_platform::noop::NoopHotkeyAdapter;

    let db = open_in_memory_database()?;
    let repositories = db.repositories()?;
    let original = AppSettings::for_platform(TargetPlatform::MacOs);
    repositories.save(&original)?;
    let mut changed = original.clone();
    changed.hotkeys.open_search = changed.hotkeys.open_clipboard_history.clone();

    let result = repositories.transaction(|| {
        repositories.save(&changed)?;
        HotkeyService::<NoopHotkeyAdapter>::prepare_hotkeys(&changed.hotkeys, &[])
    });
    assert!(matches!(result, Err(omni_core::AppError::HotkeyConflict { .. })));
    assert_eq!(repositories.load()?, Some(original));
    Ok(())
}

#[test]
fn import_warnings_keep_context_without_translating_user_data() -> AppResult<()> {
    let db = open_in_memory_database()?;
    let (links, apps) = shortcuts();
    let mut input = manifest();
    input.platform = "windows".into();
    input.app_shortcuts[0].name = "编辑器 {test}".into();
    input.app_shortcuts[0].hotkey = Some("Space".into());
    let result = transfer::import_shortcuts(
        &db.repositories()?,
        &links,
        &apps,
        input,
        ConflictStrategy::Skip,
        TargetPlatform::MacOs,
    )?;
    assert_eq!(result.app_shortcuts.errors, 1);
    assert_eq!(
        serde_json::json!(result.warnings),
        serde_json::json!([
            {"kind":"invalid_hotkey", "params":{"name":"编辑器 {test}", "hotkey":"Space"}},
            {"kind":"platform_mismatch", "params":{"source_platform":"windows", "current_platform":"macos"}}
        ])
    );
    Ok(())
}

#[test]
fn preview_and_import_agree_on_conflicts() -> AppResult<()> {
    let db = open_in_memory_database()?;
    let (links, apps) = shortcuts();
    let platform = TargetPlatform::MacOs;
    let import = |manifest, strategy| {
        transfer::import_shortcuts(
            &db.repositories()?,
            &links,
            &apps,
            manifest,
            strategy,
            platform,
        )
    };
    let created = import(manifest(), ConflictStrategy::Skip)?;
    assert_eq!(
        (created.quick_links.imported, created.app_shortcuts.imported),
        (1, 1)
    );
    let mut exported =
        transfer::export_shortcuts(db.repositories()?, &links, &apps, platform, None)?;
    assert_eq!(exported.version, 1);
    exported.quick_links[0].name.make_ascii_lowercase();
    exported.app_shortcuts[0].app_identifier = Some("COM.EXAMPLE.EDITOR".into());
    let preview = transfer::preview_import(db.repositories()?, exported.clone(), platform)?;
    assert_eq!(preview.quick_links[0].action, "conflict");
    assert_eq!(preview.app_shortcuts[0].action, "conflict");
    let skipped = import(exported.clone(), ConflictStrategy::Skip)?;
    assert_eq!(
        (skipped.quick_links.skipped, skipped.app_shortcuts.skipped),
        (1, 1)
    );
    let overwritten = import(exported, ConflictStrategy::Overwrite)?;
    assert_eq!(
        (
            overwritten.quick_links.overwritten,
            overwritten.app_shortcuts.overwritten
        ),
        (1, 1)
    );
    assert_eq!(apps.collect_hotkey_bindings(&db.repositories()?)?.len(), 1);
    Ok(())
}

#[test]
fn search_ranks_filters_and_executes_all_sources() -> AppResult<()> {
    let db = open_in_memory_database()?;
    let (links, apps) = shortcuts();
    transfer::import_shortcuts(
        &db.repositories()?,
        &links,
        &apps,
        manifest(),
        ConflictStrategy::Skip,
        TargetPlatform::MacOs,
    )?;
    let clipboard = ClipboardService::new(
        Box::new(TestPlatform),
        Box::new(NoopPasteAdapter),
        Default::default(),
    );
    let mut settings = AppSettings::for_platform(TargetPlatform::MacOs);
    settings.quick_link.auto_fetch_icon = false;
    let search = SearchService {
        clipboard: &clipboard,
        quick_link: &links,
        app_shortcut: &apps,
    };
    let mut recorded_at = None;
    for count in 1..=2 {
        let item = clipboard
            .record_if_new(&db.repositories()?, &settings.clipboard)?
            .unwrap();
        assert_eq!(item.use_count, count);
        recorded_at = Some(item.updated_at);
    }
    let mut query = SearchQuery {
        query: " example ".into(),
        scope: SearchScope::All,
        limit: 20,
    };
    let results = search.search(&query, &db.repositories()?, &settings)?;
    assert_eq!(
        results.iter().map(|r| r.action).collect::<Vec<_>>(),
        [
            SearchAction::OpenUrl,
            SearchAction::CopyClipboard,
            SearchAction::LaunchApp
        ]
    );
    assert_eq!(results[0].clipboard_type, None);
    assert_eq!(results[0].clipboard_updated_at, None);
    assert_eq!(results[1].clipboard_updated_at, recorded_at);
    assert_eq!(results[1].clipboard_type, Some(omni_core::ClipboardContentType::Text));
    for result in results {
        search.execute(
            result.action,
            &result.id,
            false,
            || db.repositories(),
            &settings.quick_link,
        )?;
    }
    assert_eq!(
        links.list(&db.repositories()?, None, None, true, 1, 0)?[0].open_count,
        1
    );
    assert_eq!(
        apps.list(&db.repositories()?, None, None, true, 1, 0)?[0].launch_count,
        1
    );
    assert!(clipboard
        .record_if_new(&db.repositories()?, &settings.clipboard)?
        .is_none());
    settings.app_shortcut.enabled = false;
    settings.clipboard.enabled = false;
    assert_eq!(
        search.search(&query, &db.repositories()?, &settings)?.len(),
        1
    );
    query.scope = SearchScope::Clipboard;
    assert!(search
        .search(&query, &db.repositories()?, &settings)?
        .is_empty());
    Ok(())
}

#[test]
fn favicon_save_preserves_usage_and_invalid_edits_do_not_persist() -> AppResult<()> {
    use omni_core::{QuickLinkSettings, UpdateAppShortcutInput, UpdateQuickLinkInput};
    let db = open_in_memory_database()?;
    let (_, apps) = shortcuts();
    let links = QuickLinkService::new(Box::new(TestPlatform), |_| Ok(Some("example.ico".into())));
    transfer::import_shortcuts(
        &db.repositories()?,
        &links,
        &apps,
        manifest(),
        ConflictStrategy::Skip,
        TargetPlatform::MacOs,
    )?;
    let link = links
        .list(&db.repositories()?, None, None, true, 1, 0)?
        .remove(0);
    let opened = links.open(
        || db.repositories(),
        &link.id,
        &QuickLinkSettings::default(),
    )?;
    let repositories = db.repositories()?;
    assert_eq!(opened.icon_path.as_deref(), Some("example.ico"));
    assert_eq!(opened.open_count, 1);
    assert!(opened.last_opened_at.is_some());
    assert!(links
        .update(
            &repositories,
            &link.id,
            UpdateQuickLinkInput {
                name: Some("changed".into()),
                url: Some(" ".into()),
                ..Default::default()
            }
        )
        .is_err());
    assert_eq!(
        links.list(&repositories, None, None, true, 1, 0)?[0],
        opened
    );
    let app = apps.list(&repositories, None, None, true, 1, 0)?.remove(0);
    assert!(apps
        .update(
            &repositories,
            &app.id,
            UpdateAppShortcutInput {
                name: Some("changed".into()),
                app_identifier: Some(String::new()),
                ..Default::default()
            }
        )
        .is_err());
    assert_eq!(apps.list(&repositories, None, None, true, 1, 0)?[0], app);
    Ok(())
}

#[test]
fn downloaded_icon_is_discarded_when_link_changes() -> AppResult<()> {
    use omni_core::{QuickLinkSettings, UpdateQuickLinkInput};
    use std::cell::Cell;

    let db = open_in_memory_database()?;
    let (_, apps) = shortcuts();
    let links = QuickLinkService::new(Box::new(TestPlatform), |_| Ok(Some("old.ico".into())));
    transfer::import_shortcuts(
        &db.repositories()?,
        &links,
        &apps,
        manifest(),
        ConflictStrategy::Skip,
        TargetPlatform::MacOs,
    )?;
    let link = links
        .list(&db.repositories()?, None, None, true, 1, 0)?
        .remove(0);

    // 第二次获取仓储时模拟下载期间用户已经修改网址。
    let first_read = Cell::new(true);
    let repositories = || {
        let repo = db.repositories()?;
        if !first_read.replace(false) {
            links.update(
                &repo,
                &link.id,
                UpdateQuickLinkInput {
                    url: Some("new.example.com".into()),
                    ..Default::default()
                },
            )?;
        }
        Ok(repo)
    };
    let current = links.fetch_icon(repositories, &link.id, &QuickLinkSettings::default())?;
    assert_eq!(current.url, "https://new.example.com");
    assert!(current.icon_path.is_none());
    assert_eq!(
        links.list(&db.repositories()?, None, None, true, 1, 0)?[0],
        current
    );
    Ok(())
}
