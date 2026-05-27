//! CGEventTap 修饰键手势监听。
//!
//! 只处理 Carbon 无法注册的 modifier-only 手势，例如：
//! - `DoubleOption` / `DoubleCommand` / `DoubleControl` / `DoubleShift`
//! - `Command+Option` / `Control+Option` 等仅修饰键组合

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tracing::{info, warn};

use crate::traits::HotkeyEvent;

const NS_COMMAND: u64 = 0x100000;
const NS_CONTROL: u64 = 0x40000;
const NS_OPTION: u64 = 0x80000;
const NS_SHIFT: u64 = 0x20000;
const HOTKEY_MODIFIER_MASK: u64 = NS_COMMAND | NS_CONTROL | NS_OPTION | NS_SHIFT;

const K_CG_SESSION_EVENT_TAP: u32 = 1;
const K_CG_TAP_HEAD_INSERT: u32 = 0;
const K_CG_TAP_OPTIONS_DEFAULT: u32 = 0;
const K_CG_FLAGS_CHANGED_EVENT_MASK: u64 = 1 << 12;
const K_CG_EVENT_FLAGS_CHANGED: u32 = 12;
const K_CG_TAP_DISABLED_TIMEOUT: u32 = 0xFFFFFFFE;
const K_CG_TAP_DISABLED_USER_INPUT: u32 = 0xFFFFFFFF;

const K_CF_RUN_LOOP_RUN_STOPPED: i32 = 1;
const K_CF_RUN_LOOP_RUN_FINISHED: i32 = 2;

const DOUBLE_TAP_WINDOW: Duration = Duration::from_millis(350);
const COMBO_COOLDOWN: Duration = Duration::from_millis(450);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ModifierGesture {
    DoubleTap(u64),
    ModifierCombo(u64),
}

struct GestureContext {
    gestures: HashMap<ModifierGesture, String>,
    tx: mpsc::Sender<HotkeyEvent>,
    previous_flags: u64,
    tap: *mut std::ffi::c_void,
    last_released: HashMap<u64, Instant>,
    active_combos: HashSet<u64>,
    last_combo_triggered: HashMap<u64, Instant>,
}

#[link(name = "CoreGraphics", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events: u64,
        callback: Option<
            unsafe extern "C" fn(
                *mut std::ffi::c_void,
                u32,
                *mut std::ffi::c_void,
                *mut std::ffi::c_void,
            ) -> *mut std::ffi::c_void,
        >,
        info: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;

    fn CGEventGetFlags(event: *mut std::ffi::c_void) -> u64;
    fn CGEventTapEnable(tap: *mut std::ffi::c_void, enable: u8);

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
        return_after_source_handled: u8,
    ) -> i32;
    fn CFMachPortInvalidate(port: *mut std::ffi::c_void);
    fn CFRelease(cf: *mut std::ffi::c_void);

    static kCFRunLoopDefaultMode: *const std::ffi::c_void;
}

pub(super) fn is_modifier_gesture(accelerator: &str) -> bool {
    omni_core::validation::is_modifier_gesture(accelerator)
}

pub(super) fn start_modifier_gesture_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    let gestures = parse_registrations(&registrations)?;
    let (tx, rx) = mpsc::channel();
    let (init_tx, init_rx) = mpsc::channel();

    let _ = std::thread::Builder::new()
        .name("modifier-gesture-listener".into())
        .spawn(move || run_gesture_listener(gestures, tx, stop, init_tx));

    match init_rx.recv() {
        Ok(Ok(())) => Ok(rx),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("修饰键手势监听线程初始化异常".to_string()),
    }
}

fn parse_registrations(
    registrations: &[(String, String)],
) -> Result<HashMap<ModifierGesture, String>, String> {
    let mut gestures = HashMap::new();

    for (action, accelerator) in registrations {
        match parse_modifier_gesture(accelerator) {
            Ok(gesture) => {
                gestures.insert(gesture, action.clone());
            }
            Err(e) => warn!(action, accelerator, "修饰键手势格式无效: {e}"),
        }
    }

    if gestures.is_empty() {
        return Err("没有成功解析任何修饰键手势".to_string());
    }

    Ok(gestures)
}

fn run_gesture_listener(
    gestures: HashMap<ModifierGesture, String>,
    tx: mpsc::Sender<HotkeyEvent>,
    stop: Arc<AtomicBool>,
    init_tx: mpsc::Sender<Result<(), String>>,
) {
    let mut context = GestureContext {
        gestures,
        tx,
        previous_flags: 0,
        tap: std::ptr::null_mut(),
        last_released: HashMap::new(),
        active_combos: HashSet::new(),
        last_combo_triggered: HashMap::new(),
    };
    let context_ptr = &mut context as *mut GestureContext as *mut std::ffi::c_void;

    unsafe {
        let tap = CGEventTapCreate(
            K_CG_SESSION_EVENT_TAP,
            K_CG_TAP_HEAD_INSERT,
            K_CG_TAP_OPTIONS_DEFAULT,
            K_CG_FLAGS_CHANGED_EVENT_MASK,
            Some(gesture_tap_callback),
            context_ptr,
        );

        if tap.is_null() {
            let _ = init_tx.send(Err(
                "注册 CGEventTap 失败（修饰键手势需要辅助功能权限）".to_string()
            ));
            return;
        }
        context.tap = tap;

        let source = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), tap, 0);
        if source.is_null() {
            CFRelease(tap);
            let _ = init_tx.send(Err("创建修饰键手势 RunLoopSource 失败".to_string()));
            return;
        }

        let run_loop = CFRunLoopGetCurrent();
        let mode = kCFRunLoopDefaultMode as *mut std::ffi::c_void;
        CFRunLoopAddSource(run_loop, source, mode);

        if init_tx.send(Ok(())).is_err() {
            warn!("修饰键手势初始化状态发送失败（接收端已关闭）");
        }
        info!("CGEventTap 修饰键手势监听已启动");

        while !stop.load(Ordering::Relaxed) {
            let result = CFRunLoopRunInMode(mode, 0.2, 0);
            if result == K_CF_RUN_LOOP_RUN_FINISHED || result == K_CF_RUN_LOOP_RUN_STOPPED {
                break;
            }
        }

        CFRunLoopRemoveSource(run_loop, source, mode);
        CFRelease(source);
        CFMachPortInvalidate(tap);
        CFRelease(tap);
        info!("CGEventTap 修饰键手势监听已退出");
    }
}

unsafe extern "C" fn gesture_tap_callback(
    _proxy: *mut std::ffi::c_void,
    event_type: u32,
    event: *mut std::ffi::c_void,
    user_info: *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    if event_type == K_CG_TAP_DISABLED_TIMEOUT || event_type == K_CG_TAP_DISABLED_USER_INPUT {
        let context = &*(user_info as *const GestureContext);
        warn!("CGEventTap 修饰键手势监听被系统禁用，正在重新启用");
        CGEventTapEnable(context.tap, 1);
        return event;
    }

    if event_type != K_CG_EVENT_FLAGS_CHANGED || event.is_null() || user_info.is_null() {
        return event;
    }

    let context = &mut *(user_info as *mut GestureContext);
    let current_flags = CGEventGetFlags(event) & HOTKEY_MODIFIER_MASK;
    handle_flags_changed(context, current_flags);
    context.previous_flags = current_flags;

    event
}

fn handle_flags_changed(context: &mut GestureContext, current_flags: u64) {
    let previous_flags = context.previous_flags;
    let pressed = current_flags & !previous_flags;
    let released = previous_flags & !current_flags;
    let now = Instant::now();

    for modifier in modifiers_from_mask(released) {
        if let Some(action) = context
            .gestures
            .get(&ModifierGesture::DoubleTap(modifier))
            .cloned()
        {
            if let Some(last) = context.last_released.get(&modifier) {
                if now.duration_since(*last) <= DOUBLE_TAP_WINDOW {
                    send_action(&context.tx, action);
                    context.last_released.remove(&modifier);
                    continue;
                }
            }
        }
        context.last_released.insert(modifier, now);
    }

    if pressed != 0 {
        trigger_modifier_combos(context, current_flags, now);
    }

    context
        .active_combos
        .retain(|combo| current_flags & *combo == *combo);
}

fn trigger_modifier_combos(context: &mut GestureContext, current_flags: u64, now: Instant) {
    let actions: Vec<(u64, String)> = context
        .gestures
        .iter()
        .filter_map(|(gesture, action)| match *gesture {
            ModifierGesture::ModifierCombo(mask)
            if current_flags & mask == mask && !context.active_combos.contains(&mask) =>
                {
                    let recently_triggered = context
                        .last_combo_triggered
                        .get(&mask)
                        .is_some_and(|last| now.duration_since(*last) < COMBO_COOLDOWN);
                    (!recently_triggered).then(|| (mask, action.clone()))
                }
            _ => None,
        })
        .collect();

    for (mask, action) in actions {
        send_action(&context.tx, action);
        context.active_combos.insert(mask);
        context.last_combo_triggered.insert(mask, now);
    }
}

fn send_action(tx: &mpsc::Sender<HotkeyEvent>, action: String) {
    let _ = tx.send(HotkeyEvent { action });
}

fn parse_modifier_gesture(input: &str) -> Result<ModifierGesture, String> {
    let trimmed = input.trim();
    if let Some(name) = trimmed.strip_prefix("Double") {
        let modifier = modifier_mask(name)?;
        return Ok(ModifierGesture::DoubleTap(modifier));
    }

    let parts: Vec<&str> = trimmed
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();

    if parts.len() < 2 {
        return Err("修饰键组合至少需要两个修饰键".to_string());
    }

    let mut mask = 0u64;
    for part in parts {
        let modifier = modifier_mask(part)?;
        if mask & modifier != 0 {
            return Err(format!("重复修饰键：{part}"));
        }
        mask |= modifier;
    }

    Ok(ModifierGesture::ModifierCombo(mask))
}

fn modifier_mask(name: &str) -> Result<u64, String> {
    match name {
        "Command" | "Meta" | "Win" | "Super" => Ok(NS_COMMAND),
        "Control" | "Ctrl" => Ok(NS_CONTROL),
        "Option" | "Alt" => Ok(NS_OPTION),
        "Shift" => Ok(NS_SHIFT),
        _ => Err(format!("未知修饰键：{name}")),
    }
}

fn modifiers_from_mask(mask: u64) -> impl Iterator<Item = u64> {
    [NS_COMMAND, NS_CONTROL, NS_OPTION, NS_SHIFT]
        .into_iter()
        .filter(move |modifier| mask & *modifier != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_detect_modifier_gestures() {
        assert!(is_modifier_gesture("DoubleOption"));
        assert!(is_modifier_gesture("DoubleCommand"));
        assert!(is_modifier_gesture("Command+Option"));
        assert!(!is_modifier_gesture("Option+Space"));
    }

    #[test]
    fn should_parse_double_tap_gesture() {
        assert_eq!(
            parse_modifier_gesture("DoubleOption").unwrap(),
            ModifierGesture::DoubleTap(NS_OPTION)
        );
        assert_eq!(
            parse_modifier_gesture("DoubleCommand").unwrap(),
            ModifierGesture::DoubleTap(NS_COMMAND)
        );
    }

    #[test]
    fn should_parse_modifier_combo_gesture() {
        assert_eq!(
            parse_modifier_gesture("Command+Option").unwrap(),
            ModifierGesture::ModifierCombo(NS_COMMAND | NS_OPTION)
        );
        assert_eq!(
            parse_modifier_gesture("Ctrl+Alt").unwrap(),
            ModifierGesture::ModifierCombo(NS_CONTROL | NS_OPTION)
        );
    }

    #[test]
    fn should_reject_non_modifier_shortcut() {
        assert!(parse_modifier_gesture("Option+Space").is_err());
        assert!(parse_modifier_gesture("DoubleSpace").is_err());
        assert!(parse_modifier_gesture("Command").is_err());
        assert!(parse_modifier_gesture("Command+Command").is_err());
    }
}
