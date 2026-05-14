import { ClipboardList, Globe, Terminal, Settings, Search, PanelLeftClose, PanelLeft } from 'lucide-react';

export type TabId = 'search' | 'clipboard' | 'quicklinks' | 'appshortcuts' | 'settings';

interface Props {
  activeTab: TabId;
  onTabChange: (tab: TabId) => void;
  collapsed?: boolean;
  onToggleCollapse?: () => void;
}

const tabs: { id: TabId; label: string; icon: typeof Search }[] = [
  { id: 'search', label: '统一搜索', icon: Search },
  { id: 'clipboard', label: '剪切板历史', icon: ClipboardList },
  { id: 'quicklinks', label: '网页快开', icon: Globe },
  { id: 'appshortcuts', label: '应用快捷启动', icon: Terminal },
  { id: 'settings', label: '设置', icon: Settings },
];

export default function Sidebar({ activeTab, onTabChange, collapsed = false, onToggleCollapse }: Props) {
  return (
    <div className={`bg-surface border-r border-border flex flex-col h-full transition-all duration-200 ${collapsed ? 'w-14' : 'w-56'}`}>
      {/* Header */}
      <div className="px-3 py-4 border-b border-border flex items-center gap-2">
        {collapsed ? (
          <button
            onClick={onToggleCollapse}
            className="p-1.5 rounded-lg text-muted hover:text-foreground hover:bg-card-hover transition-colors shrink-0 mx-auto"
            title="展开侧栏"
          >
            <PanelLeft className="w-4 h-4" />
          </button>
        ) : (
          <>
            <div className="flex-1 px-2">
              <h1 className="text-sm font-bold text-foreground">Omni Tools</h1>
              <p className="text-xs text-muted mt-0.5">效率工具集</p>
            </div>
            <button
              onClick={onToggleCollapse}
              className="p-1.5 rounded-lg text-muted hover:text-foreground hover:bg-card-hover transition-colors shrink-0"
              title="折叠侧栏"
            >
              <PanelLeftClose className="w-4 h-4" />
            </button>
          </>
        )}
      </div>

      {/* Navigation */}
      <nav className="flex-1 px-2 py-3 space-y-1">
        {tabs.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            onClick={() => onTabChange(id)}
            className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-sm transition-colors ${
              activeTab === id
                ? 'bg-primary text-white font-medium'
                : 'text-foreground hover:bg-card-hover'
            } ${collapsed ? 'justify-center px-0' : ''}`}
            title={collapsed ? label : undefined}
          >
            <Icon className="w-4 h-4 shrink-0" />
            {!collapsed && label}
          </button>
        ))}
      </nav>

      {/* Footer */}
      <div className="px-3 py-3 border-t border-border text-xs text-muted text-center">
        {!collapsed && <span>v0.1.0</span>}
      </div>
    </div>
  );
}
