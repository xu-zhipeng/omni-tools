import { useState, useRef, useEffect } from 'react';
import { X, Play, Square } from 'lucide-react';
import {
    checkAccessibilityPermission,
    openAccessibilitySettings,
    setHotkeySuppressed,
} from '../services/api';
import {
    formatAccelerator,
    isModifierGesture,
    isValidAcceleratorCandidate,
    normalizeModifierGesture,
} from '../utils/keys';
import { translateError } from '../services/i18n';
import { useTranslation } from '../hooks/useTranslation';

interface Props {
    value: string | null;
    onChange: (value: string | null) => void;
    placeholder?: string;
}

// macOS 下 Option/Alt 组合键会使 e.key 返回符号字符（如 Option+V → "√"）。
// 因此必须使用 e.code 获取物理键位标识（如 "KeyV"），然后映射为标准键名（CODE_TO_KEY 定义在 utils/keys.ts）。
function formatKeys(e: KeyboardEvent): string {
    return formatAccelerator(e);
}

async function remindAccessibilityPermissionIfNeeded(accelerator: string, message: string): Promise<boolean> {
    if (!isModifierGesture(accelerator)) return true;

    const trusted = await checkAccessibilityPermission().catch(error => {
        window.alert(translateError(error, 'api.accessibility.check_failed'));
        return false;
    });
    if (trusted) return true;

    const shouldOpen = window.confirm(message);
    if (shouldOpen) {
        await openAccessibilitySettings().catch(() => {});
    }
    return false;
}

export default function KeybindingRecorder({
                                               value,
                                               onChange,
                                               placeholder,
                                           }: Props) {
    const [recording, setRecording] = useState(false);
    const [tempKeys, setTempKeys] = useState('');
    const capturedKeys = useRef('');
    const containerRef = useRef<HTMLDivElement>(null);
    const t = useTranslation();
    // 用 ref 同步追踪录制状态，确保组件卸载时能正确清理（#2B unmount 边缘情况）
    const recordingRef = useRef(false);

    useEffect(() => {
        if (!recording) return;

        const handler = (e: KeyboardEvent) => {
            e.preventDefault();
            e.stopPropagation();

            const formatted = formatKeys(e);
            if (formatted) {
                const normalized = isModifierGesture(formatted)
                    ? normalizeModifierGesture(formatted)
                    : formatted;
                setTempKeys(normalized);
                if (isValidAcceleratorCandidate(normalized)) {
                    capturedKeys.current = normalized;
                }
            }
        };

        window.addEventListener('keydown', handler);
        return () => window.removeEventListener('keydown', handler);
    }, [recording]);

    // 组件卸载时恢复全局快捷键并清理 data 属性
    useEffect(() => {
        return () => {
            delete document.body.dataset.recordingHotkey;
            if (recordingRef.current) {
                setHotkeySuppressed(false);
            }
        };
    }, []);

    const handleToggleRecording = async () => {
        if (recording) {
            // 停止录制 — 恢复全局快捷键
            delete document.body.dataset.recordingHotkey;
            recordingRef.current = false;
            await setHotkeySuppressed(false);
            // 保存本次录制的键
            if (capturedKeys.current) {
                const canSave = await remindAccessibilityPermissionIfNeeded(
                    capturedKeys.current,
                    t('keybinding.accessibility_required'),
                );
                if (canSave) {
                    onChange(capturedKeys.current);
                }
            }
            setRecording(false);
            setTempKeys('');
            capturedKeys.current = '';
        } else {
            // 开始录制 — 抑制全局快捷键和应用内快捷键（#2B）
            document.body.dataset.recordingHotkey = 'true';
            recordingRef.current = true;
            // 先抑制全局快捷键，避免 IPC 时序竞争导致旧快捷键先触发（#2A）
            await setHotkeySuppressed(true);
            setRecording(true);
            setTempKeys('');
            capturedKeys.current = '';
        }
    };

    const handleClear = () => {
        onChange(null);
        setTempKeys('');
        capturedKeys.current = '';
    };

    const displayText = recording
        ? tempKeys || t('keybinding.press_combo')
        : value || placeholder || t('keybinding.placeholder');

    return (
        <div className="flex items-center gap-2">
            <div
                ref={containerRef}
                onClick={recording ? undefined : handleToggleRecording}
                className={`relative flex-1 px-3 py-2 text-sm rounded-lg border transition-colors cursor-pointer ${
                    recording
                        ? 'border-primary bg-primary-soft text-foreground'
                        : value
                            ? 'border-border bg-card text-foreground'
                            : 'border-border bg-card text-muted hover:border-primary'
                }`}
            >
                <span className="pr-8">{displayText}</span>

                <button
                    type="button"
                    onClick={(e) => {
                        e.stopPropagation();
                        handleToggleRecording();
                    }}
                    className={`absolute right-2 top-1/2 -translate-y-1/2 p-0.5 rounded transition-colors ${
                        recording
                            ? 'text-danger hover:text-red-400'
                            : 'text-muted hover:text-foreground'
                    }`}
                    title={recording ? t('keybinding.stop_recording') : t('keybinding.start_recording')}
                >
                    {recording ? (
                        <Square className="w-3.5 h-3.5" fill="currentColor" />
                    ) : (
                        <Play className="w-3.5 h-3.5" fill="currentColor" />
                    )}
                </button>
            </div>

            {value && !recording && (
                <button
                    type="button"
                    onClick={handleClear}
                    className="p-1.5 rounded-lg text-muted hover:text-danger hover:bg-card-hover transition-colors"
                    title={t('keybinding.clear')}
                >
                    <X className="w-4 h-4" />
                </button>
            )}
        </div>
    );
}
