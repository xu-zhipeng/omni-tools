import { useState, useEffect, useCallback } from 'react';
import {
  Search, Copy, Trash2, Heart, HeartOff, PauseCircle, PlayCircle,
  ChevronDown, Clock, AlertCircle,
} from 'lucide-react';
import { convertFileSrc } from '@tauri-apps/api/core';
import {
  listClipboardItems,
  copyClipboardItem,
  pasteAfterHide,
  deleteClipboardItem,
  toggleClipboardFavorite,
  clearClipboardHistory,
  setClipboardPaused,
} from '../services/api';
import type { ClipboardItem } from '../types';
import { translateError } from '../services/i18n';
import { useTranslation } from '../hooks/useTranslation';

export default function ClipboardPage() {
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [query, setQuery] = useState('');
  const [filterType, setFilterType] = useState<string>('');
  const [favoriteOnly, setFavoriteOnly] = useState(false);
  const [timeRange, setTimeRange] = useState<string>('');
  const [paused, setPaused] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const t = useTranslation();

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
    } catch (error) {
      setError(translateError(error, 'api.clipboard.list_failed'));
    } finally {
      setLoading(false);
    }
  }, [query, filterType, favoriteOnly, timeRange]);

  useEffect(() => { loadItems(); }, [loadItems]);

  const handleCopy = async (id: string) => {
    try {
      await copyClipboardItem(id);
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.clipboard.copy_failed'));
    }
  };

  const handlePaste = async (id: string) => {
    try {
      await pasteAfterHide(() => copyClipboardItem(id, true));
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.clipboard.paste_failed'));
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await deleteClipboardItem(id);
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.clipboard.delete_failed'));
    }
  };

  const handleToggleFavorite = async (id: string) => {
    try {
      await toggleClipboardFavorite(id);
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.clipboard.favorite_failed'));
    }
  };

  const handleClear = async (mode: 'non_favorite' | 'all') => {
    const confirmMsg = mode === 'all'
      ? t('clipboard.confirm_clear_all')
      : t('clipboard.confirm_clear_non_favorite');
    if (!window.confirm(confirmMsg)) return;
    try {
      await clearClipboardHistory(mode);
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.clipboard.clear_failed'));
    }
  };

  const handleTogglePaused = async () => {
    try {
      const now = await setClipboardPaused(!paused);
      setPaused(now);
    } catch (error) {
      setError(translateError(error, 'api.clipboard.pause_failed'));
    }
  };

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
                  placeholder={t('clipboard.search_placeholder')}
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
              {paused ? t('clipboard.resume') : t('clipboard.pause')}
            </button>
          </div>

          {/* Filters */}
          <div className="flex items-center gap-2 flex-wrap text-sm">
            <FilterChip active={!filterType} onClick={() => setFilterType('')}>{t('common.all')}</FilterChip>
            <FilterChip active={filterType === 'text'} onClick={() => setFilterType('text')}>{t('clipboard.type.text')}</FilterChip>
            <FilterChip active={filterType === 'url'} onClick={() => setFilterType('url')}>URL</FilterChip>
            <FilterChip active={filterType === 'code'} onClick={() => setFilterType('code')}>{t('clipboard.type.code')}</FilterChip>
            <FilterChip active={filterType === 'image'} onClick={() => setFilterType('image')}>{t('clipboard.type.image')}</FilterChip>
            <span className="text-muted mx-1">|</span>
            <FilterChip active={favoriteOnly} onClick={() => setFavoriteOnly(!favoriteOnly)}>
              ♥ {t('clipboard.favorite_only')}
            </FilterChip>
            <span className="text-muted mx-1">|</span>
            <FilterChip active={timeRange === 'today'} onClick={() => setTimeRange(timeRange === 'today' ? '' : 'today')}>{t('clipboard.today')}</FilterChip>
            <FilterChip active={timeRange === '7days'} onClick={() => setTimeRange(timeRange === '7days' ? '' : '7days')}>{t('clipboard.last_7_days')}</FilterChip>
            <FilterChip active={timeRange === '30days'} onClick={() => setTimeRange(timeRange === '30days' ? '' : '30days')}>{t('clipboard.last_30_days')}</FilterChip>
            <span className="flex-1" />
            <button onClick={() => handleClear('non_favorite')} className="text-xs text-muted hover:text-foreground px-2 py-1 rounded hover:bg-card-hover">
              {t('clipboard.clear_non_favorite')}
            </button>
            <button onClick={() => handleClear('all')} className="text-xs text-danger hover:text-danger-hover px-2 py-1 rounded hover:bg-card-hover">
              {t('clipboard.clear_all')}
            </button>
          </div>
        </div>

        {/* Content */}
        <div className="flex-1 overflow-y-auto">
          {loading && <div className="px-6 py-4 text-sm text-muted">{t('common.loading')}</div>}
          {error && <div role="alert" className="px-6 py-4 text-sm text-danger flex items-center gap-2"><AlertCircle className="w-4 h-4" />{error}</div>}
          {!loading && !error && items.length === 0 && (
              <div className="flex items-center justify-center h-full text-sm text-muted">{t('clipboard.empty')}</div>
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
                          alt={t('clipboard.image_alt')}
                          className="w-full h-full object-cover"
                          onError={(e) => { (e.target as HTMLImageElement).style.display = 'none'; }}
                      />
                    </div>
                ) : null}
                <div className="flex-1 min-w-0">
                  <div className="text-sm truncate">{item.content_type === 'image' ? t('clipboard.image_alt') : item.preview}</div>
                  <div className="flex items-center gap-3 mt-1 text-xs text-muted">
                    <span className={typeColor(item.content_type)}>{t(`clipboard.type.${item.content_type}`)}</span>
                    {item.source_app && <span>{item.source_app}</span>}
                    <span className="flex items-center gap-1"><Clock className="w-3 h-3" />{formatTime(item.updated_at, t)}</span>
                    {item.use_count > 1 && <span>{t('clipboard.use_count', { count: String(item.use_count) })}</span>}
                  </div>
                </div>

                <div className="flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity shrink-0">
                  <button onClick={(e) => { e.stopPropagation(); handleCopy(item.id); }} className="p-1.5 rounded hover:bg-primary-soft text-muted hover:text-primary" title={t('common.copy')}>
                    <Copy className="w-4 h-4" />
                  </button>
                  <button onClick={(e) => { e.stopPropagation(); handleToggleFavorite(item.id); }} className={`p-1.5 rounded hover:bg-primary-soft ${item.is_favorite ? 'text-danger' : 'text-muted hover:text-danger'}`} title={item.is_favorite ? t('common.unfavorite') : t('common.favorite')}>
                    {item.is_favorite ? <Heart className="w-4 h-4 fill-current" /> : <HeartOff className="w-4 h-4" />}
                  </button>
                  <button onClick={(e) => { e.stopPropagation(); handleDelete(item.id); }} className="p-1.5 rounded hover:bg-danger/10 text-muted hover:text-danger" title={t('common.delete')}>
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

function formatTime(iso: string, t: ReturnType<typeof useTranslation>): string {
  const d = new Date(iso);
  const now = new Date();
  const diffMs = now.getTime() - d.getTime();
  const mins = Math.floor(diffMs / 60000);
  if (mins < 1) return t('time.just_now');
  if (mins < 60) return t('time.minutes_ago', { count: String(mins) });
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return t('time.hours_ago', { count: String(hrs) });
  const days = Math.floor(hrs / 24);
  if (days < 7) return t('time.days_ago', { count: String(days) });
  return d.toLocaleDateString(document.documentElement.lang);
}
