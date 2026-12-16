//! macOS 全局快捷键。
//!
//! 常规快捷键使用 Carbon `RegisterEventHotKey`：适合 `Option+Space`、
//! `Command+Shift+V` 这类明确的修饰键 + 主键组合，系统会消费事件且无需辅助功能权限。
//! 后续若支持双击修饰键、双修饰键手势，可在本模块下补充 CGEventTap 监听实现。

mod carbon;
mod gesture;
mod keymap;

pub(super) use keymap::parse_accelerator_macos;

use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::Arc;

use crate::traits::HotkeyEvent;

pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    let mut carbon_registrations = Vec::new();
    let mut gesture_registrations = Vec::new();

    for (action, accelerator) in registrations {
        if gesture::is_modifier_gesture(&accelerator) {
            gesture_registrations.push((action, accelerator));
        } else {
            carbon_registrations.push((action, accelerator));
        }
    }

    match (
        carbon_registrations.is_empty(),
        gesture_registrations.is_empty(),
    ) {
        (false, true) => carbon::start_hotkey_listener(carbon_registrations, stop),
        (true, false) => gesture::start_modifier_gesture_listener(gesture_registrations, stop),
        (false, false) => {
            start_combined_listener(carbon_registrations, gesture_registrations, stop)
        }
        (true, true) => Err("没有待注册的快捷键".to_string()),
    }
}

fn start_combined_listener(
    carbon_registrations: Vec<(String, String)>,
    gesture_registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    let gesture_rx =
        gesture::start_modifier_gesture_listener(gesture_registrations, Arc::clone(&stop))?;
    let carbon_rx = match carbon::start_hotkey_listener(carbon_registrations, Arc::clone(&stop)) {
        Ok(rx) => rx,
        Err(e) => {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            return Err(e);
        }
    };
    let (tx, rx) = mpsc::channel();

    forward_events(carbon_rx, tx.clone());
    forward_events(gesture_rx, tx);

    Ok(rx)
}

fn forward_events(source: mpsc::Receiver<HotkeyEvent>, tx: mpsc::Sender<HotkeyEvent>) {
    let _ = std::thread::Builder::new()
        .name("hotkey-forwarder".into())
        .spawn(move || {
            while let Ok(event) = source.recv() {
                if tx.send(event).is_err() {
                    break;
                }
            }
        });
}
