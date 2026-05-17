//! macOS 全局快捷键 —— AppKit `NSEvent.addGlobalMonitorForEventsMatchingMask`
//!
//! 使用 AppKit 全局事件监听 API 捕获键盘事件，在专用线程 run loop 上运行。
//!
//! ## 与 Windows 对比
//! - Windows 使用 `RegisterHotKey` + `PeekMessageW` 消息循环
//! - macOS 使用 AppKit 全局事件监听 + run loop 驱动
//!
//! ## 权限
//! 自 macOS 10.15 起需要**辅助功能（Accessibility）权限**。
//! 用户需在「系统设置 → 隐私与安全性 → 辅助功能」中授予权限。
//! 这与 `CGEventTap` 等价，与 Carbon `RegisterEventHotKey`（无需权限）不同。
//!
//! ## 与 Carbon 的主要区别
//! - Carbon 注册内核级 EventHotKey，无回调解耦
//! - AppKit 监听所有键盘事件并在回调中匹配

use std::collections::HashMap;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use tracing::{info, warn};

use block2::RcBlock;
use objc2::ClassType;
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::msg_send;
use objc2_app_kit::NSEvent;

use crate::traits::HotkeyEvent;

// ===== NSEventModifierFlags =====
// 只关心四个热键修饰键，其余（CapsLock、NumericPad、Function 等）不参与匹配
const NS_COMMAND: u64 = 0x100000;
const NS_CONTROL: u64 = 0x40000;
const NS_OPTION: u64 = 0x80000;
const NS_SHIFT: u64 = 0x20000;
const HOTKEY_MODIFIER_MASK: u64 = NS_COMMAND | NS_CONTROL | NS_OPTION | NS_SHIFT;

// NSEventMaskKeyDown = 1 << 10
const NS_KEY_DOWN_MASK: u64 = 0x400;

// ===== Key Code Mapping =====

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

/// 启动全局快捷键监听线程（macOS AppKit 实现）。
///
/// 1. 解析快捷键描述 → 虚拟键码 + AppKit 修饰键掩码
/// 2. 构建 `(keyCode, modifiers) → action` 映射表
/// 3. 在专用线程上通过 `NSEvent.addGlobalMonitorForEventsMatchingMask` 注册全局事件监听
/// 4. 该线程的 run loop 持续运行（200ms 超时），stop 信号到达时退出
/// 5. 收到匹配的 keyDown 事件时通过 mpsc 发送 `HotkeyEvent`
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
    for (action, accelerator) in registrations {
        match parse_accelerator_macos(&accelerator) {
            Ok((key_code, modifiers)) => {
                key_to_action.insert((key_code, modifiers), action);
            }
            Err(e) => {
                warn!(action, accelerator, "快捷键格式无效: {e}");
            }
        }
    }

    if key_to_action.is_empty() {
        return Err("没有成功注册任何全局快捷键".to_string());
    }

    let map = Arc::new(std::sync::Mutex::new(key_to_action));

    let _ = std::thread::Builder::new()
        .name("hotkey-listener".into())
        .spawn(move || {
        // 获取 NSEvent 类
        let ns_event_cls = NSEvent::class();

        // 创建 block handler
        let map_ref = Arc::clone(&map);
        let tx_ref = tx.clone();

        let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
            let ns_event = unsafe { event.as_ref() };
            let key_code: u16 = unsafe { msg_send![ns_event, keyCode] };
            let mod_flags: u64 = unsafe { msg_send![ns_event, modifierFlags] };
            let filtered = mod_flags & HOTKEY_MODIFIER_MASK;

            if let Some(action) = map_ref.lock().unwrap_or_else(|e| e.into_inner()).get(&(key_code, filtered)) {
                if tx_ref.send(HotkeyEvent { action: action.clone() }).is_err() {
                    warn!("快捷键事件接收端已关闭");
                }
            }
        });

        // 注册全局监听器（NSEventMaskKeyDown = 0x400）
        let monitor: *mut NSObject = unsafe {
            msg_send![
                ns_event_cls,
                addGlobalMonitorForEventsMatchingMask: NS_KEY_DOWN_MASK,
                handler: &*handler,
            ]
        };

        if monitor.is_null() {
            let _ = init_tx.send(Err(
                "注册 NSEvent 全局监听器失败（可能需要辅助功能权限）".to_string(),
            ));
            return;
        }

        if init_tx.send(Ok(())).is_err() {
            warn!("快捷键初始化状态发送失败（接收端已关闭）");
        }
        info!("AppKit 全局快捷键监听已注册");

        // 通过 NSRunLoop 驱动事件分发
        unsafe {
            let run_loop: Retained<NSObject> = msg_send![
                objc2_foundation::NSRunLoop::class(),
                currentRunLoop,
            ];
            // NSDefaultRunLoopMode = kCFRunLoopDefaultMode
            let default_mode = objc2_foundation::NSString::from_str("kCFRunLoopDefaultMode");

            while !stop.load(Ordering::Relaxed) {
                // runMode:beforeDate: 处理完事件或超时后返回
                let date = objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.2);
                let _: bool = msg_send![
                    &*run_loop,
                    runMode: &*default_mode,
                    beforeDate: &*date,
                ];
            }
        }

        // 清理
        unsafe {
            let _: () = msg_send![ns_event_cls, removeMonitor: monitor];
        }
        info!("快捷键监听线程已退出");
    });

    match init_rx.recv() {
        Ok(Ok(())) => Ok(rx),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("全局快捷键监听线程初始化异常".to_string()),
    }
}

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
