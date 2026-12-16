import { useState, useEffect, useCallback } from 'react';
import { Search, Globe, Plus, Pencil, Trash2, ExternalLink, Image, X, Check } from 'lucide-react';
import { convertFileSrc } from '@tauri-apps/api/core';
import { listQuickLinks, createQuickLink, updateQuickLink, deleteQuickLink, openQuickLink, fetchQuickLinkIcon } from '../services/api';
import { translateError } from '../services/i18n';
import { useTranslation } from '../hooks/useTranslation';
import type { QuickLink, CreateQuickLinkInput, UpdateQuickLinkInput } from '../types';

const IMAGE_EXT_RE = /\.(png|jpg|jpeg|ico|bmp|gif|svg)$/i;
function hasImageExt(p: string | null | undefined): boolean { return !!p && IMAGE_EXT_RE.test(p); }

interface EditState {
  item?: QuickLink;
  name: string;
  url: string;
  aliases: string;
  group: string;
  description: string;
  enabled: boolean;
  sort_weight: number;
}

const emptyForm: EditState = {
  name: '', url: '', aliases: '', group: '', description: '',
  enabled: true, sort_weight: 0,
};

export default function QuickLinkPage() {
  const [items, setItems] = useState<QuickLink[]>([]);
  const [query, setQuery] = useState('');
  const [groupFilter, setGroupFilter] = useState('');
  const [loading, setLoading] = useState(false);
  const [showForm, setShowForm] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [form, setForm] = useState<EditState>(emptyForm);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const t = useTranslation();

  const loadItems = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await listQuickLinks(query || undefined, groupFilter || undefined, undefined, 100, 0);
      setItems(res);
    } catch (error) {
      setError(translateError(error, 'api.quick_link.list_failed'));
    } finally {
      setLoading(false);
    }
  }, [query, groupFilter]);

  useEffect(() => { loadItems(); }, [loadItems]);

  const resetForm = () => { setForm(emptyForm); setEditingId(null); setShowForm(false); };

  const handleEdit = (item: QuickLink) => {
    setEditingId(item.id);
    setForm({
      item,
      name: item.name,
      url: item.url,
      aliases: item.aliases.join(', '),
      group: item.group || '',
      description: item.description || '',
      enabled: item.enabled,
      sort_weight: item.sort_weight,
    });
    setShowForm(true);
  };

  const handleSave = async () => {
    if (!form.name.trim() || !form.url.trim()) return;
    setSaving(true);
    try {
      const aliases = form.aliases.split(',').map(s => s.trim()).filter(Boolean);
      if (editingId) {
        const input: UpdateQuickLinkInput = {
          name: form.name.trim(),
          url: form.url.trim(),
          aliases,
          group: form.group.trim() || null,
          description: form.description.trim() || null,
          enabled: form.enabled,
          sort_weight: form.sort_weight,
        };
        await updateQuickLink(editingId, input);
      } else {
        const input: CreateQuickLinkInput = {
          name: form.name.trim(),
          url: form.url.trim(),
          aliases,
          group: form.group.trim() || null,
          description: form.description.trim() || null,
          enabled: form.enabled,
          sort_weight: form.sort_weight,
        };
        await createQuickLink(input);
      }
      resetForm();
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.quick_link.save_failed'));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (id: string) => {
    if (!window.confirm(t('quick_link.confirm_delete'))) return;
    try {
      await deleteQuickLink(id);
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.quick_link.delete_failed'));
    }
  };

  const handleOpen = async (id: string) => {
    try {
      await openQuickLink(id);
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.quick_link.open_failed'));
    }
  };

  const handleFetchIcon = async (id: string) => {
    try {
      await fetchQuickLinkIcon(id);
      await loadItems();
    } catch (error) {
      setError(translateError(error, 'api.quick_link.icon_failed'));
    }
  };

  const groups = Array.from(new Set(items.map(i => i.group).filter(Boolean) as string[]));

  return (
    <div className="flex-1 flex flex-col h-full">
      {/* Toolbar */}
      <div className="px-6 py-4 border-b border-border space-y-3">
        <div className="flex items-center gap-3">
          <div className="flex-1 relative">
            <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-muted" />
            <input
              className="w-full pl-9 pr-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary"
              placeholder={t('quick_link.search_placeholder')}
              value={query}
              onChange={e => setQuery(e.target.value)}
            />
          </div>
          <button
            onClick={() => { resetForm(); setShowForm(true); }}
            className="flex items-center gap-2 px-3 py-2 rounded-lg text-sm bg-primary text-white hover:bg-primary-hover transition-colors"
          >
            <Plus className="w-4 h-4" />
            {t('quick_link.new')}
          </button>
        </div>
        {groups.length > 0 && (
          <div className="flex items-center gap-2 flex-wrap text-sm">
            <FilterChip active={!groupFilter} onClick={() => setGroupFilter('')}>{t('common.all')}</FilterChip>
            {groups.map(g => (
              <FilterChip key={g} active={groupFilter === g} onClick={() => setGroupFilter(g)}>{g}</FilterChip>
            ))}
          </div>
        )}
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto">
        {loading && <div className="px-6 py-4 text-sm text-muted">{t('common.loading')}</div>}
        {error && <div role="alert" className="px-6 py-4 text-sm text-danger">{error}</div>}
        {!loading && !error && items.length === 0 && (
          <div className="flex items-center justify-center h-full text-sm text-muted">{t('quick_link.empty')}</div>
        )}

        {items.map(item => (
          <div
            key={item.id}
            className="group flex items-start gap-3 px-6 py-3 hover:bg-card-hover transition-colors border-b border-border/50"
          >
            <div className="w-8 h-8 rounded-lg bg-primary-soft flex items-center justify-center shrink-0 mt-0.5 overflow-hidden">
              {item.icon_path && hasImageExt(item.icon_path) ? (
                <img src={convertFileSrc(item.icon_path)} alt="" className="w-5 h-5 object-contain" />
              ) : (
                <Globe className="w-4 h-4 text-primary" />
              )}
            </div>
            <div className="flex-1 min-w-0">
              <div className="flex items-center gap-2">
                <span className="text-sm font-medium">{item.name}</span>
                {item.group && <span className="text-xs bg-card-hover px-1.5 py-0.5 rounded text-muted">{item.group}</span>}
                {!item.enabled && <span className="text-xs text-muted">({t('common.disabled')})</span>}
              </div>
              <div className="text-xs text-muted truncate mt-0.5">{item.url}</div>
              {item.aliases.length > 0 && (
                <div className="flex items-center gap-1 mt-1 flex-wrap">
                  {item.aliases.map((a, i) => (
                    <span key={i} className="text-xs bg-surface px-1.5 py-0.5 rounded text-muted">{a}</span>
                  ))}
                </div>
              )}
              {item.description && (
                <div className="text-xs text-muted mt-1">{item.description}</div>
              )}
              <div className="text-xs text-muted mt-1">{t('quick_link.open_count', { count: String(item.open_count) })}</div>
            </div>
            <div className="flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity shrink-0">
              <button onClick={() => handleOpen(item.id)} className="p-1.5 rounded hover:bg-primary-soft text-muted hover:text-primary" title={t('common.open')}>
                <ExternalLink className="w-4 h-4" />
              </button>
              <button onClick={() => handleFetchIcon(item.id)} className="p-1.5 rounded hover:bg-primary-soft text-muted hover:text-primary" title={t('quick_link.fetch_icon')}>
                <Image className="w-4 h-4" />
              </button>
              <button onClick={() => handleEdit(item)} className="p-1.5 rounded hover:bg-primary-soft text-muted hover:text-primary" title={t('common.edit')}>
                <Pencil className="w-4 h-4" />
              </button>
              <button onClick={() => handleDelete(item.id)} className="p-1.5 rounded hover:bg-danger/10 text-muted hover:text-danger" title={t('common.delete')}>
                <Trash2 className="w-4 h-4" />
              </button>
            </div>
          </div>
        ))}
      </div>

      {/* Modal */}
      {showForm && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40">
          <div className="bg-background border border-border rounded-xl shadow-xl w-full max-w-lg mx-4 p-6" onClick={e => e.stopPropagation()}>
            <h2 className="text-base font-medium mb-4">{editingId ? t('quick_link.edit') : t('quick_link.new')}</h2>
            <div className="space-y-3">
              <div className="flex gap-3">
                <Field label={t('common.name')} className="flex-1">
                  <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.name} onChange={e => setForm({...form, name: e.target.value})} placeholder={t('quick_link.name_placeholder')} />
                </Field>
                <Field label={t('common.sort_weight')} className="w-24">
                  <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" type="number" value={form.sort_weight} onChange={e => setForm({...form, sort_weight: Number(e.target.value)})} />
                </Field>
              </div>
              <Field label="URL">
                <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.url} onChange={e => setForm({...form, url: e.target.value})} placeholder="https://..." />
              </Field>
              <Field label={t('common.aliases')}>
                <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.aliases} onChange={e => setForm({...form, aliases: e.target.value})} placeholder="alias1, alias2" />
              </Field>
              <div className="flex gap-3">
                <Field label={t('common.group')} className="flex-1">
                    <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.group} onChange={e => setForm({...form, group: e.target.value})} placeholder={t('common.optional')} />
                </Field>
                <Field label={t('common.description')} className="flex-1">
                    <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.description} onChange={e => setForm({...form, description: e.target.value})} placeholder={t('common.optional')} />
                </Field>
              </div>
              <label className="flex items-center gap-2 text-sm cursor-pointer">
                <input type="checkbox" checked={form.enabled} onChange={e => setForm({...form, enabled: e.target.checked})} className="rounded" />
                {t('common.enabled')}
              </label>
            </div>
            <div className="flex items-center justify-end gap-2 mt-5">
              <button onClick={resetForm} className="px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors">
                {t('common.cancel')}
              </button>
              <button onClick={handleSave} disabled={saving || !form.name.trim() || !form.url.trim()} className="flex items-center gap-2 px-4 py-2 text-sm rounded-lg bg-primary text-white hover:bg-primary-hover disabled:opacity-50 transition-colors">
                {saving ? t('common.saving') : <><Check className="w-4 h-4" />{t('common.save')}</>}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function FilterChip({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button onClick={onClick} className={`px-2.5 py-1 rounded-md transition-colors ${active ? 'bg-primary text-white' : 'text-muted hover:text-foreground hover:bg-card-hover'}`}>
      {children}
    </button>
  );
}

function Field({ label, className, children }: { label: string; className?: string; children: React.ReactNode }) {
  return (
    <div className={className}>
      <label className="block text-xs text-muted mb-1">{label}</label>
      {children}
    </div>
  );
}
