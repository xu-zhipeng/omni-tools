import { useState, useCallback } from 'react';
import Sidebar, { type TabId } from '../components/Sidebar';
import SearchOverlay from '../components/SearchOverlay';
import ClipboardPage from '../pages/ClipboardPage';
import QuickLinkPage from '../pages/QuickLinkPage';
import AppShortcutPage from '../pages/AppShortcutPage';
import SettingsPage from '../pages/SettingsPage';

export function App() {
  const [activeTab, setActiveTab] = useState<TabId>('clipboard');
  const [showSearch, setShowSearch] = useState(false);

  const handleOpenSearch = useCallback(() => setShowSearch(true), []);
  const handleCloseSearch = useCallback(() => setShowSearch(false), []);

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
    }
  };

  return (
    <div className="h-full flex bg-background text-foreground">
      <Sidebar activeTab={activeTab} onTabChange={setActiveTab} onOpenSearch={handleOpenSearch} />
      <div className="flex-1 flex flex-col min-w-0">
        {renderPage()}
      </div>

      {/* Search Overlay */}
      {showSearch && (
        <div className="fixed inset-0 z-50 flex items-start justify-center pt-[15vh]">
          <div className="absolute inset-0 bg-black/40" onClick={handleCloseSearch} />
          <div className="relative w-full max-w-xl mx-4 bg-background border border-border rounded-xl shadow-2xl overflow-hidden">
            <SearchOverlay onClose={handleCloseSearch} />
          </div>
        </div>
      )}
    </div>
  );
}
