import { useState, useCallback, useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import Sidebar, { type TabId } from '../components/Sidebar';
import SearchOverlay from '../components/SearchOverlay';
import ClipboardPage from '../pages/ClipboardPage';
import QuickLinkPage from '../pages/QuickLinkPage';
import AppShortcutPage from '../pages/AppShortcutPage';
import SettingsPage from '../pages/SettingsPage';

export function App() {
  const [activeTab, setActiveTab] = useState<TabId>('search');
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);

  // Listen for hotkey-triggered events from backend
  useEffect(() => {
    const unlisten = listen<string>('hotkey-triggered', (event) => {
      if (event.payload === 'open_search') {
        setActiveTab('search');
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
        return <SearchOverlay />;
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
    </div>
  );
}
