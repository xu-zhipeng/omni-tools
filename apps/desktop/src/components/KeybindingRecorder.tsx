import { useState, useRef, useEffect } from 'react';
import { X, Play, Square } from 'lucide-react';
import { setHotkeySuppressed } from '../services/api';

interface Props {
    value: string | null;
    onChange: (value: string | null) => void;
    placeholder?: string;
}

// macOS 下 Option/Alt 组合键会使 e.key 返回符号字符（如 Option+V → "√"）。
// 因此必须使用 e.code 获取物理键位标识（如 "KeyV"），然后映射为标准键名。
const CODE_TO_KEY: Record<string, string> = {
    'Space': 'Space',
    'Enter': 'Enter',
    'Escape': 'Esc',
    'Tab': 'Tab',
    'Backspace': 'Backspace',
    'Delete': 'Delete',
    'Home': 'Home',
    'End': 'End',
    'PageUp': 'PageUp',
    'PageDown': 'PageDown',
    'Insert': 'Insert',
    'ArrowUp': 'Up',
    'ArrowDown': 'Down',
    'ArrowLeft': 'Left',
    'ArrowRight': 'Right',
    'Minus': '-',
    'Equal': '=',
    'BracketLeft': '[',
    'BracketRight': ']',
    'Backslash': '\\',
    'Semicolon': ';',
    'Quote': "'",
    'Comma': ',',
    'Period': '.',
    'Slash': '/',
    'Backquote': '`',
};

function formatKeys(e: KeyboardEvent): string {
    const parts: string[] = [];
    if (e.metaKey) parts.push('Command');
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Option');
    if (e.shiftKey) parts.push('Shift');

    // 仅按下修饰键不记录
    if (['Control', 'Meta', 'Alt', 'Shift'].includes(e.key)) {
        return parts.length > 0 ? parts.join('+') : '';
    }

    let key: string;
    if (e.code.startsWith('Key')) {
        key = e.code.slice(3); // KeyV → V, KeyA → A
        key = key.toUpperCase();
    } else if (e.code.startsWith('Digit')) {
        key = e.code.slice(5); // Digit1 → 1
    } else if (e.code.startsWith('F') && e.code.length > 1 && !isNaN(Number(e.code.slice(1)))) {
        key = e.code; // F1, F2, ... F24
    } else {
        key = CODE_TO_KEY[e.code] || e.key.toUpperCase();
    }

    parts.push(key);
    return parts.join('+');
}

export default function KeybindingRecorder({
                                               value,
                                               onChange,
                                               placeholder = '点击设置快捷键',
                                           }: Props) {
    const [recording, setRecording] = useState(false);
    const [tempKeys, setTempKeys] = useState('');
    const capturedKeys = useRef('');
    const containerRef = useRef<HTMLDivElement>(null);

    useEffect(() => {
        if (!recording) return;

        const handler = (e: KeyboardEvent) => {
            e.preventDefault();
            e.stopPropagation();

            const formatted = formatKeys(e);
            if (formatted) {
                capturedKeys.current = formatted;
                setTempKeys(formatted);
            }
        };

        window.addEventListener('keydown', handler);
        return () => window.removeEventListener('keydown', handler);
    }, [recording]);

    // 组件卸载时恢复全局快捷键
    useEffect(() => {
        return () => {
            if (recording) {
                setHotkeySuppressed(false);
            }
        };
    }, [recording]);

    const handleToggleRecording = () => {
        if (recording) {
            // 停止录制 — 恢复全局快捷键
            setHotkeySuppressed(false);
            // 保存本次录制的键
            if (capturedKeys.current) {
                onChange(capturedKeys.current);
            }
            setRecording(false);
            setTempKeys('');
            capturedKeys.current = '';
        } else {
            // 开始录制 — 抑制全局快捷键
            setHotkeySuppressed(true);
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
        ? tempKeys || '按下快捷键组合...'
        : value || placeholder;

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
                    title={recording ? '结束录制' : '录制快捷键'}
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
                    title="清除快捷键"
                >
                    <X className="w-4 h-4" />
                </button>
            )}
        </div>
    );
}
