import { useState, useRef, useEffect } from 'react';
import { X } from 'lucide-react';

interface Props {
  value: string | null;
  onChange: (value: string | null) => void;
  placeholder?: string;
}

const KEY_MAP: Record<string, string> = {
  'Control': 'Ctrl',
  'Meta': 'Command',
  'Alt': 'Option',
  'Shift': 'Shift',
  ' ': 'Space',
};

// Order: modifiers first, then main key
function formatKeys(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.metaKey) parts.push('Command');
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Option');
  if (e.shiftKey) parts.push('Shift');

  let key = e.key;
  // Skip modifier-only keys
  if (['Control', 'Meta', 'Alt', 'Shift'].includes(key)) {
    if (parts.length === 0) return '';
    return parts.join('+');
  }

  key = KEY_MAP[key] || key;
  if (key.length === 1) key = key.toUpperCase();

  parts.push(key);
  return parts.join('+');
}

export default function KeybindingRecorder({ value, onChange, placeholder = '点击录制快捷键' }: Props) {
  const [recording, setRecording] = useState(false);
  const [tempKeys, setTempKeys] = useState('');
  const btnRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!recording) return;
    const handler = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === 'Escape') {
        setRecording(false);
        setTempKeys('');
        return;
      }

      if (e.key === 'Backspace' || e.key === 'Delete') {
        setTempKeys('');
        onChange(null);
        setRecording(false);
        return;
      }

      const formatted = formatKeys(e);
      if (formatted) {
        setTempKeys(formatted);
        // 修饰键（Ctrl/Alt/Shift/Command）单独按下时不停止录制
        if (['Control', 'Meta', 'Alt', 'Shift'].includes(e.key)) {
          return;
        }
        onChange(formatted);
        setRecording(false);
      }
    };

    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [recording, onChange]);

  return (
    <div className="flex items-center gap-2">
      <button
        ref={btnRef}
        type="button"
        onClick={() => { setRecording(true); setTempKeys(''); }}
        className={`flex-1 px-3 py-2 text-sm rounded-lg border transition-colors text-left ${
          recording
            ? 'border-primary bg-primary-soft text-foreground animate-pulse'
            : value
              ? 'border-border bg-card text-foreground'
              : 'border-border bg-card text-muted'
        }`}
      >
        {recording ? '按下快捷键组合...' : value || placeholder}
      </button>
      {value && (
        <button
          type="button"
          onClick={() => onChange(null)}
          className="p-1.5 rounded-lg text-muted hover:text-danger hover:bg-card-hover transition-colors"
        >
          <X className="w-4 h-4" />
        </button>
      )}
    </div>
  );
}
