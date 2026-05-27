// macOS 下 Option/Alt 组合键会使 e.key 返回符号字符（如 Option+V → "√"），
// 因此必须使用 e.code 获取物理键位标识（如 "KeyV"），然后映射为标准键名。

export const CODE_TO_KEY: Record<string, string> = {
    Space: 'Space',
    Enter: 'Enter',
    Escape: 'Esc',
    Tab: 'Tab',
    Backspace: 'Backspace',
    Delete: 'Delete',
    Home: 'Home',
    End: 'End',
    PageUp: 'PageUp',
    PageDown: 'PageDown',
    Insert: 'Insert',
    ArrowUp: 'Up',
    ArrowDown: 'Down',
    ArrowLeft: 'Left',
    ArrowRight: 'Right',
    Minus: '-',
    Equal: '=',
    BracketLeft: '[',
    BracketRight: ']',
    Backslash: '\\',
    Semicolon: ';',
    Quote: "'",
    Comma: ',',
    Period: '.',
    Slash: '/',
    Backquote: '`',
};

/** 从 e.code 提取非修饰键的名称 */
function keyNameFromCode(code: string): string {
    if (code.startsWith('Key')) return code.slice(3).toUpperCase();
    if (code.startsWith('Digit')) return code.slice(5);
    if (code.startsWith('F') && code.length > 1 && !isNaN(Number(code.slice(1)))) {
        return code;
    }
    return CODE_TO_KEY[code] || '';
}

/** 修饰键优先顺序（用于排序） */
const MOD_ORDER: [string, keyof KeyboardEvent][] = [
    ['Command', 'metaKey'],
    ['Ctrl', 'ctrlKey'],
    ['Option', 'altKey'],
    ['Shift', 'shiftKey'],
];

/** 仅含修饰键时返回 true */
const MOD_ONLY = new Set(['Control', 'Meta', 'Alt', 'Shift']);
const ACCELERATOR_MODIFIERS = new Set(['Command', 'Meta', 'Win', 'Super', 'Ctrl', 'Control', 'Option', 'Alt', 'Shift']);
const MODIFIER_GESTURES = new Set([
    'DoubleCommand',
    'DoubleOption',
    'DoubleControl',
    'DoubleShift',
    'Command+Option',
    'Command+Control',
    'Command+Shift',
    'Control+Option',
    'Control+Shift',
    'Option+Shift',
]);

/**
 * 将 KeyboardEvent 转为加速器字符串（如 "Command+Shift+V"）。
 *
 * @param fallbackKey 当 code 无法映射时使用 e.key.toUpperCase() 兜底，默认 true
 */
export function formatAccelerator(e: KeyboardEvent, fallbackKey = true): string {
    const parts: string[] = [];
    for (const [name, prop] of MOD_ORDER) {
        if (e[prop]) parts.push(name);
    }

    if (MOD_ONLY.has(e.key)) return parts.join('+');

    let key = keyNameFromCode(e.code);
    if (!key && fallbackKey) key = e.key.toUpperCase();

    if (key) parts.push(key);
    return parts.join('+');
}

function normalizeModifierName(value: string): string {
    switch (value.trim()) {
        case 'Ctrl':
            return 'Control';
        case 'Alt':
            return 'Option';
        case 'Meta':
        case 'Win':
        case 'Super':
            return 'Command';
        default:
            return value.trim();
    }
}

export function normalizeModifierGesture(accelerator: string): string {
    const trimmed = accelerator.trim();
    if (trimmed.startsWith('Double')) {
        return trimmed;
    }
    return trimmed
        .split('+')
        .map(normalizeModifierName)
        .join('+');
}

export function isModifierGesture(accelerator: string | null | undefined): boolean {
    if (!accelerator) return false;
    return MODIFIER_GESTURES.has(normalizeModifierGesture(accelerator));
}

export function isValidAcceleratorCandidate(accelerator: string): boolean {
    const trimmed = accelerator.trim();
    if (!trimmed) return false;
    if (isModifierGesture(trimmed)) return true;

    const parts = trimmed.split('+').map(part => part.trim()).filter(Boolean);
    if (parts.length < 2) return false;

    const key = parts[parts.length - 1];
    const modifiers = parts.slice(0, -1);
    return !ACCELERATOR_MODIFIERS.has(key) && modifiers.some(part => ACCELERATOR_MODIFIERS.has(part));
}
