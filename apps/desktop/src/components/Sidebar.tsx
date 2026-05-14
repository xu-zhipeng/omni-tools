import { ClipboardList, Globe, Terminal, Settings, Search } from 'lucide-react';

export type TabId = 'clipboard' | 'quicklinks' | 'appshortcuts' | 'settings';

interface Props {
  activeTab: TabId;
  onTabChange: (tab: TabId) => void;
  onOpenSearch: () => void;
}

const tabs: { id: TabId; label: string; icon: typeof ClipboardList }[] = [
  { id: 'clipboard', label: '剪切板历史', icon: ClipboardList },
  { id: 'quicklinks', label: '网页快开', icon: Globe },
  { id: 'appshortcuts', label: '应用快捷启动', icon: Terminal },
  { id: 'settings', label: '设置', icon: Settings },
];

export default function Sidebar({ activeTab, onTabChange, onOpenSearch }: Props) {
  return (
    <div className="w-56 bg-surface border-r border-border flex flex-col h-full">
      {/* Header */}
      <div className="px-5 py-4 border-b border-border">
        <h1 className="text-sm font-bold text-foreground">Omni Tools</h1>
        <p className="text-xs text-muted mt-0.5">效率工具集</p>
      </div>

      {/* App */}
      <button
        onClick={onOpenSearch}
        className="flex items-center gap-3 mx-3 mt-3 px-3 py-2.5 rounded-lg bg-primary text-white text-sm font-medium hover:bg-primary-hover transition-colors"
      >
        <Search className="w-4 h-4" />
        统一搜索
      </button>

      {/* Navigation */}
      <nav className="flex-1 px-3 py-3 space-y-1">
        {tabs.map(({ id, label, icon: Icon }) => (
          <button
            key={id}
            onClick={() => onTabChange(id)}
            className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-sm transition-colors ${
              activeTab === id
                ? 'bg-primary-soft text-primary font-medium'
                : 'text-foreground hover:bg-card-hover'
            }`}
          >
            <Icon className="w-4 h-4" />
            {label}
          </button>
        ))}
      </nav>

      {/* Footer */}
      <div className="px-5 py-3 border-t border-border text-xs text-muted">
        v0.1.0
      </div>
    </div>
  );
}
