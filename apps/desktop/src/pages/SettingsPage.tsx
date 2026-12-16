import { useState, useEffect } from 'react';
import { RotateCcw, Monitor, Sun, Moon, Download, Upload } from 'lucide-react';
import { getSettings, updateSettings, resetSettings, exportShortcuts, previewImport, importShortcuts, writeTextFile, readTextFile } from '../services/api';
import { save, open } from '@tauri-apps/plugin-dialog';
import { enable, disable } from '@tauri-apps/plugin-autostart';
import KeybindingRecorder from '../components/KeybindingRecorder';
import ImportPreviewDialog from '../components/ImportPreviewDialog';
import { useTranslation } from '../hooks/useTranslation';
import type { AppSettings, ThemeMode, AppLanguage, SearchScope, EmptySearchMode, ImportPreview, ImportResult } from '../types';
import { translateError, setAppLanguage, translateImportWarning } from '../services/i18n';

export default function SettingsPage() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [showImportPreview, setShowImportPreview] = useState(false);
  const [importPreview, setImportPreview] = useState<ImportPreview | null>(null);
  const [importJson, setImportJson] = useState('');
  const [importResult, setImportResult] = useState<ImportResult | null>(null);
  const t = useTranslation();

  const applySettings = (saved: AppSettings) => {
    setSettings(saved);
    setAppLanguage(saved.language);
  };

  useEffect(() => {
    getSettings()
      .then(applySettings)
      .catch(e => setError(translateError(e, 'settings.load_failed')))
      .finally(() => setLoading(false));
  }, []);

  // 主题变化即时应用
  useEffect(() => {
    if (!settings) return;
    if (settings.theme === 'system') {
      document.documentElement.removeAttribute('data-theme');
    } else {
      document.documentElement.setAttribute('data-theme', settings.theme);
    }
  }, [settings?.theme]);

  // 开机自启同步
  useEffect(() => {
    if (!settings) return;
    if (settings.launch_at_login) {
      enable().catch(() => {});
    } else {
      disable().catch(() => {});
    }
  }, [settings?.launch_at_login]);

  const update = async (patch: Partial<AppSettings>) => {
    const current = settings;
    if (!current) return;
    const next = { ...current, ...patch };
    setSettings(next);
    setSaving(true);
    try {
      applySettings(await updateSettings(next));
      setError(null);
    } catch (error) {
      setError(translateError(error, 'settings.save_failed'));
      // 事务可能回滚，以持久化的设置为准。
      await getSettings().then(applySettings).catch(() => {});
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
    if (!window.confirm(t('settings.confirm_reset'))) return;
    setError(null);
    try {
      applySettings(await resetSettings());
    } catch (error) {
      setError(translateError(error, 'api.settings.reset_failed'));
      await getSettings().then(applySettings).catch(() => {});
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
    } catch (error) {
      setError(translateError(error, 'settings.export_failed'));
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
    } catch (error) {
      setError(translateError(error, 'settings.import_failed'));
    }
  };

  const formatImportResult = (result: ImportResult) => {
    const ql = result.quick_links;
    const app = result.app_shortcuts;
    const parts: string[] = [];
    const total = ql.imported + ql.overwritten + app.imported + app.overwritten;
    if (total > 0) parts.push(t('settings.import.success_count', { count: String(total) }));
    const skipped = ql.skipped + app.skipped;
    if (skipped > 0) parts.push(t('settings.import.skipped_count', { count: String(skipped) }));
    const errs = ql.errors + app.errors;
    if (errs > 0) parts.push(t('settings.import.error_count', { count: String(errs) }));
    if (result.warnings.length > 0) parts.push(t('settings.import.warning_count', { count: String(result.warnings.length) }));
    return parts.join(t('common.list_separator'));
  };

  const handleImportConfirm = async (strategy: string) => {
    try {
      const result = await importShortcuts(importJson, strategy);
      setShowImportPreview(false);
      setImportPreview(null);
      setImportJson('');

      setImportResult(result);
    } catch (error) {
      setError(translateError(error, 'settings.import_failed'));
      setShowImportPreview(false);
    }
  };

  const themeOptions: { value: ThemeMode; label: string; icon: typeof Monitor }[] = [
    { value: 'system', label: t('settings.theme.system'), icon: Monitor },
    { value: 'light', label: t('settings.theme.light'), icon: Sun },
    { value: 'dark', label: t('settings.theme.dark'), icon: Moon },
  ];

  const langOptions: { value: AppLanguage; label: string }[] = [
    { value: 'zh-cn', label: '中文' },
    { value: 'en-us', label: 'English' },
  ];

  const scopeOptions: { value: SearchScope | 'all'; label: string }[] = [
    { value: 'all', label: t('settings.search.scope.all') },
    { value: 'clipboard', label: t('settings.search.scope.clipboard') },
    { value: 'quick_link', label: t('settings.search.scope.quick_link') },
    { value: 'app_shortcut', label: t('settings.search.scope.app_shortcut') },
  ];

  const emptySearchOptions: { value: EmptySearchMode; label: string }[] = [
    { value: 'recent', label: t('settings.search.empty.recent') },
    { value: 'frequent', label: t('settings.search.empty.frequent') },
    { value: 'config_order', label: t('settings.search.empty.config_order') },
  ];

  if (loading) {
    return <div className="flex-1 flex items-center justify-center text-sm text-muted">{t('settings.loading')}</div>;
  }

  if (!settings) {
    return <div className="flex-1 flex items-center justify-center text-sm text-danger">{error || t('settings.load_failed')}</div>;
  }

  return (
    <div className="flex-1 overflow-y-auto">
      {error && (
        <div role="alert" className="px-6 py-2 text-sm text-danger bg-danger/5 border-b border-border">{error}</div>
      )}
      <div className="max-w-2xl mx-auto px-6 py-6 space-y-8">
        {/* Header */}
        <div className="flex items-center justify-between">
          <h2 className="text-base font-medium">{t('settings.title')}</h2>
          <button
            onClick={handleReset}
            className="flex items-center gap-2 px-3 py-1.5 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
          >
            <RotateCcw className="w-4 h-4" />
            {t('settings.reset')}
          </button>
        </div>

        {/* General */}
        <Section title={t('settings.section.general')}>
          <div className="flex items-center justify-between">
            <span className="text-sm">{t('settings.theme')}</span>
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
            <span className="text-sm">{t('settings.language')}</span>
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
            <span className="text-sm">{t('settings.launch_at_login')}</span>
            <input
              type="checkbox"
              checked={settings.launch_at_login}
              onChange={e => update({ launch_at_login: e.target.checked })}
              className="rounded"
            />
          </label>
          <div className="flex items-center justify-between">
            <span className="text-sm">{t('settings.close_behavior')}</span>
            <div className="flex gap-1">
              {([
                { value: 'ask' as const, label: t('settings.close.ask') },
                { value: 'exit' as const, label: t('settings.close.exit') },
                { value: 'hide_to_tray' as const, label: t('settings.close.hide_to_tray') },
              ]).map(({ value, label }) => (
                <button
                  key={value}
                  onClick={() => update({ close_behavior: value })}
                  className={`px-3 py-1.5 text-sm rounded-lg border transition-colors ${
                    settings.close_behavior === value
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

        {/* Hotkeys */}
        <Section title={t('settings.section.hotkeys')}>
          <Field label={t('settings.hotkey.open_search')}>
            <KeybindingRecorder
              value={settings.hotkeys.open_search}
              onChange={v => updateNested('hotkeys', { open_search: v })}
            />
          </Field>
          <Field label={t('settings.hotkey.open_clipboard')}>
            <KeybindingRecorder
              value={settings.hotkeys.open_clipboard_history}
              onChange={v => updateNested('hotkeys', { open_clipboard_history: v })}
            />
          </Field>
          <Field label={t('settings.hotkey.open_quick_link')}>
            <KeybindingRecorder
              value={settings.hotkeys.open_quick_link}
              onChange={v => updateNested('hotkeys', { open_quick_link: v })}
            />
          </Field>
          <Field label={t('settings.hotkey.open_app_shortcut')}>
            <KeybindingRecorder
              value={settings.hotkeys.open_app_shortcut}
              onChange={v => updateNested('hotkeys', { open_app_shortcut: v })}
            />
          </Field>
        </Section>

        {/* Clipboard */}
        <Section title={t('settings.section.clipboard')}>
          <label className="flex items-center justify-between">
            <span className="text-sm">{t('settings.clipboard.enabled')}</span>
            <input
              type="checkbox"
              checked={settings.clipboard.enabled}
              onChange={e => updateNested('clipboard', { enabled: e.target.checked })}
              className="rounded"
            />
          </label>
          <div className="flex items-center justify-between">
            <span className="text-sm">{t('settings.clipboard.max_records')}</span>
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
            <span className="text-sm">{t('settings.clipboard.retention_days')}</span>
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
            <span className="text-sm">{t('settings.clipboard.max_text_length')}</span>
            <input
              type="number"
              min={100}
              max={100000}
              value={settings.clipboard.max_text_length}
              onChange={e => updateNested('clipboard', { max_text_length: Number(e.target.value) })}
              className="w-24 px-3 py-1.5 bg-card border border-border rounded-lg text-sm outline-none focus:border-primary text-right"
            />
          </div>
        </Section>

        {/* Quick Link */}
        <Section title={t('settings.section.quick_link')}>
          <label className="flex items-center justify-between">
            <span className="text-sm">{t('settings.quick_link.auto_fetch_icon')}</span>
            <input
              type="checkbox"
              checked={settings.quick_link.auto_fetch_icon}
              onChange={e => updateNested('quick_link', { auto_fetch_icon: e.target.checked })}
              className="rounded"
            />
          </label>
        </Section>

        {/* App Shortcut */}
        <Section title={t('settings.section.app_shortcut')}>
          <label className="flex items-center justify-between">
            <span className="text-sm">{t('settings.app_shortcut.enabled')}</span>
            <input
              type="checkbox"
              checked={settings.app_shortcut.enabled}
              onChange={e => updateNested('app_shortcut', { enabled: e.target.checked })}
              className="rounded"
            />
          </label>
          <label className="flex items-center justify-between">
            <span className="text-sm">{t('settings.app_shortcut.auto_read_icon')}</span>
            <input
              type="checkbox"
              checked={settings.app_shortcut.auto_read_icon}
              onChange={e => updateNested('app_shortcut', { auto_read_icon: e.target.checked })}
              className="rounded"
            />
          </label>
        </Section>

        {/* Search */}
        <Section title={t('settings.section.search')}>
          <div className="flex items-center justify-between">
            <span className="text-sm">{t('settings.search.default_scope')}</span>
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
          <div className="flex items-center justify-between">
            <span className="text-sm">{t('settings.search.empty_mode')}</span>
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
        <Section title={t('settings.section.data')}>
          {importResult && (
            <div className="text-sm text-success bg-success/5 border border-success/20 rounded-lg px-3 py-2">
              <div>{formatImportResult(importResult)}</div>
              {importResult.warnings.length > 0 && (
                <ul className="mt-2 space-y-1 text-warning">
                  {importResult.warnings.map((warning, index) => (
                    <li key={index}>{translateImportWarning(warning)}</li>
                  ))}
                </ul>
              )}
            </div>
          )}
          <div className="flex items-center gap-3">
            <button
              onClick={handleImport}
              className="flex items-center gap-2 px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
            >
              <Download className="w-4 h-4" />
              {t('settings.import_config')}
            </button>
            <button
              onClick={handleExport}
              className="flex items-center gap-2 px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
            >
              <Upload className="w-4 h-4" />
              {t('settings.export_config')}
            </button>
            <span className="text-xs text-muted">{t('settings.manage_data_hint')}</span>
          </div>
        </Section>

        {/* Save indicator */}
        {saving && (
          <div className="text-center text-xs text-muted">{t('settings.saving')}</div>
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
