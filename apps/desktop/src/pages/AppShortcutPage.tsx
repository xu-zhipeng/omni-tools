import { useState, useEffect, useCallback } from 'react';
import { Search, Terminal, Plus, Pencil, Trash2, Play, Check, FolderOpen } from 'lucide-react';
import { convertFileSrc } from '@tauri-apps/api/core';
import { listAppShortcuts, createAppShortcut, updateAppShortcut, deleteAppShortcut, launchAppShortcut, readAppMetadata, getSettings } from '../services/api';
import { open } from '@tauri-apps/plugin-dialog';
import KeybindingRecorder from '../components/KeybindingRecorder';
import type { AppShortcut, CreateAppShortcutInput, UpdateAppShortcutInput } from '../types';

const IMAGE_EXT_RE = /\.(png|jpg|jpeg|ico|bmp|gif|svg)$/i;
function hasImageExt(p: string | null | undefined): boolean { return !!p && IMAGE_EXT_RE.test(p); }

interface EditState {
  item?: AppShortcut;
  name: string;
  app_path: string;
  app_identifier: string;
  aliases: string;
  group: string;
  description: string;
  enabled: boolean;
  hotkey: string | null;
  sort_weight: number;
}

const emptyForm: EditState = {
  name: '', app_path: '', app_identifier: '', aliases: '', group: '', description: '',
  enabled: true, hotkey: null, sort_weight: 0,
};

export default function AppShortcutPage() {
  const [items, setItems] = useState<AppShortcut[]>([]);
  const [query, setQuery] = useState('');
  const [groupFilter, setGroupFilter] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showForm, setShowForm] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [form, setForm] = useState<EditState>(emptyForm);
  const [saving, setSaving] = useState(false);
  const [autoReadIcon, setAutoReadIcon] = useState(true);

  const loadItems = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await listAppShortcuts(query || undefined, groupFilter || undefined, undefined, 100, 0);
      setItems(res);
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '加载失败');
    } finally {
      setLoading(false);
    }
  }, [query, groupFilter]);

  useEffect(() => { loadItems(); }, [loadItems]);

  // 加载自动读取图标设置
  useEffect(() => {
    getSettings()
      .then((s) => setAutoReadIcon(s.app_shortcut.auto_read_icon))
      .catch(() => {});
  }, []);

  const resetForm = () => { setForm(emptyForm); setEditingId(null); setShowForm(false); };

  const handleEdit = (item: AppShortcut) => {
    setEditingId(item.id);
    setForm({
      item,
      name: item.name,
      app_path: item.app_path || '',
      app_identifier: item.app_identifier || '',
      aliases: item.aliases.join(', '),
      group: item.group || '',
      description: item.description || '',
      enabled: item.enabled,
      hotkey: item.hotkey,
      sort_weight: item.sort_weight,
    });
    setShowForm(true);
  };

  const handleSave = async () => {
    if (!form.name.trim()) return;
    setSaving(true);
    try {
      const aliases = form.aliases.split(',').map(s => s.trim()).filter(Boolean);
      let savedId = editingId;

      if (editingId) {
        const input: UpdateAppShortcutInput = {
          name: form.name.trim(),
          app_path: form.app_path.trim() || null,
          app_identifier: form.app_identifier.trim() || null,
          aliases,
          group: form.group.trim() || null,
          description: form.description.trim() || null,
          enabled: form.enabled,
          hotkey: form.hotkey,
          sort_weight: form.sort_weight,
        };
        await updateAppShortcut(editingId, input);
      } else {
        const input: CreateAppShortcutInput = {
          name: form.name.trim(),
          app_path: form.app_path.trim() || null,
          app_identifier: form.app_identifier.trim() || null,
          aliases,
          group: form.group.trim() || null,
          description: form.description.trim() || null,
          enabled: form.enabled,
          hotkey: form.hotkey,
          sort_weight: form.sort_weight,
        };
        const created = await createAppShortcut(input);
        savedId = created.id;
      }

      // 自动读取图标并保存
      if (autoReadIcon && form.app_path.trim() && savedId) {
        const meta = await readAppMetadata(
          form.app_path.trim(),
          form.app_identifier.trim() || undefined,
        ).catch(() => null);
        const patch: UpdateAppShortcutInput = {};
        if (meta?.icon_path) {
          patch.icon_path = meta.icon_path;
        }
        if (meta?.bundle_identifier) {
          patch.app_identifier = meta.bundle_identifier;
        }
        if (Object.keys(patch).length > 0) {
          await updateAppShortcut(savedId, patch);
        }
      }

      resetForm();
      await loadItems();
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '保存失败');
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (id: string) => {
    if (!window.confirm('确定删除此快捷启动？')) return;
    try {
      await deleteAppShortcut(id);
      await loadItems();
    } catch {}
  };

  const handleLaunch = async (id: string) => {
    try {
      await launchAppShortcut(id);
      await loadItems();
    } catch {}
  };

  const handleBrowse = async () => {
    try {
      setError(null);
      const selected = await open({
        multiple: false,
        title: '选择应用',
        filters: [{
          name: '应用',
          extensions: ['exe', 'lnk', 'app', 'desktop'],
        }],
      });
      if (selected) {
        setForm(prev => ({ ...prev, app_path: selected }));
        // 浏览后自动读取元数据，名称不为空时不覆盖
        fillNameFromPath(selected);
      }
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '选择文件失败');
    }
  };

  const fillNameFromPath = async (path: string) => {
    if (!path.trim()) return;
    const meta = await readAppMetadata(path, undefined).catch(() => null);
    if (!meta) return;
    setForm(prev => ({
      ...prev,
      name: prev.name || meta.name || '',
      app_identifier: meta.bundle_identifier || prev.app_identifier,
    }));
  };

  const handlePathBlur = () => {
    if (!form.name.trim()) {
      fillNameFromPath(form.app_path.trim());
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
              placeholder="搜索应用启动..."
              value={query}
              onChange={e => setQuery(e.target.value)}
            />
          </div>
          <button
            onClick={() => { resetForm(); setShowForm(true); }}
            className="flex items-center gap-2 px-3 py-2 rounded-lg text-sm bg-primary text-white hover:bg-primary-hover transition-colors"
          >
            <Plus className="w-4 h-4" />
            添加快捷启动
          </button>
        </div>
        {groups.length > 0 && (
          <div className="flex items-center gap-2 flex-wrap text-sm">
            <FilterChip active={!groupFilter} onClick={() => setGroupFilter('')}>全部</FilterChip>
            {groups.map(g => (
              <FilterChip key={g} active={groupFilter === g} onClick={() => setGroupFilter(g)}>{g}</FilterChip>
            ))}
          </div>
        )}
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto">
        {loading && <div className="px-6 py-4 text-sm text-muted">加载中...</div>}
        {error && <div className="px-6 py-4 text-sm text-danger">{error}</div>}

        {!loading && !error && items.length === 0 && (
          <div className="flex items-center justify-center h-full text-sm text-muted">暂无应用启动</div>
        )}

        {items.map(item => (
          <div
            key={item.id}
            className="group flex items-start gap-3 px-6 py-3 hover:bg-card-hover transition-colors border-b border-border/50"
          >
            <div className="w-8 h-8 rounded-lg bg-success/10 flex items-center justify-center shrink-0 mt-0.5 overflow-hidden">
              {item.icon_path && hasImageExt(item.icon_path) ? (
                <img src={convertFileSrc(item.icon_path)} alt="" className="w-5 h-5 object-contain" />
              ) : (
                <Terminal className="w-4 h-4 text-success" />
              )}
            </div>
            <div className="flex-1 min-w-0">
              <div className="flex items-center gap-2">
                <span className="text-sm font-medium">{item.name}</span>
                {item.group && <span className="text-xs bg-card-hover px-1.5 py-0.5 rounded text-muted">{item.group}</span>}
                {!item.enabled && <span className="text-xs text-muted">(已禁用)</span>}
                {item.hotkey && (
                  <span className="text-xs bg-primary-soft text-primary px-1.5 py-0.5 rounded font-mono">{item.hotkey}</span>
                )}
              </div>
              <div className="text-xs text-muted truncate mt-0.5">
                {item.app_path || item.app_identifier || '未指定路径'}
              </div>
              {item.aliases.length > 0 && (
                <div className="flex items-center gap-1 mt-1 flex-wrap">
                  {item.aliases.map((a, i) => (
                    <span key={i} className="text-xs bg-surface px-1.5 py-0.5 rounded text-muted">{a}</span>
                  ))}
                </div>
              )}
              <div className="text-xs text-muted mt-1">启动 {item.launch_count} 次</div>
            </div>
            <div className="flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity shrink-0">
              <button onClick={() => handleLaunch(item.id)} className="p-1.5 rounded hover:bg-success/10 text-muted hover:text-success" title="启动">
                <Play className="w-4 h-4" />
              </button>
              <button onClick={() => handleEdit(item)} className="p-1.5 rounded hover:bg-primary-soft text-muted hover:text-primary" title="编辑">
                <Pencil className="w-4 h-4" />
              </button>
              <button onClick={() => handleDelete(item.id)} className="p-1.5 rounded hover:bg-danger/10 text-muted hover:text-danger" title="删除">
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
            <h2 className="text-base font-medium mb-4">{editingId ? '编辑快捷启动' : '添加快捷启动'}</h2>
            <div className="space-y-3">
              <div className="flex gap-3">
                <Field label="名称" className="flex-1">
                  <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.name} onChange={e => setForm({...form, name: e.target.value})} placeholder="应用名称" />
                </Field>
                <Field label="排序权重" className="w-24">
                  <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" type="number" value={form.sort_weight} onChange={e => setForm({...form, sort_weight: Number(e.target.value)})} />
                </Field>
              </div>
              <div className="flex gap-3">
                <Field label="应用路径" className="flex-1">
                  <div className="flex gap-1">
                    <input className="flex-1 px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.app_path} onChange={e => setForm({...form, app_path: e.target.value})} onBlur={handlePathBlur} placeholder="C:/Program Files/..." />
                    <button onClick={handleBrowse} className="flex items-center gap-1 px-2 py-1 text-xs bg-card-hover rounded-lg hover:bg-primary-soft text-muted hover:text-primary transition-colors" title="浏览选择应用">
                      <FolderOpen className="w-3 h-3" />浏览
                    </button>
                  </div>
                </Field>
              </div>
              <Field label="应用标识符">
                <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.app_identifier} onChange={e => setForm({...form, app_identifier: e.target.value})} placeholder="com.example.app (可选)" />
              </Field>
              <Field label="别名（逗号分隔）">
                <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.aliases} onChange={e => setForm({...form, aliases: e.target.value})} placeholder="alias1, alias2" />
              </Field>
              <div className="flex gap-3">
                <Field label="分组" className="flex-1">
                  <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.group} onChange={e => setForm({...form, group: e.target.value})} placeholder="可选" />
                </Field>
                <Field label="描述" className="flex-1">
                  <input className="w-full px-3 py-2 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary" value={form.description} onChange={e => setForm({...form, description: e.target.value})} placeholder="可选" />
                </Field>
              </div>
              <Field label="快捷键">
                <KeybindingRecorder value={form.hotkey} onChange={v => setForm({...form, hotkey: v})} placeholder="点击设置快捷键" />
              </Field>
              <label className="flex items-center gap-2 text-sm cursor-pointer">
                <input type="checkbox" checked={form.enabled} onChange={e => setForm({...form, enabled: e.target.checked})} className="rounded" />
                已启用
              </label>
            </div>
            <div className="flex items-center justify-end gap-2 mt-5">
              <button onClick={resetForm} className="px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors">
                取消
              </button>
              <button onClick={handleSave} disabled={saving || !form.name.trim()} className="flex items-center gap-2 px-4 py-2 text-sm rounded-lg bg-primary text-white hover:bg-primary-hover disabled:opacity-50 transition-colors">
                {saving ? '保存中...' : <><Check className="w-4 h-4" />保存</>}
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
