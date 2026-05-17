import { useState, useEffect } from 'react';
import { RotateCcw, Monitor, Sun, Moon, Download, Upload } from 'lucide-react';
import { getSettings, updateSettings, resetSettings, exportShortcuts, previewImport, importShortcuts, writeTextFile, readTextFile } from '../services/api';
import { save, open } from '@tauri-apps/plugin-dialog';
import KeybindingRecorder from '../components/KeybindingRecorder';
import ImportPreviewDialog from '../components/ImportPreviewDialog';
import type { AppSettings, ThemeMode, AppLanguage, SearchScope, EmptySearchMode, ImportPreview } from '../types';

export default function SettingsPage() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showImportPreview, setShowImportPreview] = useState(false);
  const [importPreview, setImportPreview] = useState<ImportPreview | null>(null);
  const [importJson, setImportJson] = useState('');
  const [importResult, setImportResult] = useState<string | null>(null);

  useEffect(() => {
    setLoading(true);
    getSettings()
      .then(setSettings)
      .catch(e => setError(typeof e === 'string' ? e : e?.message || '加载设置失败'))
      .finally(() => setLoading(false));
  }, []);

  const update = async (patch: Partial<AppSettings>) => {
    const current = settings;
    if (!current) return;
    const next = { ...current, ...patch };
    setSettings(next);
    setSaving(true);
    try {
      const saved = await updateSettings(next);
      setSettings(saved);
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '保存设置失败');
      // Reload on failure
      getSettings().then(setSettings).catch(() => {});
    } finally {
      setSaving(false);
    }
  };

  const updateNested = <K extends keyof AppSettings>(key: K, patch: Partial<AppSettings[K]>) => {
    const current = settings;
    if (!current) return;
    const merged = Object.assign({}, current[key], patch);
    update({ [key]: merged } as Partial<AppSettings>);
  };

  const handleReset = async () => {
    if (!window.confirm('确定重置所有设置为默认值？')) return;
    setError(null);
    try {
      const defaults = await resetSettings();
      setSettings(defaults);
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '重置失败');
      // 数据库已在后端更新，重新加载确保 UI 与服务端同步
      getSettings().then(setSettings).catch(() => {});
    }
  };

  const handleExport = async () => {
    setError(null);
    setImportResult(null);
    try {
      const json = await exportShortcuts(); // undefined = 导出全部
      const now = new Date().toISOString().slice(0, 10);
      const filePath = await save({
        defaultPath: `omni-backup-${now}.json`,
        filters: [{ name: 'JSON', extensions: ['json'] }],
      });
      if (filePath) {
        await writeTextFile(filePath, json);
      }
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '导出失败');
    }
  };

  const handleImport = async () => {
    setError(null);
    setImportResult(null);
    try {
      const filePath = await open({
        filters: [{ name: 'JSON', extensions: ['json'] }],
        multiple: false,
      });
      if (!filePath) return;

      const content = await readTextFile(filePath as string);
      const preview = await previewImport(content);
      setImportPreview(preview);
      setImportJson(content);
      setShowImportPreview(true);
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '导入失败');
    }
  };

  const handleImportConfirm = async (strategy: string) => {
    try {
      const result = await importShortcuts(importJson, strategy);
      setShowImportPreview(false);
      setImportPreview(null);
      setImportJson('');

      const ql = result.quick_links;
      const app = result.app_shortcuts;
      const parts: string[] = [];
      const total = ql.imported + ql.overwritten + app.imported + app.overwritten;
      if (total > 0) parts.push(`成功导入 ${total} 项`);
      const skipped = ql.skipped + app.skipped;
      if (skipped > 0) parts.push(`跳过 ${skipped} 项`);
      const errs = ql.errors + app.errors;
      if (errs > 0) parts.push(`${errs} 项失败`);
      if (result.warnings.length > 0) parts.push(`${result.warnings.length} 个警告`);
      setImportResult(parts.join('，'));
    } catch (e: any) {
      setError(typeof e === 'string' ? e : e?.message || '导入失败');
      setShowImportPreview(false);
    }
  };

  const themeOptions: { value: ThemeMode; label: string; icon: typeof Monitor }[] = [
    { value: 'system', label: '跟随系统', icon: Monitor },
    { value: 'light', label: '浅色', icon: Sun },
    { value: 'dark', label: '深色', icon: Moon },
  ];

  const langOptions: { value: AppLanguage; label: string }[] = [
    { value: 'zh-cn', label: '中文' },
    { value: 'en-us', label: 'English' },
  ];

  const scopeOptions: { value: SearchScope | 'all'; label: string }[] = [
    { value: 'all', label: '全部' },
    { value: 'clipboard', label: '剪切板' },
    { value: 'quick_link', label: '网页快开' },
    { value: 'app_shortcut', label: '应用启动' },
  ];

  const emptySearchOptions: { value: EmptySearchMode; label: string }[] = [
    { value: 'recent', label: '最近使用' },
    { value: 'frequent', label: '频繁使用' },
    { value: 'config_order', label: '配置顺序' },
  ];

  if (loading) {
    return <div className="flex-1 flex items-center justify-center text-sm text-muted">加载设置中...</div>;
  }

  if (!settings) {
    return <div className="flex-1 flex items-center justify-center text-sm text-danger">{error || '无法加载设置'}</div>;
  }

  return (
    <div className="flex-1 overflow-y-auto">
      {error && (
        <div className="px-6 py-2 text-sm text-danger bg-danger/5 border-b border-border">{error}</div>
      )}

      <div className="max-w-2xl mx-auto px-6 py-6 space-y-8">
        {/* Header */}
        <div className="flex items-center justify-between">
          <h2 className="text-base font-medium">设置</h2>
          <button
            onClick={handleReset}
            className="flex items-center gap-2 px-3 py-1.5 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
          >
            <RotateCcw className="w-4 h-4" />
            重置
          </button>
        </div>

        {/* General */}
        <Section title="通用">
          <div className="flex items-center justify-between">
            <span className="text-sm">主题</span>
            <div className="flex gap-1">
              {themeOptions.map(({ value, label, icon: Icon }) => (
                <button
                  key={value}
                  onClick={() => update({ theme: value })}
                  className={`flex items-center gap-1.5 px-3 py-1.5 text-sm rounded-lg border transition-colors ${
                    settings.theme === value
                      ? 'border-primary bg-primary-soft text-primary'
                      : 'border-border text-muted hover:text-foreground hover:bg-card-hover'
                  }`}
                >
                  <Icon className="w-4 h-4" />
                  {label}
                </button>
              ))}
            </div>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-sm">语言</span>
            <div className="flex gap-1">
              {langOptions.map(({ value, label }) => (
                <button
                  key={value}
                  onClick={() => update({ language: value })}
                  className={`px-3 py-1.5 text-sm rounded-lg border transition-colors ${
                    settings.language === value
                      ? 'border-primary bg-primary-soft text-primary'
                      : 'border-border text-muted hover:text-foreground hover:bg-card-hover'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
          <label className="flex items-center justify-between">
            <span className="text-sm">开机自启</span>
            <input
              type="checkbox"
              checked={settings.launch_at_login}
              onChange={e => update({ launch_at_login: e.target.checked })}
              className="rounded"
            />
          </label>
        </Section>

        {/* Hotkeys */}
        <Section title="快捷键">
          <Field label="打开统一搜索">
            <KeybindingRecorder
              value={settings.hotkeys.open_search}
              onChange={v => updateNested('hotkeys', { open_search: v })}
            />
          </Field>
          <Field label="打开剪切板历史">
            <KeybindingRecorder
              value={settings.hotkeys.open_clipboard_history}
              onChange={v => updateNested('hotkeys', { open_clipboard_history: v })}
            />
          </Field>
          <Field label="打开网页快开">
            <KeybindingRecorder
              value={settings.hotkeys.open_quick_link}
              onChange={v => updateNested('hotkeys', { open_quick_link: v })}
            />
          </Field>
          <Field label="打开应用启动">
            <KeybindingRecorder
              value={settings.hotkeys.open_app_shortcut}
              onChange={v => updateNested('hotkeys', { open_app_shortcut: v })}
            />
          </Field>
        </Section>

        {/* Clipboard */}
        <Section title="剪切板">
          <label className="flex items-center justify-between">
            <span className="text-sm">启用剪切板监控</span>
            <input
              type="checkbox"
              checked={settings.clipboard.enabled}
              onChange={e => updateNested('clipboard', { enabled: e.target.checked })}
              className="rounded"
            />
          </label>
          <div className="flex items-center justify-between">
            <span className="text-sm">最大记录数</span>
            <input
              type="number"
              min={10}
              max={10000}
              value={settings.clipboard.max_records}
              onChange={e => updateNested('clipboard', { max_records: Number(e.target.value) })}
              className="w-24 px-3 py-1.5 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary text-right"
            />
          </div>
          <div className="flex items-center justify-between">
            <span className="text-sm">保留天数</span>
            <input
              type="number"
              min={1}
              max={365}
              value={settings.clipboard.retention_days}
              onChange={e => updateNested('clipboard', { retention_days: Number(e.target.value) })}
              className="w-24 px-3 py-1.5 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary text-right"
            />
          </div>
          <div className="flex items-center justify-between">
            <span className="text-sm">最大文本长度</span>
            <input
              type="number"
              min={100}
              max={100000}
              value={settings.clipboard.max_text_length}
              onChange={e => updateNested('clipboard', { max_text_length: Number(e.target.value) })}
              className="w-24 px-3 py-1.5 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary text-right"
            />
          </div>
          <label className="flex items-center justify-between">
            <span className="text-sm">自动粘贴</span>
            <input
              type="checkbox"
              checked={settings.clipboard.auto_paste}
              onChange={e => updateNested('clipboard', { auto_paste: e.target.checked })}
              className="rounded"
            />
          </label>
        </Section>

        {/* Quick Link */}
        <Section title="网页快开">
          <label className="flex items-center justify-between">
            <span className="text-sm">自动获取图标</span>
            <input
              type="checkbox"
              checked={settings.quick_link.auto_fetch_icon}
              onChange={e => updateNested('quick_link', { auto_fetch_icon: e.target.checked })}
              className="rounded"
            />
          </label>
        </Section>

        {/* App Shortcut */}
        <Section title="应用启动">
          <label className="flex items-center justify-between">
            <span className="text-sm">启用应用启动</span>
            <input
              type="checkbox"
              checked={settings.app_shortcut.enabled}
              onChange={e => updateNested('app_shortcut', { enabled: e.target.checked })}
              className="rounded"
            />
          </label>
          <label className="flex items-center justify-between">
            <span className="text-sm">自动读取图标</span>
            <input
              type="checkbox"
              checked={settings.app_shortcut.auto_read_icon}
              onChange={e => updateNested('app_shortcut', { auto_read_icon: e.target.checked })}
              className="rounded"
            />
          </label>
          <label className="flex items-center justify-between">
            <span className="text-sm">保存时验证路径</span>
            <input
              type="checkbox"
              checked={settings.app_shortcut.validate_path_on_save}
              onChange={e => updateNested('app_shortcut', { validate_path_on_save: e.target.checked })}
              className="rounded"
            />
          </label>
        </Section>

        {/* Search */}
        <Section title="搜索">
          <div className="flex items-center justify-between">
            <span className="text-sm">默认搜索范围</span>
            <div className="flex gap-1">
              {scopeOptions.map(({ value, label }) => (
                <button
                  key={value}
                  onClick={() => updateNested('search', { default_scope: value as SearchScope })}
                  className={`px-3 py-1.5 text-sm rounded-lg border transition-colors ${
                    settings.search.default_scope === value
                      ? 'border-primary bg-primary-soft text-primary'
                      : 'border-border text-muted hover:text-foreground hover:bg-card-hover'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
          <label className="flex items-center justify-between">
            <span className="text-sm">记住上次搜索范围</span>
            <input
              type="checkbox"
              checked={settings.search.remember_last_scope}
              onChange={e => updateNested('search', { remember_last_scope: e.target.checked })}
              className="rounded"
            />
          </label>
          <label className="flex items-center justify-between">
            <span className="text-sm">关闭时清除搜索内容</span>
            <input
              type="checkbox"
              checked={settings.search.clear_query_on_close}
              onChange={e => updateNested('search', { clear_query_on_close: e.target.checked })}
              className="rounded"
            />
          </label>
          <div className="flex items-center justify-between">
            <span className="text-sm">空搜索时展示</span>
            <div className="flex gap-1">
              {emptySearchOptions.map(({ value, label }) => (
                <button
                  key={value}
                  onClick={() => updateNested('search', { empty_search_mode: value })}
                  className={`px-3 py-1.5 text-sm rounded-lg border transition-colors ${
                    settings.search.empty_search_mode === value
                      ? 'border-primary bg-primary-soft text-primary'
                      : 'border-border text-muted hover:text-foreground hover:bg-card-hover'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
        </Section>

        {/* Data Management */}
        <Section title="数据管理">
          {importResult && (
            <div className="text-sm text-success bg-success/5 border border-success/20 rounded-lg px-3 py-2">
              {importResult}
            </div>
          )}
          <div className="flex items-center gap-3">
            <button
              onClick={handleImport}
              className="flex items-center gap-2 px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
            >
              <Download className="w-4 h-4" />
              导入配置
            </button>
            <button
              onClick={handleExport}
              className="flex items-center gap-2 px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
            >
              <Upload className="w-4 h-4" />
              导出配置
            </button>
            <span className="text-xs text-muted">管理网页快开和应用启动</span>
          </div>
        </Section>

        {/* Save indicator */}
        {saving && (
          <div className="text-center text-xs text-muted">保存中...</div>
        )}
      </div>

      {/* Import Preview Dialog */}
      {showImportPreview && importPreview && (
        <ImportPreviewDialog
          preview={importPreview}
          onConfirm={handleImportConfirm}
          onCancel={() => { setShowImportPreview(false); setImportPreview(null); setImportJson(''); }}
        />
      )}
    </div>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section>
      <h3 className="text-xs font-medium text-muted uppercase tracking-wider mb-3">{title}</h3>
      <div className="bg-card border border-border rounded-xl p-4 space-y-4">
        {children}
      </div>
    </section>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div>
      <label className="block text-xs text-muted mb-1.5">{label}</label>
      {children}
    </div>
  );
}
