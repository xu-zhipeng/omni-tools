import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import type {
  ClipboardItem,
  QuickLink,
  CreateQuickLinkInput,
  UpdateQuickLinkInput,
  AppShortcut,
  CreateAppShortcutInput,
  UpdateAppShortcutInput,
  SearchResult,
  SearchScope,
  AppSettings,
  AppMetadata,
  ImportResult,
  ImportPreview,
} from '../types';

// --- Clipboard ---
export async function listClipboardItems(
    query?: string,
    contentType?: string,
    favoriteOnly?: boolean,
    timeRange?: string,
    limit?: number,
    offset?: number,
): Promise<ClipboardItem[]> {
  return invoke('list_clipboard_items', {
    query: query ?? null,
    contentType: contentType ?? null,
    favoriteOnly: favoriteOnly ?? null,
    timeRange: timeRange ?? null,
    limit: limit ?? null,
    offset: offset ?? null,
  });
}

// 先让应用失活，macOS 由平台层确认焦点已恢复。失败时重新显示窗口以展示错误。
export async function pasteAfterHide(paste: () => Promise<unknown>): Promise<void> {
  try {
    await hideApp();
    if (!navigator.platform.startsWith('Mac')) {
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    await paste();
  } catch (error) {
    const current = getCurrentWindow();
    await current.show();
    await current.setFocus();
    throw error;
  }
}

export async function copyClipboardItem(
    id: string,
    autoPaste?: boolean,
): Promise<ClipboardItem> {
  return invoke('copy_clipboard_item', { id, autoPaste: autoPaste ?? null });
}

export async function deleteClipboardItem(id: string): Promise<void> {
  return invoke('delete_clipboard_item', { id });
}

export async function toggleClipboardFavorite(id: string): Promise<boolean> {
  return invoke('toggle_clipboard_favorite', { id });
}

export async function clearClipboardHistory(mode?: string): Promise<void> {
  return invoke('clear_clipboard_history', { mode: mode ?? null });
}

export async function setClipboardPaused(paused: boolean): Promise<boolean> {
  return invoke('set_clipboard_paused', { paused });
}

// --- Quick Links ---
export async function listQuickLinks(
    query?: string,
    group?: string,
    enabledOnly?: boolean,
    limit?: number,
    offset?: number,
): Promise<QuickLink[]> {
  return invoke('list_quick_links', {
    query: query ?? null,
    group: group ?? null,
    enabledOnly: enabledOnly ?? null,
    limit: limit ?? null,
    offset: offset ?? null,
  });
}

export async function createQuickLink(
    input: CreateQuickLinkInput,
): Promise<QuickLink> {
  return invoke('create_quick_link', { input });
}

export async function updateQuickLink(
    id: string,
    input: UpdateQuickLinkInput,
): Promise<QuickLink> {
  return invoke('update_quick_link', { id, input });
}

export async function deleteQuickLink(id: string): Promise<void> {
  return invoke('delete_quick_link', { id });
}

export async function openQuickLink(id: string): Promise<QuickLink> {
  return invoke('open_quick_link', { id });
}

export async function fetchQuickLinkIcon(id: string): Promise<QuickLink> {
  return invoke('fetch_quick_link_icon', { id });
}

// --- App Shortcuts ---
export async function listAppShortcuts(
    query?: string,
    group?: string,
    enabledOnly?: boolean,
    limit?: number,
    offset?: number,
): Promise<AppShortcut[]> {
  return invoke('list_app_shortcuts', {
    query: query ?? null,
    group: group ?? null,
    enabledOnly: enabledOnly ?? null,
    limit: limit ?? null,
    offset: offset ?? null,
  });
}

export async function createAppShortcut(
    input: CreateAppShortcutInput,
): Promise<AppShortcut> {
  return invoke('create_app_shortcut', { input });
}

export async function updateAppShortcut(
    id: string,
    input: UpdateAppShortcutInput,
): Promise<AppShortcut> {
  return invoke('update_app_shortcut', { id, input });
}

export async function deleteAppShortcut(id: string): Promise<void> {
  return invoke('delete_app_shortcut', { id });
}

export async function launchAppShortcut(id: string): Promise<AppShortcut> {
  return invoke('launch_app_shortcut', { id });
}

export async function validateAppShortcutPath(
    appPath?: string,
    appIdentifier?: string,
): Promise<void> {
  return invoke('validate_app_shortcut_path', {
    appPath: appPath ?? null,
    appIdentifier: appIdentifier ?? null,
  });
}

export async function readAppMetadata(
    appPath?: string,
    appIdentifier?: string,
): Promise<AppMetadata> {
  return invoke('read_app_metadata', {
    appPath: appPath ?? null,
    appIdentifier: appIdentifier ?? null,
  });
}

// --- Search ---
export async function searchAll(
    query: string,
    scope: SearchScope,
    limit?: number,
): Promise<SearchResult[]> {
  return invoke('search_all', { query, scope, limit: limit ?? null });
}

export async function executeSearchResult(
    resultId: string,
    resultType: string,
    autoPaste?: boolean,
): Promise<void> {
  return invoke('execute_search_result', {
    resultId,
    resultType,
    autoPaste: autoPaste ?? null,
  });
}

// --- Global hotkey suppression (for keybinding recording) ---
export async function setHotkeySuppressed(suppressed: boolean): Promise<void> {
  return invoke('set_hotkey_suppressed', { suppressed });
}

export async function checkAccessibilityPermission(): Promise<boolean> {
  return invoke('check_accessibility_permission');
}

export async function openAccessibilitySettings(): Promise<void> {
  return invoke('open_accessibility_settings');
}

// --- Settings ---
export async function getSettings(): Promise<AppSettings> {
  return invoke('get_settings');
}

export async function updateSettings(
    settings: AppSettings,
): Promise<AppSettings> {
  return invoke('update_settings', { settings });
}

export async function resetSettings(): Promise<AppSettings> {
  return invoke('reset_settings');
}

export async function exitApp(): Promise<void> {
  return invoke('exit_app');
}

export async function hideApp(): Promise<void> {
  return invoke('hide_app');
}

// --- Import/Export ---
export async function exportShortcuts(kind?: string): Promise<string> {
  return invoke('export_shortcuts', { kind: kind ?? null });
}

export async function previewImport(json: string): Promise<ImportPreview> {
  return invoke('preview_import', { json });
}

export async function importShortcuts(json: string, strategy?: string): Promise<ImportResult> {
  return invoke('import_shortcuts', { json, strategy: strategy ?? null });
}

export async function writeTextFile(path: string, content: string): Promise<void> {
  return invoke('write_text_file', { path, content });
}

export async function readTextFile(path: string): Promise<string> {
  return invoke('read_text_file', { path });
}
