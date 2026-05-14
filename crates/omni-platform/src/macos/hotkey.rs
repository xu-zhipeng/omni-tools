//! macOS 全局快捷键 —— Carbon `RegisterEventHotKey` + `ReceiveNextEvent` 事件循环。
//!
//! 将应用层快捷键描述（如 `Command+Option+Space`）注册为 OS 级全局热键，
//! 通过 mpsc 通道向上层发送 `HotkeyEvent`。
//!
//! ## 与 Windows 对比
//! - Windows 使用 `RegisterHotKey` + `PeekMessageW` 消息循环
//! - macOS 使用 Carbon `RegisterEventHotKey` + `ReceiveNextEvent` 事件循环
//!
//! ## 权限
//! macOS **不需要** 辅助功能/输入监控权限即可使用 `RegisterEventHotKey`。
//! 这与 `CGEventTap` 不同（后者需要 accessibility 权限）。

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use tracing::{info, warn};

use crate::traits::HotkeyEvent;

// ===== Carbon Framework FFI =====
mod carbon {
    #![allow(non_camel_case_types, dead_code)]

    use std::ffi::c_void;

    pub type OSStatus = i32;
    pub type EventHotKeyRef = *mut c_void;
    pub type EventRef = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct EventHotKeyID {
        pub signature: u32,
        pub id: u32,
    }

    #[repr(C)]
    pub struct EventTypeSpec {
        pub event_class: u32,
        pub event_kind: u32,
    }

    // Modifier masks for RegisterEventHotKey
    pub const cmdKey: u32 = 0x0100;
    pub const shiftKey: u32 = 0x0200;
    pub const optionKey: u32 = 0x0800;
    pub const controlKey: u32 = 0x1000;

    // Four-char-code constants as big-endian u32
    pub const kEventClassHotKey: u32 = 0x686F7473; // 'hots'
    pub const kEventHotKeyPressed: u32 = 1;

    // Parameter/type constants for GetEventParameter
    pub const kEventParamDirectObject: u32 = 0x2D2D2D2D; // '----'
    pub const typeEventHotKeyID: u32 = 0x686B4944; // 'hkID'

    // App hotkey signature
    pub const APP_SIGNATURE: u32 = 0x4F6D6E69; // 'Omni'

    pub const noErr: OSStatus = 0;
    pub const eventHotKeyExistsErr: OSStatus = -4973;
    pub const eventLoopTimedOutErr: OSStatus = -9875;

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        pub fn RegisterEventHotKey(
            inHotKeyCode: u16,
            inHotKeyModifiers: u32,
            inControlModifiers: u32,
            inID: EventHotKeyID,
            inTarget: *mut c_void,
            outRef: *mut EventHotKeyRef,
        ) -> OSStatus;

        pub fn UnregisterEventHotKey(inHotKey: EventHotKeyRef) -> OSStatus;

        pub fn GetCurrentEventTarget() -> *mut c_void;

        pub fn ReceiveNextEvent(
            inNumEvents: u32,
            inList: *const EventTypeSpec,
            inTimeout: f64,
            inPullAndDelete: u8,
            outEvent: *mut EventRef,
        ) -> OSStatus;

        pub fn GetEventParameter(
            inEvent: EventRef,
            inName: u32,
            inDesiredType: u32,
            outActualType: *mut u32,
            inBufferSize: u32,
            outActualSize: *mut u32,
            outBuffer: *mut c_void,
        ) -> OSStatus;
    }
}

// ===== Key Code Mapping =====

/// macOS 虚拟键码（ANSI 键盘布局，基于物理键位置）。
///
/// 与 Windows 虚拟键码（VK_A=0x41 字母序）不同，macOS 键码按键盘物理位置
/// 编址：A=0x00, S=0x01, D=0x02, F=0x03 ……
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
        "Up" => 0x7E,
        "Down" => 0x7D,
        "Left" => 0x7B,
        "Right" => 0x7C,
        "F1" => 0x7A, "F2" => 0x78, "F3" => 0x63, "F4" => 0x76,
        "F5" => 0x60, "F6" => 0x61, "F7" => 0x62, "F8" => 0x64,
        "F9" => 0x65, "F10" => 0x6D, "F11" => 0x67, "F12" => 0x6F,
        "F13" => 0x69, "F14" => 0x6B, "F15" => 0x71, "F16" => 0x6A,
        "F17" => 0x40, "F18" => 0x4F, "F19" => 0x50, "F20" => 0x5A,
        // F21-F24 在标准 Apple 键盘上不存在（最多到 F19），
        // 以下值为第三方扩展键盘的常见映射。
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

/// 解析快捷键字符串为 macOS 虚拟键码 + Carbon 修饰键掩码。
///
/// 格式：`Ctrl|Alt|Shift|Command + Key`，各部分用 `+` 分隔。
/// - `Ctrl` / `Control` → `controlKey` (0x1000)
/// - `Alt` / `Option` → `optionKey` (0x0800)
/// - `Shift` → `shiftKey` (0x0200)
/// - `Meta` / `Command` / `Win` / `Super` → `cmdKey` (0x0100)
fn parse_accelerator_macos(accelerator: &str) -> Result<(u16, u32), String> {
    let parts: Vec<&str> = accelerator.split('+').map(str::trim).collect();
    if parts.is_empty() {
        return Err("空快捷键".into());
    }

    let mut modifiers: u32 = 0;
    let mut keys: Vec<&str> = Vec::new();

    for part in &parts {
        match *part {
            "Ctrl" | "Control" => modifiers |= carbon::controlKey,
            "Alt" | "Option" => modifiers |= carbon::optionKey,
            "Shift" => modifiers |= carbon::shiftKey,
            "Meta" | "Command" | "Win" | "Super" => modifiers |= carbon::cmdKey,
            _ => keys.push(part),
        }
    }

    let key_name = keys.get(0).ok_or_else(|| {
        format!("快捷键「{accelerator}」缺少主键")
    })?;
    if keys.len() > 1 {
        return Err(format!("无效快捷键组合：{accelerator}"));
    }

    let key_code = macos_key_code(key_name)
        .ok_or_else(|| format!("未知按键：{key_name}"))?;

    Ok((key_code, modifiers))
}

/// 启动全局快捷键监听线程（macOS 实现）。
///
/// 1. 解析快捷键描述 → macOS 虚拟键码 + Carbon 修饰键掩码
/// 2. 在当前线程事件目标上通过 `RegisterEventHotKey` 逐一注册
/// 3. 进入 `ReceiveNextEvent` 事件循环，超时 200ms 以便响应停止信号
/// 4. 收到热键事件时提取 EventHotKeyID → 通过 mpsc 通道发送 HotkeyEvent
/// 5. 停止时调用 `UnregisterEventHotKey` 清理
pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    let (tx, rx) = mpsc::channel();

    if registrations.is_empty() {
        return Err("没有待注册的快捷键".to_string());
    }

    // 依次注册所有快捷键
    let mut hotkey_refs: Vec<(i32, carbon::EventHotKeyRef)> = Vec::new();
    let mut id_to_action: HashMap<i32, String> = HashMap::new();
    let target = unsafe { carbon::GetCurrentEventTarget() };

    for (idx, (action, accelerator)) in registrations.into_iter().enumerate() {
        let id = idx as i32 + 1;
        let (key_code, modifiers) = match parse_accelerator_macos(&accelerator) {
            Ok(p) => p,
            Err(e) => {
                warn!(action, accelerator, "快捷键格式无效: {e}");
                continue;
            }
        };

        let mut hotkey_ref: carbon::EventHotKeyRef = std::ptr::null_mut();
        let hk_id = carbon::EventHotKeyID {
            signature: carbon::APP_SIGNATURE,
            id: id as u32,
        };

        let status = unsafe {
            carbon::RegisterEventHotKey(
                key_code,
                modifiers,
                0,
                hk_id,
                target,
                &mut hotkey_ref,
            )
        };

        if status == carbon::eventHotKeyExistsErr {
            warn!(action, accelerator, "快捷键已被其他应用占用");
            continue;
        } else if status != carbon::noErr {
            warn!(action, accelerator, id, "注册全局热键失败: {status}");
            continue;
        }

        info!(action, accelerator, id, "全局快捷键已注册");
        hotkey_refs.push((id, hotkey_ref));
        id_to_action.insert(id, action);
    }

    if id_to_action.is_empty() {
        return Err("没有成功注册任何全局快捷键".to_string());
    }

    info!(count = id_to_action.len(), "快捷键监听线程已启动");

    std::thread::spawn(move || {
        let spec = carbon::EventTypeSpec {
            event_class: carbon::kEventClassHotKey,
            event_kind: carbon::kEventHotKeyPressed,
        };

        loop {
            if stop.load(Ordering::Relaxed) {
                info!("快捷键监听线程收到停止信号");
                break;
            }

            let mut event_ref: carbon::EventRef = std::ptr::null_mut();
            let status = unsafe {
                carbon::ReceiveNextEvent(
                    1,
                    &spec,
                    0.2, // 200ms 超时
                    1,   // pullAndDelete = true
                    &mut event_ref,
                )
            };

            if status == carbon::noErr && !event_ref.is_null() {
                let mut hk_id = carbon::EventHotKeyID {
                    signature: 0,
                    id: 0,
                };
                let _ = unsafe {
                    carbon::GetEventParameter(
                        event_ref,
                        carbon::kEventParamDirectObject,
                        carbon::typeEventHotKeyID,
                        std::ptr::null_mut(),
                        std::mem::size_of::<carbon::EventHotKeyID>() as u32,
                        std::ptr::null_mut(),
                        &mut hk_id as *mut _ as *mut c_void,
                    )
                };

                if hk_id.signature == carbon::APP_SIGNATURE {
                    if let Some(action) = id_to_action.get(&(hk_id.id as i32)) {
                        if tx.send(HotkeyEvent { action: action.clone() }).is_err() {
                            warn!("快捷键事件接收端已关闭，退出监听线程");
                            break;
                        }
                    }
                }
            } else if status != carbon::eventLoopTimedOutErr {
                warn!("快捷键事件循环异常: {status}");
                break;
            }
        }

        // 清理所有已注册的热键
        for (_id, hotkey_ref) in &hotkey_refs {
            if !hotkey_ref.is_null() {
                unsafe {
                    let _ = carbon::UnregisterEventHotKey(*hotkey_ref);
                }
            }
        }

        info!("快捷键监听线程已退出");
    });

    Ok(rx)
}
