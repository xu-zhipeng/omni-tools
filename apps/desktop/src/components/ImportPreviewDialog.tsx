import { useState } from 'react';
import { AlertTriangle, Download, X } from 'lucide-react';
import { useTranslation } from '../hooks/useTranslation';
import { translateImportWarning } from '../services/i18n';
import type { ImportPreview } from '../types';

interface Props {
  preview: ImportPreview;
  onConfirm: (strategy: string) => void;
  onCancel: () => void;
}

export default function ImportPreviewDialog({ preview, onConfirm, onCancel }: Props) {
  const [strategy, setStrategy] = useState('skip');
  const t = useTranslation();

  const conflictCount =
    preview.quick_links.filter((i) => i.action === 'conflict').length +
    preview.app_shortcuts.filter((i) => i.action === 'conflict').length;

  const totalItems = preview.total_quick_links + preview.total_app_shortcuts;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40" onClick={onCancel}>
      <div
        className="bg-background border border-border rounded-xl shadow-xl w-full max-w-lg mx-4 max-h-[80vh] flex flex-col"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between px-6 py-4 border-b border-border">
          <h2 className="text-base font-medium">{t('import_preview.title')}</h2>
          <button onClick={onCancel} className="p-1 rounded hover:bg-card-hover text-muted hover:text-foreground">
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="px-6 py-4 space-y-4 overflow-y-auto flex-1">
          {/* 统计概览 */}
          <div className="grid grid-cols-2 gap-3">
            <div className="bg-card rounded-lg p-3 text-center">
              <div className="text-2xl font-bold text-primary">{preview.total_quick_links}</div>
              <div className="text-xs text-muted mt-1">{t('import_preview.quick_links')}</div>
            </div>
            <div className="bg-card rounded-lg p-3 text-center">
              <div className="text-2xl font-bold text-primary">{preview.total_app_shortcuts}</div>
              <div className="text-xs text-muted mt-1">{t('import_preview.app_shortcuts')}</div>
            </div>
          </div>

          {totalItems === 0 && (
            <div className="text-sm text-muted text-center py-4">{t('import_preview.empty')}</div>
          )}

          {/* 冲突提示 */}
          {conflictCount > 0 && (
            <div className="flex items-start gap-2 p-3 bg-warning/10 border border-warning/30 rounded-lg">
              <AlertTriangle className="w-4 h-4 text-warning shrink-0 mt-0.5" />
              <div className="text-sm">
                <span className="font-medium text-warning">
                {t('import_preview.conflict_title', { count: String(conflictCount) })}
                </span>
                <div className="text-muted text-xs mt-1">
                {t('import_preview.conflict_hint')}
                </div>
              </div>
            </div>
          )}

          {/* 警告信息 */}
          {preview.warnings.length > 0 && (
            <div className="space-y-1">
              <div className="text-xs font-medium text-muted">{t('import_preview.warnings')}</div>
              {preview.warnings.map((w, i) => (
                <div key={i} className="flex items-start gap-2 text-xs text-warning">
                  <AlertTriangle className="w-3 h-3 shrink-0 mt-0.5" />
                  <span>{translateImportWarning(w)}</span>
                </div>
              ))}
            </div>
          )}

          {/* 冲突项列表 */}
          {conflictCount > 0 && (
            <div className="space-y-1 max-h-40 overflow-y-auto">
              <div className="text-xs font-medium text-muted">{t('import_preview.conflicts')}</div>
              {[...preview.quick_links, ...preview.app_shortcuts]
                .filter((i) => i.action === 'conflict')
                .map((item, i) => (
                  <div key={i} className="text-xs text-muted flex items-center gap-1.5 py-0.5">
                    <span className="w-1.5 h-1.5 rounded-full bg-warning shrink-0" />
                    {item.name}
                  </div>
                ))}
            </div>
          )}
        </div>

        {/* 底部操作 */}
        <div className="px-6 py-4 border-t border-border flex items-center justify-between">
          <select
            className="text-xs px-2 py-1.5 bg-card border border-border rounded-lg outline-none text-muted"
            value={strategy}
            onChange={(e) => setStrategy(e.target.value)}
          >
            <option value="skip">{t('import_preview.strategy.skip')}</option>
            <option value="overwrite">{t('import_preview.strategy.overwrite')}</option>
            <option value="duplicate">{t('import_preview.strategy.duplicate')}</option>
          </select>
          <div className="flex items-center gap-2">
            <button
              onClick={onCancel}
              className="px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
            >
              {t('common.cancel')}
            </button>
            <button
              onClick={() => onConfirm(strategy)}
              disabled={totalItems === 0}
              className="flex items-center gap-2 px-4 py-2 text-sm rounded-lg bg-primary text-white hover:bg-primary-hover disabled:opacity-50 transition-colors"
            >
              <Download className="w-4 h-4" />
              {t('import_preview.confirm')}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
