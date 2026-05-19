import { useState, useEffect, useCallback } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import Sidebar, { type TabId } from '../components/Sidebar';
import SearchOverlay from '../components/SearchOverlay';
import CloseDialog from '../components/CloseDialog';
import ClipboardPage from '../pages/ClipboardPage';
import QuickLinkPage from '../pages/QuickLinkPage';
import AppShortcutPage from '../pages/AppShortcutPage';
import SettingsPage from '../pages/SettingsPage';
import { launchAppShortcut, getSettings, exitApp } from '../services/api';

function applyTheme(theme: string) {
  if (theme === 'system') {
    document.documentElement.removeAttribute('data-theme');
  } else {
    document.documentElement.setAttribute('data-theme', theme);
  }
}

/** 将 KeyboardEvent 转为加速器格式（与 KeybindingRecorder.formatKeys 一致） */
const CODE_TO_KEY: Record<string, string> = {
  'Space': 'Space',
  'Enter': 'Enter',
  'Escape': 'Esc',
  'Tab': 'Tab',
  'Backspace': 'Backspace',
  'Delete': 'Delete',
  'Home': 'Home',
  'End': 'End',
  'PageUp': 'PageUp',
  'PageDown': 'PageDown',
  'Insert': 'Insert',
  'ArrowUp': 'Up',
  'ArrowDown': 'Down',
  'ArrowLeft': 'Left',
  'ArrowRight': 'Right',
  'Minus': '-',
  'Equal': '=',
  'BracketLeft': '[',
  'BracketRight': ']',
  'Backslash': '\\',
  'Semicolon': ';',
  'Quote': "'",
  'Comma': ',',
  'Period': '.',
  'Slash': '/',
  'Backquote': '`',
};

function eventToAccelerator(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.metaKey) parts.push('Command');
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Option');
  if (e.shiftKey) parts.push('Shift');

  if (['Control', 'Meta', 'Alt', 'Shift'].includes(e.key)) {
    return parts.join('+');
  }

  let key: string;
  if (e.code.startsWith('Key')) {
    key = e.code.slice(3).toUpperCase();
  } else if (e.code.startsWith('Digit')) {
    key = e.code.slice(5);
  } else if (e.code.startsWith('F') && e.code.length > 1 && !isNaN(Number(e.code.slice(1)))) {
    key = e.code;
  } else {
    key = CODE_TO_KEY[e.code] || e.key.toUpperCase();
  }

  parts.push(key);
  return parts.join('+');
}

export function App() {
  const [activeTab, setActiveTab] = useState<TabId>('search');
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [searchKey, setSearchKey] = useState(0);
  const [clipboardKey, setClipboardKey] = useState(0);
  const [hotkeyActions, setHotkeyActions] = useState<Record<string, string>>({});

  // Apply theme on mount
  useEffect(() => {
    getSettings()
        .then((s) => applyTheme(s.theme))
        .catch(() => {});
  }, []);

  // 加载设置中的快捷键配置，构建 accelerator → action 映射
  useEffect(() => {
    getSettings()
        .then((s) => {
          const bindings: Record<string, string> = {};
          for (const [action, accelerator] of Object.entries(s.hotkeys)) {
            if (accelerator) bindings[accelerator] = action;
          }
          setHotkeyActions(bindings);
        })
        .catch(() => {});
  }, []);

  /** ESC 关闭窗口，行为与窗口关闭按钮一致 */
  const handleEscClose = useCallback(async () => {
    try {
      const settings = await getSettings();
      switch (settings.close_behavior) {
        case 'exit':
          await exitApp();
          break;
        case 'hide_to_tray':
          await getCurrentWindow().hide();
          break;
        default:
          // 'ask' → 触发关闭对话框
          await getCurrentWindow().emit('show-close-dialog', {});
          break;
      }
    } catch {
      await getCurrentWindow().hide();
    }
  }, []);

  /** 执行快捷键动作（切换标签页 + 刷新数据） */
  const executeHotkeyAction = useCallback((action: string) => {
    switch (action) {
      case 'open_search':
        setActiveTab('search');
        setSearchKey((k) => k + 1);
        break;
      case 'open_clipboard_history':
        setActiveTab('clipboard');
        setClipboardKey((k) => k + 1);
        break;
      case 'open_quick_link':
        setActiveTab('quicklinks');
        break;
      case 'open_app_shortcut':
        setActiveTab('appshortcuts');
        break;
    }
  }, []);

  // 全局键盘快捷键
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      // 输入框中不触发快捷键切换
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target as HTMLElement)?.isContentEditable) {
        // ESC 在输入框中仍允许关闭
        if (e.key !== 'Escape') return;
      }

      // 匹配配置的快捷键（accelerator → action）
      const accelerator = eventToAccelerator(e);
      const action = hotkeyActions[accelerator];
      if (action) {
        e.preventDefault();
        executeHotkeyAction(action);
        return;
      }

      // ESC：关闭窗口
      if (e.key === 'Escape') {
        e.preventDefault();
        handleEscClose();
      }
    };

    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [handleEscClose, hotkeyActions, executeHotkeyAction]);

  // Listen for hotkey-triggered events from backend
  useEffect(() => {
    const unlisten = listen<string>('hotkey-triggered', (event) => {
      const action = event.payload;
      if (action.startsWith('launch_app:')) {
        const appId = action.slice('launch_app:'.length);
        launchAppShortcut(appId).catch((e) =>
            console.error('快捷键启动应用失败:', e)
        );
      } else {
        executeHotkeyAction(action);
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [executeHotkeyAction]);

  const renderPage = () => {
    switch (activeTab) {
      case 'clipboard':
        return <ClipboardPage key={clipboardKey} />;
      case 'quicklinks':
        return <QuickLinkPage />;
      case 'appshortcuts':
        return <AppShortcutPage />;
      case 'settings':
        return <SettingsPage />;
      case 'search':
        return <SearchOverlay key={searchKey} />;
    }
  };

  return (
      <div className="h-full flex bg-background text-foreground">
        <Sidebar
            activeTab={activeTab}
            onTabChange={setActiveTab}
            collapsed={sidebarCollapsed}
            onToggleCollapse={() => setSidebarCollapsed((c) => !c)}
        />
        <div className="flex-1 flex flex-col min-w-0">
          {renderPage()}
        </div>
        <CloseDialog />
      </div>
  );
}
