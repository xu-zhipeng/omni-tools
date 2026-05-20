import { useState, useEffect, useCallback } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { formatAccelerator } from '../utils/keys';
import Sidebar, { type TabId } from '../components/Sidebar';
import SearchOverlay from '../components/SearchOverlay';
import CloseDialog from '../components/CloseDialog';
import ClipboardPage from '../pages/ClipboardPage';
import QuickLinkPage from '../pages/QuickLinkPage';
import AppShortcutPage from '../pages/AppShortcutPage';
import SettingsPage from '../pages/SettingsPage';
import { launchAppShortcut, getSettings, exitApp, hideApp } from '../services/api';
import type { HotkeySettings } from '../types';

function applyTheme(theme: string) {
  if (theme === 'system') {
    document.documentElement.removeAttribute('data-theme');
  } else {
    document.documentElement.setAttribute('data-theme', theme);
  }
}

export function App() {
  const [activeTab, setActiveTab] = useState<TabId>('search');
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [searchKey, setSearchKey] = useState(0);
  const [clipboardKey, setClipboardKey] = useState(0);
  const [hotkeyActions, setHotkeyActions] = useState<Record<string, string>>({});

  // 初始化：主题 + 快捷键配置
  useEffect(() => {
    getSettings()
        .then((s) => {
          applyTheme(s.theme);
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
          // macOS: 失活应用 + 隐藏程序坞图标；其他平台: 直接隐藏窗口
          await hideApp();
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

  /**
   * Webview 层快捷键处理。
   *
   * 为什么需要这一层？—— 跨平台差异决定了两层架构：
   *
   * - macOS: NSEvent.addGlobalMonitorForEventsMatchingMask 设计上
   *   **不捕获本应用的键盘事件**，只监听其他应用的全局事件。
   *   因此应用在前台时，Rust 层的 OS 全局监听器不会触发，
   *   必须靠 Webview 层处理应用内的快捷键切 Tab。
   *
   * - Windows: RegisterHotKey 既可前台也可后台触发，但为了跨平台统一，
   *   仍保留此层，两路都响应（OS 层唤醒窗口、Webview 层前台切 Tab）。
   *
   * 所以这是一个功能分工：OS 层负责「应用在后台/隐藏时唤醒」，
   * Webview 层负责「应用已在前台时切 Tab」，两者互补。
   */
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      // 输入框中不触发快捷键切换
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target as HTMLElement)?.isContentEditable) {
        // ESC 在输入框中仍允许关闭
        if (e.key !== 'Escape') return;
      }

      // 快捷键录制中不触发应用内快捷键切换（#2B）
      if (document.body.dataset.recordingHotkey === 'true') return;

      // 匹配配置的快捷键（accelerator → action）
      const accelerator = formatAccelerator(e);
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

  // 监听后端快捷键配置变更，同步更新 webview 层 hotkeyActions（#3）
  useEffect(() => {
    const unlisten = listen<HotkeySettings>('settings-changed', (event) => {
      const bindings: Record<string, string> = {};
      for (const [action, accelerator] of Object.entries(event.payload)) {
        if (accelerator) bindings[accelerator] = action;
      }
      setHotkeyActions(bindings);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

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
