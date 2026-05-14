//! Windows 全局快捷键 —— `RegisterHotKey` + `PeekMessageW` 消息循环。
//!
//! 将应用层快捷键描述（如 `Ctrl+Alt+Space`）注册为 OS 级全局热键，
//! 通过 mpsc 通道向上层发送 `HotkeyEvent`。

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tracing::{info, warn};

/// 全局快捷键事件。
#[derive(Debug, Clone)]
pub struct HotkeyEvent {
    pub action: String,
}

struct ParsedHotkey {
    modifiers: u32,
    vk: u16,
}

/// 解析快捷键描述字符串，返回 Windows 修饰键掩码与虚拟键码。
///
/// 格式：`Ctrl|Alt|Shift|Win + Key`，各部分用 `+` 分隔。修饰键可选，主键必选。
fn parse_accelerator(accelerator: &str) -> Result<ParsedHotkey, String> {
    let parts: Vec<&str> = accelerator.split('+').map(str::trim).collect();
    if parts.is_empty() {
        return Err("空快捷键".into());
    }

    let mut modifiers: u32 = 0;
    let mut keys: Vec<&str> = Vec::new();

    // MOD_NOREPEAT：长按不重复触发
    const MOD_NOREPEAT: u32 = 0x4000;

    for part in &parts {
        match *part {
            "Ctrl" | "Control" => modifiers |= 0x0002, // MOD_CONTROL
            "Alt" | "Option" => modifiers |= 0x0001,   // MOD_ALT
            "Shift" => modifiers |= 0x0004,             // MOD_SHIFT
            "Meta" | "Command" | "Win" | "Super" => modifiers |= 0x0008, // MOD_WIN
            _ => keys.push(part),
        }
    }

    if keys.is_empty() {
        return Err(format!("快捷键「{accelerator}」缺少主键"));
    }
    if keys.len() > 1 {
        return Err(format!("无效快捷键组合：{accelerator}"));
    }

    let key_name = keys[0];
    let vk = key_name_to_vk(key_name)?;

    // 有修饰键时启用 MOD_NOREPEAT，防止长按重复触发
    if modifiers != 0 {
        modifiers |= MOD_NOREPEAT;
    }

    Ok(ParsedHotkey { modifiers, vk })
}

fn key_name_to_vk(name: &str) -> Result<u16, String> {
    // 单字母 A-Z
    if name.len() == 1 {
        let b = name.as_bytes()[0];
        if b.is_ascii_uppercase() {
            return Ok(b as u16);
        }
        if b.is_ascii_digit() {
            return Ok(0x30 + (b - b'0') as u16);
        }
    }

    // 功能键 F1-F24
    if let Some(num_str) = name.strip_prefix('F') {
        if let Ok(num) = num_str.parse::<u16>() {
            if (1..=24).contains(&num) {
                return Ok(0x6F + num); // VK_F1 = 0x70
            }
        }
    }

    Ok(match name {
        "Space" => 0x20,
        "Enter" | "Return" => 0x0D,
        "Escape" | "Esc" => 0x1B,
        "Tab" => 0x09,
        "Backspace" => 0x08,
        "Delete" => 0x2E,
        "Insert" => 0x2D,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "Up" => 0x26,
        "Down" => 0x28,
        "Left" => 0x25,
        "Right" => 0x27,
        "," | "<" => 0xBC,
        "." | ">" => 0xBE,
        ";" | ":" => 0xBA,
        "/" | "?" => 0xBF,
        "`" | "~" => 0xC0,
        "[" | "{" => 0xDB,
        "\\" | "|" => 0xDC,
        "]" | "}" => 0xDD,
        "'" | "\"" => 0xDE,
        "-" | "_" => 0xBD,
        "=" | "+" => 0xBB,
        _ => return Err(format!("未知按键：{name}")),
    })
}

/// 启动全局快捷键监听线程。
///
/// 接收 `(action, accelerator)` 列表，在消息循环线程中逐一调用 `RegisterHotKey` 注册，
/// 然后进入 `PeekMessageW` 消息循环。当有已注册的快捷键被按下时，
/// 通过返回的 `Receiver` 发送 `HotkeyEvent`。
///
/// `stop` 为 `Arc<AtomicBool>`，设为 `true` 时线程退出并清理注册。
/// 监听线程也会在 `Receiver` 被 Drop 后自动退出。
pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    if registrations.is_empty() {
        return Err("没有待注册的快捷键".to_string());
    }

    let (tx, rx) = mpsc::channel();

    std::thread::spawn(move || {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
        };

        // 在消息循环线程中注册快捷键（必须与 PeekMessageW 同一线程）
        let mut id_to_action: HashMap<i32, String> = HashMap::new();

        for (idx, (action, accelerator)) in registrations.into_iter().enumerate() {
            let id = idx as i32 + 1;
            let parsed = match parse_accelerator(&accelerator) {
                Ok(p) => p,
                Err(e) => {
                    warn!(action, accelerator, "快捷键格式无效: {e}");
                    continue;
                }
            };

            unsafe {
                if RegisterHotKey(
                    HWND::default(),
                    id,
                    HOT_KEY_MODIFIERS(parsed.modifiers),
                    parsed.vk as u32,
                )
                .is_err()
                {
                    warn!(action, accelerator, id, "注册全局快捷键失败（可能被其他程序占用）");
                    continue;
                }
            }

            info!(action, accelerator, id, "全局快捷键已注册");
            id_to_action.insert(id, action);
        }

        if id_to_action.is_empty() {
            warn!("没有成功注册任何全局快捷键");
            return;
        }

        info!(count = id_to_action.len(), "快捷键监听线程已启动");

        let mut msg = MSG::default();

        loop {
            // 检查停止信号
            if stop.load(Ordering::Relaxed) {
                info!("快捷键监听线程收到停止信号");
                break;
            }

            let peeked = unsafe { PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE) };

            if peeked.as_bool() {
                if msg.message == 0x0312 // WM_HOTKEY
                {
                    let id = msg.wParam.0 as i32;
                    if let Some(action) = id_to_action.get(&id) {
                        if tx.send(HotkeyEvent { action: action.clone() }).is_err() {
                            warn!("快捷键事件接收端已关闭，退出监听线程");
                            break;
                        }
                    }
                } else {
                    // 转发其他消息（Windows 内部需要）
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        let _ = DispatchMessageW(&msg);
                    }
                }
            } else {
                // 无消息时休眠，避免忙等
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }

        // 清理注册
        for (id, _action) in &id_to_action {
            unsafe {
                let _ = UnregisterHotKey(HWND::default(), *id);
            }
        }

        info!("快捷键监听线程已退出");
    });

    Ok(rx)
}
