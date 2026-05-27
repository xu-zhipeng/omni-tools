import { useState, useEffect, useCallback } from 'react';
import {
  Search, Copy, Trash2, Heart, HeartOff, PauseCircle, PlayCircle,
  ChevronDown, AlertCircle, Clock,
} from 'lucide-react';
import { convertFileSrc } from '@tauri-apps/api/core';
import {
  listClipboardItems,
  copyClipboardItem,
  deleteClipboardItem,
  toggleClipboardFavorite,
  clearClipboardHistory,
  setClipboardPaused,
} from '../services/api';
import type { ClipboardItem } from '../types';
import { getCurrentWindow } from '@tauri-apps/api/window';

export default function ClipboardPage() {
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [query, setQuery] = useState('');
  const [filterType, setFilterType] = useState<string>('');
  const [favoriteOnly, setFavoriteOnly] = useState(false);
  const [timeRange, setTimeRange] = useState<string>('');
  const [paused, setPaused] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadItems = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await listClipboardItems(
          query || undefined,
          filterType || undefined,
          favoriteOnly || undefined,
          timeRange || undefined,
          100,
          0,
      );
      setItems(res);
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '加载失败');
    } finally {
      setLoading(false);
    }
  }, [query, filterType, favoriteOnly, timeRange]);

  useEffect(() => { loadItems(); }, [loadItems]);

  const handleCopy = async (id: string) => {
    try {
      await copyClipboardItem(id);
      await loadItems();
    } catch {}
  };

  const handlePaste = async (id: string) => {
    try {
      // hide() 即时隐藏窗口（无动画），让焦点立即回到上一个应用，再执行粘贴
      await getCurrentWindow().hide();
      await new Promise((r) => setTimeout(r, 100));
      await copyClipboardItem(id, true);
      await loadItems();
    } catch {}
  };

  const handleDelete = async (id: string) => {
    try {
      await deleteClipboardItem(id);
      await loadItems();
    } catch {}
  };

  const handleToggleFavorite = async (id: string) => {
    try {
      await toggleClipboardFavorite(id);
      await loadItems();
    } catch {}
  };

  const handleClear = async (mode: 'non_favorite' | 'all') => {
    const confirmMsg = mode === 'all' ? '确定清空全部历史？收藏项也会被删除。' : '确定清除非收藏历史？';
    if (!window.confirm(confirmMsg)) return;
    try {
      await clearClipboardHistory(mode);
      await loadItems();
    } catch {}
  };

  const handleTogglePaused = async () => {
    try {
      const now = await setClipboardPaused(!paused);
      setPaused(now);
    } catch {}
  };

  const typeLabel = (t: string) =>
      t === 'url' ? 'URL' : t === 'code' ? '代码' : t === 'image' ? '图片' : '文本';

  const typeColor = (t: string) =>
      t === 'url' ? 'text-accent' : t === 'code' ? 'text-success' : t === 'image' ? 'text-warning' : 'text-muted';

  return (
      <div className="flex-1 flex flex-col h-full">
        {/* Toolbar */}
        <div className="px-6 py-4 border-b border-border space-y-3">
          <div className="flex items-center gap-3">
            <div className="flex-1 relative">
              <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-muted" />
              <input
                  className="w-full pl-9 pr-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary"
                  placeholder="搜索剪切板内容..."
                  value={query}
                  onChange={e => setQuery(e.target.value)}
              />
            </div>
            <button
                onClick={handleTogglePaused}
                className={`flex items-center gap-2 px-3 py-2 rounded-lg text-sm border transition-colors ${
                    paused ? 'border-warning text-warning' : 'border-border text-foreground hover:bg-card-hover'
                }`}
            >
              {paused ? <PlayCircle className="w-4 h-4" /> : <PauseCircle className="w-4 h-4" />}
              {paused ? '恢复记录' : '暂停记录'}
            </button>
          </div>

          {/* Filters */}
          <div className="flex items-center gap-2 flex-wrap text-sm">
            <FilterChip active={!filterType} onClick={() => setFilterType('')}>全部</FilterChip>
            <FilterChip active={filterType === 'text'} onClick={() => setFilterType('text')}>文本</FilterChip>
            <FilterChip active={filterType === 'url'} onClick={() => setFilterType('url')}>URL</FilterChip>
            <FilterChip active={filterType === 'code'} onClick={() => setFilterType('code')}>代码</FilterChip>
            <FilterChip active={filterType === 'image'} onClick={() => setFilterType('image')}>图片</FilterChip>
            <span className="text-muted mx-1">|</span>
            <FilterChip active={favoriteOnly} onClick={() => setFavoriteOnly(!favoriteOnly)}>
              ♥ 仅收藏
            </FilterChip>
            <span className="text-muted mx-1">|</span>
            <FilterChip active={timeRange === 'today'} onClick={() => setTimeRange(timeRange === 'today' ? '' : 'today')}>今天</FilterChip>
            <FilterChip active={timeRange === '7days'} onClick={() => setTimeRange(timeRange === '7days' ? '' : '7days')}>最近7天</FilterChip>
            <FilterChip active={timeRange === '30days'} onClick={() => setTimeRange(timeRange === '30days' ? '' : '30days')}>最近30天</FilterChip>
            <span className="flex-1" />
            <button onClick={() => handleClear('non_favorite')} className="text-xs text-muted hover:text-foreground px-2 py-1 rounded hover:bg-card-hover">
              清除非收藏
            </button>
            <button onClick={() => handleClear('all')} className="text-xs text-danger hover:text-danger-hover px-2 py-1 rounded hover:bg-card-hover">
              清空全部
            </button>
          </div>
        </div>

        {/* Content */}
        <div className="flex-1 overflow-y-auto">
          {loading && <div className="px-6 py-4 text-sm text-muted">加载中...</div>}
          {error && <div className="px-6 py-4 text-sm text-danger flex items-center gap-2"><AlertCircle className="w-4 h-4" />{error}</div>}

          {!loading && !error && items.length === 0 && (
              <div className="flex items-center justify-center h-full text-sm text-muted">暂无剪切板记录</div>
          )}

          {items.map(item => (
              <div
                  key={item.id}
                  className="flex items-start gap-3 px-6 py-3 hover:bg-card-hover transition-colors border-b border-border/50 group cursor-pointer"
                  onClick={() => handlePaste(item.id)}
              >
                {item.content_type === 'image' && item.image_path ? (
                    <div className="w-12 h-12 shrink-0 rounded-lg overflow-hidden border border-border bg-surface">
                      <img
                          src={convertFileSrc(item.image_path)}
                          alt="剪切板图片"
                          className="w-full h-full object-cover"
                          onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }}
                      />
                    </div>
                ) : null}
                <div className="flex-1 min-w-0">
                  <div className="text-sm truncate">{item.preview}</div>
                  <div className="flex items-center gap-3 mt-1 text-xs text-muted">
                    <span className={typeColor(item.content_type)}>{typeLabel(item.content_type)}</span>
                    {item.source_app && <span>{item.source_app}</span>}
                    <span className="flex items-center gap-1"><Clock className="w-3 h-3" />{formatTime(item.updated_at)}</span>
                    {item.use_count > 1 && <span>使用{item.use_count}次</span>}
                  </div>
                </div>

                <div className="flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity shrink-0">
                  <button onClick={(e) => { e.stopPropagation(); handleCopy(item.id); }} className="p-1.5 rounded hover:bg-primary-soft text-muted hover:text-primary" title="复制">
                    <Copy className="w-4 h-4" />
                  </button>
                  <button onClick={(e) => { e.stopPropagation(); handleToggleFavorite(item.id); }} className={`p-1.5 rounded hover:bg-primary-soft ${item.is_favorite ? 'text-danger' : 'text-muted hover:text-danger'}`} title={item.is_favorite ? '取消收藏' : '收藏'}>
                    {item.is_favorite ? <Heart className="w-4 h-4 fill-current" /> : <HeartOff className="w-4 h-4" />}
                  </button>
                  <button onClick={(e) => { e.stopPropagation(); handleDelete(item.id); }} className="p-1.5 rounded hover:bg-danger/10 text-muted hover:text-danger" title="删除">
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              </div>
          ))}
        </div>
      </div>
  );
}

function FilterChip({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
      <button
          onClick={onClick}
          className={`px-2.5 py-1 rounded-md transition-colors ${
              active ? 'bg-primary text-white' : 'text-muted hover:text-foreground hover:bg-card-hover'
          }`}
      >
        {children}
      </button>
  );
}

function formatTime(iso: string): string {
  const d = new Date(iso);
  const now = new Date();
  const diffMs = now.getTime() - d.getTime();
  const mins = Math.floor(diffMs / 60000);
  if (mins < 1) return '刚刚';
  if (mins < 60) return `${mins}分钟前`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}小时前`;
  const days = Math.floor(hrs / 24);
  if (days < 7) return `${days}天前`;
  return d.toLocaleDateString('zh-CN');
}
