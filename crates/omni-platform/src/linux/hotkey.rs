//! Linux 全局快捷键 —— Wayland `xdg-desktop-portal.GlobalShortcuts`
//!
//! 通过 D-Bus 会话总线连接 `org.freedesktop.portal.GlobalShortcuts` 接口，
//! 创建 Portal Session 并绑定快捷键，监听 `Activated` 信号。
//!
//! ## 支持的桌面环境
//! - GNOME 46+
//! - KDE Plasma 6+
//! - 其他实现了 `GlobalShortcuts` portal 的 Wayland 合成器
//!
//! ## 不支持的场景
//! - X11 会话（后续可按需补 X11 路径）
//! - wlroots 系合成器（Sway / Hyprland），待 portal wlr 实现 GlobalShortcuts
//!
//! ## 降级策略
//! xdg-desktop-portal 不可用时返回 Err，不阻塞应用启动。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use tracing::{info, warn};

use crate::traits::HotkeyEvent;

// D-Bus 常量
const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";

/// 解析快捷键字符串为 Portal 可接受的 accelerator 格式。
///
/// 输入格式（应用层统一）：`Ctrl+Alt+Space`
/// 输出格式（Portal 规范）：`<Control><Alt>space`
///
/// 修饰键匹配不区分大小写，空键段会被拒绝。
fn to_portal_accelerator(accelerator: &str) -> Result<String, String> {
    let parts: Vec<&str> = accelerator.split('+').map(str::trim).collect();
    if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
        return Err("空快捷键".into());
    }

    let mut portal_parts: Vec<&str> = Vec::new();
    let mut keys: Vec<&str> = Vec::new();

    for part in &parts {
        match part.to_lowercase().as_str() {
            "ctrl" | "control" => portal_parts.push("Control"),
            "alt" | "option" => portal_parts.push("Alt"),
            "shift" => portal_parts.push("Shift"),
            "meta" | "command" | "win" | "super" => portal_parts.push("Super"),
            _ => keys.push(part),
        }
    }

    let key_name = keys.get(0).ok_or_else(|| {
        format!("快捷键「{accelerator}」缺少主键")
    })?;
    if keys.len() > 1 {
        return Err(format!("无效快捷键组合：{accelerator}"));
    }

    // Portal 规范要求小写键名
    let portal_key = match *key_name {
        "Up" | "ArrowUp" => "up",
        "Down" | "ArrowDown" => "down",
        "Left" | "ArrowLeft" => "left",
        "Right" | "ArrowRight" => "right",
        "Enter" | "Return" => "return",
        "Escape" | "Esc" => "escape",
        "Backspace" => "backspace",
        "Delete" => "delete",
        "Insert" => "insert",
        "Home" => "home",
        "End" => "end",
        "PageUp" => "page_up",
        "PageDown" => "page_down",
        "Space" => "space",
        "Tab" => "tab",
        "F1" => "f1", "F2" => "f2", "F3" => "f3", "F4" => "f4",
        "F5" => "f5", "F6" => "f6", "F7" => "f7", "F8" => "f8",
        "F9" => "f9", "F10" => "f10", "F11" => "f11", "F12" => "f12",
        "F13" => "f13", "F14" => "f14", "F15" => "f15", "F16" => "f16",
        "F17" => "f17", "F18" => "f18", "F19" => "f19", "F20" => "f20",
        "F21" => "f21", "F22" => "f22", "F23" => "f23", "F24" => "f24",
        other => other.to_lowercase().as_str(),
    };

    let mut result = String::new();
    for mod_part in &portal_parts {
        result.push('<');
        result.push_str(mod_part);
        result.push('>');
    }
    result.push_str(portal_key);

    Ok(result)
}

/// 等待 Portal 的 CreateSession Response 信号，提取 session_handle。
///
/// 在指定的超时时间内轮询 response_stream，收到匹配的 Response 信号后返回
/// session_handle。stop 信号或超时都会导致返回 Err。
fn wait_for_session_handle(
    response_stream: &zbus::blocking::SignalStream<'_>,
    request_path: &str,
    stop: &AtomicBool,
    timeout: Duration,
) -> Result<String, String> {
    let deadline = std::time::Instant::now() + timeout;

    while std::time::Instant::now() < deadline {
        if stop.load(Ordering::Relaxed) {
            return Err("收到停止信号".to_string());
        }

        match response_stream.try_recv() {
            Ok(Some(msg)) => {
                // 只处理匹配我们 request_path 的信号
                if msg.path().map_or(true, |p| p != request_path) {
                    continue;
                }

                // 解析 Response body: (response_code: u32, results: a{sv})
                match msg.body::<(u32, HashMap<String, zvariant::Value<'_>>)>() {
                    Ok((0, results)) => {
                        if let Some(handle) = results.get("session_handle") {
                            return Ok(handle.to_string());
                        }
                        return Err("Response 中缺少 session_handle".to_string());
                    }
                    Ok((code, _)) => {
                        return Err(format!("Portal 返回错误: response_code={code}"));
                    }
                    Err(e) => {
                        // body 解析失败，重试
                        warn!("解析 Response body 失败: {e}");
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                warn!("接收 Response 信号异常: {e}");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    Err("等待 CreateSession 响应超时".to_string())
}

/// 启动全局快捷键监听线程（Linux Wayland 实现）。
///
/// 1. 解析快捷键描述 → Portal accelerator 格式
/// 2. 连接 D-Bus 会话总线
/// 3. 通过 `xdg-desktop-portal` 创建 GlobalShortcuts Session
/// 4. 绑定快捷键到该 Session
/// 5. 监听 `Activated` 信号 → 通过 mpsc 发送 `HotkeyEvent`
/// 6. stop 信号到达时退出
pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    let (tx, rx) = mpsc::channel();
    let (init_tx, init_rx) = mpsc::channel();

    if registrations.is_empty() {
        return Err("没有待注册的快捷键".to_string());
    }

    // 预解析快捷键
    let mut parsed: Vec<(String, String)> = Vec::new(); // (shortcut_id, portal_accelerator)
    for (action, accelerator) in &registrations {
        match to_portal_accelerator(accelerator) {
            Ok(portal_acc) => parsed.push((action.clone(), portal_acc)),
            Err(e) => warn!(action, accelerator, "快捷键格式无效: {e}"),
        }
    }

    if parsed.is_empty() {
        return Err("没有成功注册任何全局快捷键".to_string());
    }

    // 构建 shortcut_id → action 查找表（注意：shortcut_id 就是 action 本身）
    let id_to_action: HashMap<String, String> = parsed
        .iter()
        .map(|(action, _)| (action.clone(), action.clone()))
        .collect();

    std::thread::spawn(move || {
        // 尝试连接 D-Bus 会话总线
        let conn = match zbus::blocking::Connection::session() {
            Ok(c) => c,
            Err(e) => {
                warn!("无法连接 D-Bus 会话总线: {e}，键盘快捷键不可用");
                let _ = init_tx.send(Err(format!("无法连接 D-Bus: {e}")));
                return;
            }
        };

        let proxy = match zbus::blocking::Proxy::new(
            &conn,
            PORTAL_DEST,
            PORTAL_PATH,
            PORTAL_INTERFACE,
        ) {
            Ok(p) => p,
            Err(e) => {
                warn!("创建 Portal GlobalShortcuts proxy 失败: {e}");
                let _ = init_tx.send(Err(format!("创建 Portal proxy 失败: {e}")));
                return;
            }
        };

        // ===== 1. 创建 Portal Session =====
        let unique_name = match conn.unique_name() {
            Ok(n) => n,
            Err(e) => {
                warn!("获取 D-Bus unique name 失败: {e}");
                let _ = init_tx.send(Err(format!("获取 D-Bus unique name 失败: {e}")));
                return;
            }
        };

        let request_token = format!("omni{}r", std::process::id());
        let sender_encoded = unique_name.trim_start_matches(':');
        let request_path = format!(
            "/org/freedesktop/portal/desktop/request/{}/{}",
            sender_encoded, request_token
        );

        // 订阅 Request.Response 信号
        let response_rule = match zbus::MatchRule::builder()
            .msg_type(zbus::MessageType::Signal)
            .interface(REQUEST_INTERFACE)
            .member("Response")
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                warn!("构建 Response 匹配规则失败: {e}");
                let _ = init_tx.send(Err(format!("构建 Response 匹配规则失败: {e}")));
                return;
            }
        };

        let response_stream = match conn.match_rule(response_rule) {
            Ok(s) => s,
            Err(e) => {
                warn!("订阅 Response 信号失败: {e}");
                let _ = init_tx.send(Err(format!("订阅 Response 信号失败: {e}")));
                return;
            }
        };

        // 构造 CreateSession 的 session_handle_token
        // 使用独立的 token 避免与 request_path 冲突
        let session_token = format!("omni{}s", std::process::id());

        // 构建 a{sv} options: session_handle_token → s
        let mut opts_dict = zvariant::Dict::new(
            zvariant::Signature::from_str_unchecked("v"),
        );
        opts_dict
            .insert(
                zvariant::Value::from("session_handle_token"),
                zvariant::Value::Variant(Box::new(zvariant::Value::from(
                    session_token.as_str(),
                ))),
            )
            .ok();

        // 调用 CreateSession
        info!("正在创建 Portal session...");
        if let Err(e) = proxy.call(
            "CreateSession",
            &(
                "", // parent_window (空字符串，不关联窗口)
                zvariant::Value::Dict(opts_dict),
            ),
        ) {
            warn!("CreateSession 调用失败: {e}");
            let _ = init_tx.send(Err(format!("CreateSession 失败: {e}")));
            return;
        }

        // 等待 Response 信号获取 session_handle
        let session_handle = match wait_for_session_handle(
            &response_stream,
            &request_path,
            &stop,
            Duration::from_secs(10),
        ) {
            Ok(h) => h,
            Err(e) => {
                warn!("获取 Portal session_handle 失败: {e}");
                let _ = init_tx.send(Err(format!("获取 session_handle 失败: {e}")));
                return;
            }
        };

        info!("Portal session 已创建: {session_handle}");

        // ===== 2. 绑定快捷键 =====
        // 构建 shortcut 列表 (array of a{ss})
        let mut shortcuts: Vec<zvariant::Value<'_>> = Vec::new();
        for (action, portal_accel) in &parsed {
            let mut entry = zvariant::Dict::new(zvariant::Signature::from_str_unchecked("s"));
            entry
                .insert(
                    zvariant::Value::from("shortcut_id"),
                    zvariant::Value::from(action.as_str()),
                )
                .ok();
            entry
                .insert(
                    zvariant::Value::from("accelerator"),
                    zvariant::Value::from(portal_accel.as_str()),
                )
                .ok();
            entry
                .insert(
                    zvariant::Value::from("description"),
                    zvariant::Value::from(action.as_str()),
                )
                .ok();
            shortcuts.push(zvariant::Value::Dict(entry));
        }

        // BindShortcuts options (空的 a{ss})
        let bind_opts =
            zvariant::Value::Dict(zvariant::Dict::new(zvariant::Signature::from_str_unchecked("s")));

        // 使用 session_handle 调用 BindShortcuts
        if let Err(e) = proxy.call(
            "BindShortcuts",
            &(
                zvariant::Value::from(session_handle.as_str()),
                zvariant::Value::Array(shortcuts),
                "",
                bind_opts,
            ),
        ) {
            warn!("绑定全局快捷键失败 (Portal 可能不支持): {e}");
            let _ = init_tx.send(Err(format!("BindShortcuts 失败: {e}")));
            return;
        }

        info!(count = parsed.len(), "Wayland 全局快捷键已绑定");

        // ===== 3. 订阅 Activated 信号 =====
        let rule = match zbus::MatchRule::builder()
            .msg_type(zbus::MessageType::Signal)
            .interface(PORTAL_INTERFACE)
            .member("Activated")
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                warn!("创建信号匹配规则失败: {e}");
                let _ = init_tx.send(Err(format!("创建信号匹配规则失败: {e}")));
                return;
            }
        };

        let signal_stream = match conn.match_rule(rule) {
            Ok(stream) => stream,
            Err(e) => {
                warn!("订阅 Portal Activated 信号失败: {e}");
                let _ = init_tx.send(Err(format!("订阅 Activated 信号失败: {e}")));
                return;
            }
        };

        // 通知调用方初始化成功
        if init_tx.send(Ok(())).is_err() {
            warn!("快捷键初始化状态发送失败（接收端已关闭）");
            return;
        }
        info!("Wayland 全局快捷键监听已就绪");

        // ===== 4. 主循环：轮询信号 + 检查 stop 标志 =====
        loop {
            if stop.load(Ordering::Relaxed) {
                info!("快捷键监听线程收到停止信号");
                break;
            }

            match signal_stream.try_recv() {
                Ok(Some(msg)) => {
                    // 解析 Activated 信号参数
                    // 信号签名为: session_handle (o), shortcut_id (s), timestamp (u), options (a{sv})
                    if let Ok(body) = msg.body::<(
                        String,
                        String,
                        u32,
                        HashMap<String, zvariant::Value<'_>>,
                    )>() {
                        let (_session, shortcut_id, _timestamp, _options) = body;
                        if let Some(action) = id_to_action.get(&shortcut_id) {
                            if tx.send(HotkeyEvent { action: action.clone() }).is_err() {
                                warn!("快捷键事件接收端已关闭");
                                break;
                            }
                        }
                    }
                }
                Ok(None) => {
                    // 没有更多信号，短暂休眠后继续
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    warn!("信号接收异常: {e}");
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }

        info!("快捷键监听线程已退出");
    });

    // 等待线程初始化结果（最长 15 秒）
    match init_rx.recv_timeout(Duration::from_secs(15)) {
        Ok(Ok(())) => Ok(rx),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("全局快捷键监听线程初始化异常".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ===== to_portal_accelerator tests =====

    #[test]
    fn should_convert_ctrl_space() {
        assert_eq!(
            to_portal_accelerator("Ctrl+Space").unwrap(),
            "<Control>space"
        );
    }

    #[test]
    fn should_convert_command_shift_v() {
        assert_eq!(
            to_portal_accelerator("Command+Shift+V").unwrap(),
            "<Super><Shift>v"
        );
    }

    #[test]
    fn should_convert_alt_tab() {
        assert_eq!(
            to_portal_accelerator("Alt+Tab").unwrap(),
            "<Alt>tab"
        );
    }

    #[test]
    fn should_convert_arrow_keys() {
        assert_eq!(to_portal_accelerator("Up").unwrap(), "up");
        assert_eq!(to_portal_accelerator("ArrowUp").unwrap(), "up");
        assert_eq!(to_portal_accelerator("Down").unwrap(), "down");
        assert_eq!(to_portal_accelerator("ArrowDown").unwrap(), "down");
        assert_eq!(to_portal_accelerator("Left").unwrap(), "left");
        assert_eq!(to_portal_accelerator("ArrowLeft").unwrap(), "left");
        assert_eq!(to_portal_accelerator("Right").unwrap(), "right");
        assert_eq!(to_portal_accelerator("ArrowRight").unwrap(), "right");
    }

    #[test]
    fn should_convert_function_keys() {
        assert_eq!(to_portal_accelerator("F1").unwrap(), "f1");
        assert_eq!(to_portal_accelerator("F12").unwrap(), "f12");
        assert_eq!(to_portal_accelerator("F24").unwrap(), "f24");
    }

    #[test]
    fn should_convert_special_keys() {
        assert_eq!(to_portal_accelerator("Enter").unwrap(), "return");
        assert_eq!(to_portal_accelerator("Return").unwrap(), "return");
        assert_eq!(to_portal_accelerator("Escape").unwrap(), "escape");
        assert_eq!(to_portal_accelerator("Esc").unwrap(), "escape");
        assert_eq!(to_portal_accelerator("Space").unwrap(), "space");
    }

    #[test]
    fn should_handle_case_insensitive_modifiers() {
        // 混合大小写修饰键
        assert_eq!(
            to_portal_accelerator("ctrl+shift+a").unwrap(),
            "<Control><Shift>a"
        );
        assert_eq!(
            to_portal_accelerator("CONTROL+ALT+F1").unwrap(),
            "<Control><Alt>f1"
        );
    }

    #[test]
    fn should_reject_empty() {
        assert!(to_portal_accelerator("").is_err());
    }

    #[test]
    fn should_reject_missing_key() {
        assert!(to_portal_accelerator("Ctrl+Alt+").is_err());
    }

    #[test]
    fn should_reject_extra_keys() {
        assert!(to_portal_accelerator("Ctrl+Alt+K+V").is_err());
    }

    #[test]
    fn should_reject_unknown_modifier_alone() {
        // 只有修饰键没有主键
        assert!(to_portal_accelerator("Ctrl+Shift").is_err());
    }

    // ===== start_hotkey_listener error path tests =====
    // （完整集成测试需要在 Linux Wayland 环境下运行）

    #[test]
    fn should_return_error_when_no_registrations() {
        let stop = Arc::new(AtomicBool::new(false));
        let result = start_hotkey_listener(vec![], stop);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "没有待注册的快捷键");
    }

    #[test]
    fn should_return_error_when_all_invalid() {
        let stop = Arc::new(AtomicBool::new(false));
        let registrations = vec![
            ("action1".to_string(), "InvalidKey+".to_string()),
        ];
        let result = start_hotkey_listener(registrations, stop);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "没有成功注册任何全局快捷键");
    }
}
