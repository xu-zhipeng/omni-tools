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
  const [showOverlay, setShowOverlay] = useState(false);

  const handleCloseOverlay = useCallback(() => {
    setShowOverlay(false);
  }, []);

  // Listen for hotkey-triggered events from backend
  useEffect(() => {
    const unlisten = listen<string>('hotkey-triggered', (event) => {
      if (event.payload === 'open_search') {
        setShowOverlay(true);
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
        return <SearchOverlay />;  // Embedded mode — no onClose, no ESC
    }
  };

  return (
    <div className="h-full flex bg-background text-foreground">
      <Sidebar activeTab={activeTab} onTabChange={setActiveTab} />
      <div className="flex-1 flex flex-col min-w-0">
        {renderPage()}
      </div>

      {/* Hotkey-triggered overlay (appears on top of current page) */}
      {showOverlay && (
        <div className="fixed inset-0 z-50 flex items-start justify-center pt-[15vh]">
          <div
            className="absolute inset-0 bg-black/40"
            onClick={handleCloseOverlay}
          />
          <div className="relative w-full max-w-xl mx-4 bg-background border border-border rounded-xl shadow-2xl overflow-hidden">
            <SearchOverlay onClose={handleCloseOverlay} />
          </div>
        </div>
      )}
    </div>
  );
}
