import { useState, useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import Sidebar, { type TabId } from '../components/Sidebar';
import SearchOverlay from '../components/SearchOverlay';
import CloseDialog from '../components/CloseDialog';
import ClipboardPage from '../pages/ClipboardPage';
import QuickLinkPage from '../pages/QuickLinkPage';
import AppShortcutPage from '../pages/AppShortcutPage';
import SettingsPage from '../pages/SettingsPage';
import { launchAppShortcut, getSettings } from '../services/api';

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

  // Apply theme on mount
  useEffect(() => {
    getSettings()
      .then((s) => applyTheme(s.theme))
      .catch(() => {});
  }, []);

  // Listen for hotkey-triggered events from backend
  useEffect(() => {
    const unlisten = listen<string>('hotkey-triggered', (event) => {
      const action = event.payload;
      if (action === 'open_search') {
        // 搜索浮层需要重新挂载，确保每次热键唤起都回到默认搜索态。
        setActiveTab('search');
        setSearchKey((k) => k + 1);
      } else if (action === 'open_clipboard_history') {
        setActiveTab('clipboard');
      } else if (action === 'open_quick_link') {
        setActiveTab('quicklinks');
      } else if (action === 'open_app_shortcut') {
        setActiveTab('appshortcuts');
      } else if (action.startsWith('launch_app:')) {
        const appId = action.slice('launch_app:'.length);
        launchAppShortcut(appId).catch((e) =>
          console.error('快捷键启动应用失败:', e)
        );
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const renderPage = () => {
    switch (activeTab) {
      case 'clipboard':
        return <ClipboardPage />;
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
