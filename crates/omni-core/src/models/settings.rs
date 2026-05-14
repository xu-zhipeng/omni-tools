use serde::{Deserialize, Serialize};

use super::search::SearchScope;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    /// 每次关闭窗口都询问
    Ask,
    /// 关闭窗口时直接退出应用
    Exit,
    /// 关闭窗口时隐藏到托盘
    HideToTray,
}

impl Default for CloseBehavior {
    fn default() -> Self {
        Self::Ask
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppLanguage {
    ZhCn,
    EnUs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmptySearchMode {
    Recent,
    Frequent,
    ConfigOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetPlatform {
    MacOs,
    Windows,
    Linux,
}

impl TargetPlatform {
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            return Self::MacOs;
        }

        #[cfg(target_os = "windows")]
        {
            return Self::Windows;
        }

        #[cfg(target_os = "linux")]
        {
            return Self::Linux;
        }

        #[allow(unreachable_code)]
        Self::MacOs
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeySettings {
    pub open_search: Option<String>,
    pub open_clipboard_history: Option<String>,
    pub open_quick_link: Option<String>,
    pub open_app_shortcut: Option<String>,
}

impl HotkeySettings {
    pub fn for_platform(platform: TargetPlatform) -> Self {
        match platform {
            TargetPlatform::MacOs => Self {
                open_search: Some("Option+Space".to_string()),
                open_clipboard_history: Some("Command+Shift+V".to_string()),
                open_quick_link: Some("Command+Shift+O".to_string()),
                open_app_shortcut: Some("Command+Shift+A".to_string()),
            },
            TargetPlatform::Windows | TargetPlatform::Linux => Self {
                open_search: Some("Alt+Shift+Space".to_string()),
                open_clipboard_history: Some("Ctrl+Shift+V".to_string()),
                open_quick_link: Some("Ctrl+Shift+O".to_string()),
                open_app_shortcut: Some("Ctrl+Shift+A".to_string()),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardSettings {
    pub enabled: bool,
    pub max_records: u32,
    pub retention_days: u32,
    pub max_text_length: usize,
    pub sensitive_keywords: Vec<String>,
    pub ignored_apps: Vec<String>,
    pub auto_paste: bool,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_records: 500,
            retention_days: 30,
            max_text_length: 10_000,
            sensitive_keywords: vec![
                "password".to_string(),
                "token".to_string(),
                "secret".to_string(),
                "private key".to_string(),
            ],
            ignored_apps: Vec::new(),
            auto_paste: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickLinkSettings {
    pub auto_fetch_icon: bool,
}

impl Default for QuickLinkSettings {
    fn default() -> Self {
        Self {
            auto_fetch_icon: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppShortcutSettings {
    pub enabled: bool,
    pub auto_read_icon: bool,
    pub validate_path_on_save: bool,
}

impl Default for AppShortcutSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_read_icon: true,
            validate_path_on_save: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSettings {
    pub default_scope: SearchScope,
    pub remember_last_scope: bool,
    pub clear_query_on_close: bool,
    pub empty_search_mode: EmptySearchMode,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            default_scope: SearchScope::All,
            remember_last_scope: false,
            clear_query_on_close: true,
            empty_search_mode: EmptySearchMode::Recent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub close_behavior: CloseBehavior,
    pub theme: ThemeMode,
    pub language: AppLanguage,
    pub launch_at_login: bool,
    pub hotkeys: HotkeySettings,
    pub clipboard: ClipboardSettings,
    pub quick_link: QuickLinkSettings,
    pub app_shortcut: AppShortcutSettings,
    pub search: SearchSettings,
}

impl AppSettings {
    pub fn for_platform(platform: TargetPlatform) -> Self {
        Self {
            close_behavior: CloseBehavior::Ask,
            theme: ThemeMode::System,
            language: AppLanguage::ZhCn,
            launch_at_login: false,
            hotkeys: HotkeySettings::for_platform(platform),
            clipboard: ClipboardSettings::default(),
            quick_link: QuickLinkSettings::default(),
            app_shortcut: AppShortcutSettings::default(),
            search: SearchSettings::default(),
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self::for_platform(TargetPlatform::current())
    }
}
