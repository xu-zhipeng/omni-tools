// --- Enums ---
export type ClipboardContentType = 'text' | 'url' | 'code' | 'image';

export type SearchResultType = 'clipboard' | 'quick_link' | 'app_shortcut';

export type SearchAction = 'copy_clipboard' | 'open_url' | 'launch_app';

export type SearchScope = 'all' | 'clipboard' | 'quick_link' | 'app_shortcut';

export type ThemeMode = 'system' | 'light' | 'dark';

export type AppLanguage = 'zh-cn' | 'en-us';

export type EmptySearchMode = 'recent' | 'frequent' | 'config_order';

export type CloseBehavior = 'ask' | 'exit' | 'hide_to_tray';

// --- Backend Errors ---
export interface AppErrorPayload {
  message_key: string;
  params: Record<string, string> | null;
}

export interface ImportWarning {
  kind: 'platform_mismatch' | 'app_path_missing' | 'invalid_hotkey' | 'app_target_required' | 'app_import_failed';
  params: Record<string, string>;
}

// --- Domain Models ---
export interface ClipboardItem {
  id: string;
  content_type: ClipboardContentType;
  content: string;
  content_hash: string;
  preview: string;
  image_path: string | null;
  source_app: string | null;
  is_favorite: boolean;
  created_at: string;
  updated_at: string;
  last_used_at: string | null;
  use_count: number;
}

export interface QuickLink {
  id: string;
  name: string;
  url: string;
  icon_path: string | null;
  aliases: string[];
  group: string | null;
  description: string | null;
  enabled: boolean;
  sort_weight: number;
  open_count: number;
  last_opened_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateQuickLinkInput {
  name: string;
  url: string;
  icon_path?: string | null;
  aliases: string[];
  group?: string | null;
  description?: string | null;
  enabled: boolean;
  sort_weight: number;
}

export interface UpdateQuickLinkInput {
  name?: string | null;
  url?: string | null;
  icon_path?: string | null;
  aliases?: string[] | null;
  group?: string | null;
  description?: string | null;
  enabled?: boolean | null;
  sort_weight?: number | null;
}

export interface AppShortcut {
  id: string;
  name: string;
  app_path: string | null;
  app_identifier: string | null;
  icon_path: string | null;
  aliases: string[];
  group: string | null;
  description: string | null;
  enabled: boolean;
  hotkey: string | null;
  sort_weight: number;
  launch_count: number;
  last_launched_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateAppShortcutInput {
  name: string;
  app_path?: string | null;
  app_identifier?: string | null;
  icon_path?: string | null;
  aliases: string[];
  group?: string | null;
  description?: string | null;
  enabled: boolean;
  hotkey?: string | null;
  sort_weight: number;
}

export interface UpdateAppShortcutInput {
  name?: string | null;
  app_path?: string | null;
  app_identifier?: string | null;
  icon_path?: string | null;
  aliases?: string[] | null;
  group?: string | null;
  description?: string | null;
  enabled?: boolean | null;
  hotkey?: string | null;
  sort_weight?: number | null;
}

export interface SearchResult {
  id: string;
  result_type: SearchResultType;
  title: string;
  subtitle: string;
  clipboard_type?: ClipboardContentType;
  clipboard_updated_at?: string;
  icon_path: string | null;
  score: number;
  action: SearchAction;
  source_order: number;
}

export interface AppMetadata {
  name: string | null;
  bundle_identifier: string | null;
  icon_path: string | null;
}

// --- Settings ---
export interface HotkeySettings {
  open_search: string | null;
  open_clipboard_history: string | null;
  open_quick_link: string | null;
  open_app_shortcut: string | null;
}

export interface ClipboardSettings {
  enabled: boolean;
  max_records: number;
  retention_days: number;
  max_text_length: number;
  ignored_apps: string[];
}

export interface QuickLinkSettings {
  auto_fetch_icon: boolean;
}

export interface AppShortcutSettings {
  enabled: boolean;
  auto_read_icon: boolean;
}

export interface SearchSettings {
  default_scope: SearchScope;
  empty_search_mode: EmptySearchMode;
}

// --- Import/Export ---
export interface ExportManifest {
  version: number;
  exported_at: string;
  platform: string;
  quick_links: QuickLinkExportItem[];
  app_shortcuts: AppShortcutExportItem[];
}

export interface QuickLinkExportItem {
  name: string;
  url: string;
  aliases: string[];
  group: string | null;
  description: string | null;
  enabled: boolean;
  sort_weight: number;
}

export interface AppShortcutExportItem {
  name: string;
  app_path: string | null;
  app_identifier: string | null;
  aliases: string[];
  group: string | null;
  description: string | null;
  enabled: boolean;
  hotkey: string | null;
  sort_weight: number;
}

export type ConflictStrategy = 'skip' | 'overwrite' | 'duplicate';

export interface ImportResult {
  quick_links: ImportCounts;
  app_shortcuts: ImportCounts;
  warnings: ImportWarning[];
}

export interface ImportCounts {
  imported: number;
  skipped: number;
  overwritten: number;
  errors: number;
}

export interface ImportPreview {
  quick_links: ImportPreviewItem[];
  app_shortcuts: ImportPreviewItem[];
  total_quick_links: number;
  total_app_shortcuts: number;
  warnings: ImportWarning[];
}

export interface ImportPreviewItem {
  name: string;
  action: string;
  existing_name: string | null;
}

export interface AppSettings {
  close_behavior: CloseBehavior;
  theme: ThemeMode;
  language: AppLanguage;
  launch_at_login: boolean;
  hotkeys: HotkeySettings;
  clipboard: ClipboardSettings;
  quick_link: QuickLinkSettings;
  app_shortcut: AppShortcutSettings;
  search: SearchSettings;
}
