//! macOS 全局快捷键 —— `CGEventTap` 实现
//!
//! 使用 Core Graphics 事件回调 API 在 HID 层级捕获键盘事件，
//! 支持**消费（consume）**匹配的快捷键，防止事件传递到活跃应用。
//!
//! ## 与前一版本（NSEvent 全局监听）的区别
//! - 之前：`NSEvent.addGlobalMonitorForEventsMatchingMask` 只读监听，无法阻止按键传递
//! - 现在：`CGEventTapCreate` 可在回调中返回 NULL 来消费事件，彻底阻止字符输入
//!
//! ## 修复场景
//! Option+V 在 macOS 布局下会输入「√」字符，旧实现无法拦截，导致粘贴内容前出现
//! 多余字符（√5555）。CGEventTap 可以在 HID 层级拦截并消费该事件，使活跃应用
//! 完全收不到这个按键。
//!
//! ## 权限
//! 自 macOS 10.15 起需要**辅助功能（Accessibility）权限**。
//! 用户需在「系统设置 → 隐私与安全性 → 辅助功能」中授予权限。
//! 非 listen-only 模式需要此权限才能消费事件。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use tracing::{info, warn};

use crate::traits::HotkeyEvent;

// ===========================================================================
// NSEventModifierFlags / CGEventFlags
// ===========================================================================
// 只关心四个热键修饰键，其余（CapsLock、NumericPad、Function 等）不参与匹配。
// CGEventFlags 与 NSEventModifierFlags 使用相同的数值，可以共用常量。
const NS_COMMAND: u64 = 0x100000;
const NS_CONTROL: u64 = 0x40000;
const NS_OPTION: u64 = 0x80000;
const NS_SHIFT: u64 = 0x20000;
const HOTKEY_MODIFIER_MASK: u64 = NS_COMMAND | NS_CONTROL | NS_OPTION | NS_SHIFT;

// ===========================================================================
// CGEventTap 常量
// ===========================================================================
const K_CG_HID_EVENT_TAP: u32 = 0;              // kCGHIDEventTap
const K_CG_TAP_HEAD_INSERT: u32 = 0;            // kCGEventTapPlacementHeadInsertEvent
const K_CG_TAP_OPTIONS_DEFAULT: u32 = 0;        // 非 listen-only（可 consume 事件）
const K_CG_KEY_DOWN_EVENT_MASK: u64 = 1 << 10;  // CGEventMaskBit(kCGEventKeyDown)

/// kCGKeyboardEventKeycode —— 用于 CGEventGetIntegerValueField 获取键码
/// kCGKeyboardEventKeycode = 9（macOS 15.5 SDK）
/// 注意：在不同 SDK 版本中此值可能不同（旧版 SDK 中曾为 3）
const K_CG_KEYBOARD_KEYCODE: i32 = 9;

/// kCGEventKeyDown —— 键盘按下事件类型
const K_CG_EVENT_KEY_DOWN: u32 = 10;

/// kCGEventTapDisabledByTimeout —— 系统因超时禁用了 event tap
const K_CG_TAP_DISABLED_TIMEOUT: u32 = 0xFFFFFFFE;

// ===========================================================================
// CoreGraphics + CoreFoundation FFI
// ===========================================================================

/// CFRunLoopRunResult：kCFRunLoopRunStopped = 1, kCFRunLoopRunFinished = 2
#[allow(dead_code)]
const K_CF_RUN_LOOP_RUN_STOPPED: i32 = 1;
const K_CF_RUN_LOOP_RUN_FINISHED: i32 = 2;

#[link(name = "CoreGraphics", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    // --- CoreGraphics ---
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events: u64,
        callback: Option<
            unsafe extern "C" fn(
                *mut std::ffi::c_void, // CGEventTapProxy
                u32,                    // CGEventType
                *mut std::ffi::c_void,  // CGEventRef
                *mut std::ffi::c_void,  // userInfo
            ) -> *mut std::ffi::c_void,
        >,
        info: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;

    fn CGEventGetIntegerValueField(event: *mut std::ffi::c_void, field: i32) -> i64;
    fn CGEventGetFlags(event: *mut std::ffi::c_void) -> u64;
    fn CGEventTapEnable(tap: *mut std::ffi::c_void, enable: u8);

    // --- CoreFoundation ---
    fn CFMachPortCreateRunLoopSource(
        alloc: *mut std::ffi::c_void,
        port: *mut std::ffi::c_void,
        order: i64,
    ) -> *mut std::ffi::c_void;

    fn CFRunLoopGetCurrent() -> *mut std::ffi::c_void;
    fn CFRunLoopAddSource(
        rl: *mut std::ffi::c_void,
        source: *mut std::ffi::c_void,
        mode: *mut std::ffi::c_void,
    );
    fn CFRunLoopRemoveSource(
        rl: *mut std::ffi::c_void,
        source: *mut std::ffi::c_void,
        mode: *mut std::ffi::c_void,
    );
    fn CFRunLoopRunInMode(
        mode: *mut std::ffi::c_void,
        seconds: f64,
        returnAfterSourceHandled: u8,
    ) -> i32;

    fn CFMachPortInvalidate(port: *mut std::ffi::c_void);
    fn CFRelease(cf: *mut std::ffi::c_void);

    static kCFRunLoopDefaultMode: *const std::ffi::c_void;
}

// ===========================================================================
// Tap 回调上下文
// ===========================================================================
/// 传递给 CGEventTap 回调的上下文数据。
struct TapContext {
    map: Arc<std::sync::Mutex<HashMap<(u16, u64), String>>>,
    tx: mpsc::Sender<HotkeyEvent>,
    tap: *mut std::ffi::c_void,
}

/// CGEventTap 回调：拦截 keyDown 事件，匹配已注册快捷键则消费（return NULL）。
///
/// # Safety
/// `event` 和 `user_info` 由 CoreGraphics 传入，必须是有效指针。
unsafe extern "C" fn hotkey_tap_callback(
    _proxy: *mut std::ffi::c_void,
    event_type: u32,
    event: *mut std::ffi::c_void,
    user_info: *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    // 系统因超时禁用了 tap —— 立即重新启用，避免快捷键静默失效
    if event_type == K_CG_TAP_DISABLED_TIMEOUT {
        let ctx = &*(user_info as *const TapContext);
        warn!("CGEventTap 被系统禁用（超时），正在重新启用...");
        CGEventTapEnable(ctx.tap, 1);
        info!("CGEventTap 已重新启用");
        return event;
    }

    // 仅处理 keyDown 事件
    if event_type != K_CG_EVENT_KEY_DOWN || event.is_null() {
        return event;
    }

    let ctx = &*(user_info as *const TapContext);

    let raw_flags = CGEventGetFlags(event);
    let key_code = CGEventGetIntegerValueField(event, K_CG_KEYBOARD_KEYCODE) as u16;
    let mod_flags = raw_flags & HOTKEY_MODIFIER_MASK;

    // 仅对有修饰键的事件记日志，减少噪音
    if mod_flags != 0 {
        info!(
            key_code = format_args!("0x{key_code:02X}"),
            raw_flags = format_args!("0x{raw_flags:08X}"),
            filtered = format_args!("0x{mod_flags:06X}"),
            "CGEventTap keyDown"
        );
    }

    if let Ok(map) = ctx.map.lock() {
        if let Some(action) = map.get(&(key_code, mod_flags)) {
            info!(%action, key_code = format_args!("0x{key_code:02X}"), mod_flags = format_args!("0x{mod_flags:06X}"), "CGEventTap 快捷键匹配成功 => 消费事件");
            // 消费事件：返回 NULL，HID 层级丢弃，任何应用都不会收到此按键
            let _ = ctx.tx.send(HotkeyEvent {
                action: action.clone(),
            });
            return std::ptr::null_mut();
        }
    }

    event
}

// ===========================================================================
// Key Code Mapping
// ===========================================================================

/// macOS 虚拟键码（基于 HID 物理键位置，与 Carbon 时代一致）。
///
/// A=0x00, S=0x01, D=0x02, F=0x03 ……（ANSI 键盘布局）
/// 方向键支持不带 `Arrow` 前缀（`Up`/`Down`/`Left`/`Right`）和带前缀两种写法。
fn macos_key_code(name: &str) -> Option<u16> {
    Some(match name {
        "A" => 0x00, "B" => 0x0B, "C" => 0x08, "D" => 0x02, "E" => 0x0E,
        "F" => 0x03, "G" => 0x05, "H" => 0x04, "I" => 0x22, "J" => 0x26,
        "K" => 0x28, "L" => 0x25, "M" => 0x2E, "N" => 0x2D, "O" => 0x1F,
        "P" => 0x23, "Q" => 0x0C, "R" => 0x0F, "S" => 0x01, "T" => 0x11,
        "U" => 0x20, "V" => 0x09, "W" => 0x0D, "X" => 0x07, "Y" => 0x10,
        "Z" => 0x06,
        "0" => 0x1D, "1" => 0x12, "2" => 0x13, "3" => 0x14, "4" => 0x15,
        "5" => 0x17, "6" => 0x16, "7" => 0x1A, "8" => 0x1C, "9" => 0x19,
        "Space" => 0x31,
        "Enter" | "Return" => 0x24,
        "Escape" | "Esc" => 0x35,
        "Tab" => 0x30,
        "Backspace" => 0x33,
        "Delete" => 0x75,
        "Home" => 0x73,
        "End" => 0x77,
        "PageUp" => 0x74,
        "PageDown" => 0x79,
        "Insert" => 0x72,
        "Up" | "ArrowUp" => 0x7E,
        "Down" | "ArrowDown" => 0x7D,
        "Left" | "ArrowLeft" => 0x7B,
        "Right" | "ArrowRight" => 0x7C,
        "F1" => 0x7A, "F2" => 0x78, "F3" => 0x63, "F4" => 0x76,
        "F5" => 0x60, "F6" => 0x61, "F7" => 0x62, "F8" => 0x64,
        "F9" => 0x65, "F10" => 0x6D, "F11" => 0x67, "F12" => 0x6F,
        "F13" => 0x69, "F14" => 0x6B, "F15" => 0x71, "F16" => 0x6A,
        "F17" => 0x40, "F18" => 0x4F, "F19" => 0x50, "F20" => 0x5A,
        "F21" => 0x41, "F22" => 0x43, "F23" => 0x44, "F24" => 0x45,
        "-" | "_" => 0x1B,
        "=" | "+" => 0x18,
        "[" | "{" => 0x21,
        "]" | "}" => 0x1E,
        "\\" | "|" => 0x2A,
        ";" | ":" => 0x29,
        "'" | "\"" => 0x27,
        "," | "<" => 0x2B,
        "." | ">" => 0x2F,
        "/" | "?" => 0x2C,
        "`" | "~" => 0x32,
        _ => return None,
    })
}

/// 解析快捷键字符串为 macOS 虚拟键码 + AppKit 修饰键掩码。
///
/// 格式：`Ctrl|Alt|Shift|Command + Key`，各部分用 `+` 分隔。
/// - `Ctrl` / `Control`     → NSEventModifierFlagControl  (0x40000)
/// - `Alt` / `Option`       → NSEventModifierFlagOption   (0x80000)
/// - `Shift`                → NSEventModifierFlagShift    (0x20000)
/// - `Meta` / `Command` / `Win` / `Super` → NSEventModifierFlagCommand (0x100000)
fn parse_accelerator_macos(accelerator: &str) -> Result<(u16, u64), String> {
    let parts: Vec<&str> = accelerator.split('+').map(str::trim).collect();
    if parts.is_empty() {
        return Err("空快捷键".into());
    }

    let mut modifiers: u64 = 0;
    let mut keys: Vec<&str> = Vec::new();

    for part in &parts {
        match *part {
            "Ctrl" | "Control" => modifiers |= NS_CONTROL,
            "Alt" | "Option" => modifiers |= NS_OPTION,
            "Shift" => modifiers |= NS_SHIFT,
            "Meta" | "Command" | "Win" | "Super" => modifiers |= NS_COMMAND,
            _ => keys.push(part),
        }
    }

    let key_name = keys.get(0).ok_or_else(|| {
        format!("快捷键「{accelerator}」缺少主键")
    })?;
    if keys.len() > 1 {
        return Err(format!("无效快捷键组合：{accelerator}"));
    }

    let key_code = macos_key_code(key_name).ok_or_else(|| format!("未知按键：{key_name}"))?;

    Ok((key_code, modifiers))
}

// ===========================================================================
// start_hotkey_listener —— CGEventTap 方式
// ===========================================================================

/// 启动全局快捷键监听线程（macOS CGEventTap 实现）。
///
/// 1. 解析快捷键描述 → 虚拟键码 + 修饰键掩码
/// 2. 构建 `(keyCode, modifiers) → action` 映射表
/// 3. 创建 `CGEventTap`（非 listen-only），在 HID 层级捕获 keyDown 事件
/// 4. 匹配的快捷键在回调中**消费**（return NULL），阻止字符被输入到活跃应用
/// 5. 该线程的 run loop 持续运行（200ms 超时），stop 信号到达时退出
/// 6. 收到匹配的 keyDown 事件时通过 mpsc 发送 `HotkeyEvent`
///
/// ## 与旧实现（NSEvent）的关键区别
/// - `NSEvent.addGlobalMonitorForEventsMatchingMask` → 只读，无法阻止事件
/// - `CGEventTapCreate` → 可以消费事件，彻底解决 Option+V → √ 的问题
pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    let (tx, rx) = mpsc::channel();
    let (init_tx, init_rx) = mpsc::channel();

    if registrations.is_empty() {
        return Err("没有待注册的快捷键".to_string());
    }

    // 解析快捷键 → (keyCode, modifiers_mask)
    let mut key_to_action: HashMap<(u16, u64), String> = HashMap::new();
    for (action, accelerator) in &registrations {
        match parse_accelerator_macos(accelerator) {
            Ok((key_code, modifiers)) => {
                info!(
                    %action,
                    %accelerator,
                    key_code = format_args!("0x{key_code:02X}"),
                    modifiers = format_args!("0x{modifiers:06X}"),
                    "注册快捷键"
                );
                key_to_action.insert((key_code, modifiers), action.clone());
            }
            Err(e) => {
                warn!(action, accelerator, "快捷键格式无效: {e}");
            }
        }
    }

    if key_to_action.is_empty() {
        return Err("没有成功注册任何全局快捷键".to_string());
    }

    info!(count = key_to_action.len(), "解析完成，总共注册 {} 个快捷键", key_to_action.len());

    let map = Arc::new(std::sync::Mutex::new(key_to_action));

    let _ = std::thread::Builder::new()
        .name("hotkey-listener".into())
        .spawn(move || {
            let mut ctx = TapContext {
                map: Arc::clone(&map),
                tx: tx.clone(),
                tap: std::ptr::null_mut(),
            };
            let ctx_ptr = &mut ctx as *mut TapContext as *mut std::ffi::c_void;

            unsafe {
                // 创建 CGEventTap（非 listen-only，可以 consume 事件）
                let tap = CGEventTapCreate(
                    K_CG_HID_EVENT_TAP,
                    K_CG_TAP_HEAD_INSERT,
                    K_CG_TAP_OPTIONS_DEFAULT,
                    K_CG_KEY_DOWN_EVENT_MASK,
                    Some(hotkey_tap_callback),
                    ctx_ptr,
                );

                if tap.is_null() {
                    let _ = init_tx.send(Err(
                        "注册 CGEventTap 失败（可能需要辅助功能权限）".to_string(),
                    ));
                    return;
                }

                // 将 tap 指针回填到上下文（回调中需要用 tap 做超时后恢复）
                ctx.tap = tap;

                // 创建 run loop source
                let source = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), tap, 0);
                if source.is_null() {
                    CFRelease(tap);
                    let _ = init_tx.send(Err(
                        "创建 CFMachPortRunLoopSource 失败".to_string(),
                    ));
                    return;
                }

                // 将 tap source 加入当前线程的 CFRunLoop
                let cf_run_loop = CFRunLoopGetCurrent();
                let mode = kCFRunLoopDefaultMode as *mut std::ffi::c_void;
                CFRunLoopAddSource(cf_run_loop, source, mode);

                if init_tx.send(Ok(())).is_err() {
                    warn!("快捷键初始化状态发送失败（接收端已关闭）");
                }
                info!("CGEventTap 全局快捷键监听已注册");

                // 通过 CFRunLoopRunInMode 驱动事件分发（200ms 超时轮询）
                while !stop.load(Ordering::Relaxed) {
                    let result = CFRunLoopRunInMode(mode, 0.2, 0);
                    if result == K_CF_RUN_LOOP_RUN_FINISHED || result == K_CF_RUN_LOOP_RUN_STOPPED
                    {
                        break;
                    }
                }

                // 清理
                CFRunLoopRemoveSource(cf_run_loop, source, mode);
                CFRelease(source);
                CFMachPortInvalidate(tap);
                CFRelease(tap);
                info!("CGEventTap 快捷键监听线程已退出");
            }
            // ctx 随当前栈帧释放
        });

    match init_rx.recv() {
        Ok(Ok(())) => Ok(rx),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("全局快捷键监听线程初始化异常".to_string()),
    }
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    // ===== macos_key_code tests =====

    #[test]
    fn should_map_letters() {
        assert_eq!(macos_key_code("A"), Some(0x00));
        assert_eq!(macos_key_code("B"), Some(0x0B));
        assert_eq!(macos_key_code("Z"), Some(0x06));
    }

    #[test]
    fn should_map_digits() {
        assert_eq!(macos_key_code("0"), Some(0x1D));
        assert_eq!(macos_key_code("5"), Some(0x17));
        assert_eq!(macos_key_code("9"), Some(0x19));
    }

    #[test]
    fn should_map_special_keys() {
        assert_eq!(macos_key_code("Space"), Some(0x31));
        assert_eq!(macos_key_code("Enter"), Some(0x24));
        assert_eq!(macos_key_code("Return"), Some(0x24));
        assert_eq!(macos_key_code("Escape"), Some(0x35));
        assert_eq!(macos_key_code("Esc"), Some(0x35));
        assert_eq!(macos_key_code("Tab"), Some(0x30));
        assert_eq!(macos_key_code("Backspace"), Some(0x33));
    }

    #[test]
    fn should_map_arrow_keys() {
        assert_eq!(macos_key_code("Up"), Some(0x7E));
        assert_eq!(macos_key_code("ArrowUp"), Some(0x7E));
        assert_eq!(macos_key_code("Down"), Some(0x7D));
        assert_eq!(macos_key_code("ArrowDown"), Some(0x7D));
        assert_eq!(macos_key_code("Left"), Some(0x7B));
        assert_eq!(macos_key_code("ArrowLeft"), Some(0x7B));
        assert_eq!(macos_key_code("Right"), Some(0x7C));
        assert_eq!(macos_key_code("ArrowRight"), Some(0x7C));
    }

    #[test]
    fn should_map_function_keys() {
        assert_eq!(macos_key_code("F1"), Some(0x7A));
        assert_eq!(macos_key_code("F12"), Some(0x6F));
        assert_eq!(macos_key_code("F20"), Some(0x5A));
        assert_eq!(macos_key_code("F24"), Some(0x45));
    }

    #[test]
    fn should_return_none_for_unknown() {
        assert_eq!(macos_key_code("Invalid"), None);
        assert_eq!(macos_key_code(""), None);
    }

    // ===== parse_accelerator_macos tests =====

    #[test]
    fn should_parse_command_key() {
        let (key, mods) = parse_accelerator_macos("Command+Space").unwrap();
        assert_eq!(key, 0x31);
        assert_eq!(mods, NS_COMMAND);
    }

    #[test]
    fn should_parse_control_key() {
        let (key, mods) = parse_accelerator_macos("Ctrl+K").unwrap();
        assert_eq!(key, 0x28);
        assert_eq!(mods, NS_CONTROL);
    }

    #[test]
    fn should_parse_option_key() {
        let (key, mods) = parse_accelerator_macos("Option+X").unwrap();
        assert_eq!(key, 0x07);
        assert_eq!(mods, NS_OPTION);
    }

    #[test]
    fn should_parse_shift_key() {
        let (key, mods) = parse_accelerator_macos("Shift+A").unwrap();
        assert_eq!(key, 0x00);
        assert_eq!(mods, NS_SHIFT);
    }

    #[test]
    fn should_parse_multi_modifier() {
        let (key, mods) = parse_accelerator_macos("Command+Shift+V").unwrap();
        assert_eq!(key, 0x09);
        assert_eq!(mods, NS_COMMAND | NS_SHIFT);
    }

    #[test]
    fn should_parse_all_modifiers() {
        let (key, mods) = parse_accelerator_macos("Ctrl+Alt+Shift+Command+F").unwrap();
        assert_eq!(key, 0x03);
        assert_eq!(mods, NS_CONTROL | NS_OPTION | NS_SHIFT | NS_COMMAND);
    }

    #[test]
    fn should_parse_meta_as_command() {
        let (_, mods) = parse_accelerator_macos("Meta+Space").unwrap();
        assert_eq!(mods, NS_COMMAND);
    }

    #[test]
    fn should_parse_win_as_command() {
        let (_, mods) = parse_accelerator_macos("Win+Space").unwrap();
        assert_eq!(mods, NS_COMMAND);
    }

    #[test]
    fn should_parse_super_as_command() {
        let (_, mods) = parse_accelerator_macos("Super+Space").unwrap();
        assert_eq!(mods, NS_COMMAND);
    }

    #[test]
    fn should_parse_control_variant() {
        let (_, mods) = parse_accelerator_macos("Control+Space").unwrap();
        assert_eq!(mods, NS_CONTROL);
    }

    #[test]
    fn should_parse_alt_variant() {
        let (_, mods) = parse_accelerator_macos("Alt+Space").unwrap();
        assert_eq!(mods, NS_OPTION);
    }

    #[test]
    fn should_reject_empty() {
        assert!(parse_accelerator_macos("").is_err());
    }

    #[test]
    fn should_reject_missing_key() {
        assert!(parse_accelerator_macos("Ctrl+").is_err());
        assert!(parse_accelerator_macos("Command+Shift+").is_err());
    }

    #[test]
    fn should_reject_unknown_key() {
        assert!(parse_accelerator_macos("Command+NotExist").is_err());
    }

    #[test]
    fn should_reject_extra_keys() {
        assert!(parse_accelerator_macos("Command+K+V").is_err());
    }
}
