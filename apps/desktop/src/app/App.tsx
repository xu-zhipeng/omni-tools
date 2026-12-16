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
import { getSettings, exitApp, hideApp } from '../services/api';
import { setAppLanguage } from '../services/i18n';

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

    // 初始化主题和语言
    useEffect(() => {
        getSettings()
            .then((s) => {
                applyTheme(s.theme);
                setAppLanguage(s.language);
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

    /** ESC 关闭窗口 */
    useEffect(() => {
        const handler = (e: KeyboardEvent) => {
            // 输入框中 ESC 仍关闭
            if ((e.target as HTMLElement)?.tagName === 'INPUT' ||
                (e.target as HTMLElement)?.tagName === 'TEXTAREA' ||
                (e.target as HTMLElement)?.isContentEditable) {
                if (e.key !== 'Escape') return;
            }

            if (e.key === 'Escape') {
                e.preventDefault();
                handleEscClose();
            }
        };

        window.addEventListener('keydown', handler);
        return () => window.removeEventListener('keydown', handler);
    }, [handleEscClose]);

    // Listen for hotkey-triggered events from backend
    useEffect(() => {
        const unlisten = listen<string>('hotkey-triggered', (event) => {
            executeHotkeyAction(event.payload);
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
