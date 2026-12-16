import { useEffect, useState, useCallback } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getSettings, updateSettings, exitApp, hideApp } from '../services/api';
import { useTranslation } from '../hooks/useTranslation';
import type { CloseBehavior } from '../types';

export default function CloseDialog() {
  const [visible, setVisible] = useState(false);
  const [remember, setRemember] = useState(false);
  const t = useTranslation();

  useEffect(() => {
    const unlisten = listen('show-close-dialog', () => {
      setRemember(false);
      setVisible(true);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const handleAction = useCallback(async (behavior: CloseBehavior) => {
    setVisible(false);
    if (remember) {
      try {
        const settings = await getSettings();
        settings.close_behavior = behavior;
        await updateSettings(settings);
      } catch (e) {
        console.error('保存关闭偏好失败:', e);
      }
    }
    if (behavior === 'exit') {
      await exitApp();
    } else {
      await hideApp();
    }
  }, [remember]);

  if (!visible) return null;

  return (
      <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50">
        <div className="bg-background border border-border rounded-xl shadow-2xl w-full max-w-sm mx-4 overflow-hidden">
          {/* Header */}
          <div className="px-5 pt-5 pb-2">
            <h2 className="text-base font-semibold text-foreground">{t('close_dialog.title')}</h2>
          </div>

          {/* Body */}
          <div className="px-5 py-3 space-y-3">
            <p className="text-sm text-muted leading-relaxed">
              {t('close_dialog.description')}
            </p>
            <p className="text-sm text-muted leading-relaxed">
              {t('close_dialog.tip')}
            </p>

            {/* Checkbox */}
            <label className="flex items-center gap-2 cursor-pointer group pt-1">
              <div className="relative flex items-center justify-center">
                <input
                    type="checkbox"
                    checked={remember}
                    onChange={(e) => setRemember(e.target.checked)}
                    className="peer sr-only"
                />
                <div className="w-4 h-4 rounded border border-border bg-card peer-checked:bg-primary peer-checked:border-primary transition-colors flex items-center justify-center">
                  {remember && (
                      <svg className="w-3 h-3 text-white" fill="none" viewBox="0 0 24 24" stroke="currentColor" strokeWidth={3}>
                        <path strokeLinecap="round" strokeLinejoin="round" d="M5 13l4 4L19 7" />
                      </svg>
                  )}
                </div>
              </div>
              <span className="text-sm text-muted group-hover:text-foreground transition-colors select-none">
              {t('close_dialog.remember')}
            </span>
            </label>
          </div>

          {/* Footer */}
          <div className="px-5 pb-5 pt-2 flex items-center justify-end gap-2">
            <button
                onClick={() => handleAction('hide_to_tray')}
                className="px-4 py-2 text-sm rounded-lg border border-border text-muted hover:text-foreground hover:bg-card-hover transition-colors"
            >
              {t('close_dialog.hide_to_tray')}
            </button>
            <button
                onClick={() => handleAction('exit')}
                className="px-4 py-2 text-sm rounded-lg bg-danger text-white hover:bg-danger/90 transition-colors"
            >
              {t('close_dialog.exit')}
            </button>
          </div>
        </div>
      </div>
  );
}
