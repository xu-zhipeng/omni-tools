//! Carbon `RegisterEventHotKey` + `InstallEventHandler` 全局快捷键实现。
//!
//! 在主线程安装事件回调，依赖 NSRunLoop 分发 Carbon 事件。
//! 修饰键手势（双击、组合键）由 gesture.rs CGEventTap 处理。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tracing::{debug, info, warn};

use crate::traits::HotkeyEvent;

use super::keymap::{ns_modifiers_to_carbon, parse_accelerator_macos};

// === Carbon 事件常量 ===

const CARBON_EVENT_CLASS_KEYBOARD: u32 = 0x6B657962; // 'keyb' (kEventClassKeyboard)
/// kEventHotKeyPressed = 5（在 kEventClassKeyboard 上下文中，非 1）。
const CARBON_EVENT_HOT_KEY_PRESSED: u32 = 5;
/// kEventClassHotKey = 'hots' — 老代码使用此事件类成功接收热键事件。
const CARBON_EVENT_CLASS_HOT_KEY: u32 = 0x686F7473; // 'hots'
/// kEventHotKeyPressed = 1（在 kEventClassHotKey 上下文中）。
const CARBON_EVENT_HOT_KEY_PRESSED_ALT: u32 = 1;
const CARBON_EVENT_PARAM_DIRECT_OBJECT: u32 = 0x2D2D2D2D; // '----'
const CARBON_TYPE_EVENT_HOT_KEY_ID: u32 = 0x686B6964; // 'hkid' (typeEventHotKeyID)
const OMNI_SIGNATURE: u32 = 0x4F6D6E69; // 'Omni'
const NO_ERR: i32 = 0;

#[repr(C)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

struct CarbonHotkeyContext {
    id_to_action: HashMap<u32, String>,
    tx: mpsc::Sender<HotkeyEvent>,
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    #[link_name = "_dispatch_main_q"]
    static DISPATCH_MAIN_QUEUE: std::ffi::c_void;

    fn dispatch_sync_f(
        queue: *mut std::ffi::c_void,
        context: *mut std::ffi::c_void,
        work: extern "C" fn(*mut std::ffi::c_void),
    );

    fn GetApplicationEventTarget() -> *mut std::ffi::c_void;

    fn InstallEventHandler(
        target: *mut std::ffi::c_void,
        handler: Option<
            unsafe extern "C" fn(
                *mut std::ffi::c_void,
                *mut std::ffi::c_void,
                *mut std::ffi::c_void,
            ) -> i32,
        >,
        num_types: u32,
        list: *const EventTypeSpec,
        user_data: *mut std::ffi::c_void,
        out_handler: *mut *mut std::ffi::c_void,
    ) -> i32;

    fn RemoveEventHandler(handler: *mut std::ffi::c_void) -> i32;

    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        hotkey_id: EventHotKeyID,
        target: *mut std::ffi::c_void,
        options: u32,
        out_hotkey: *mut *mut std::ffi::c_void,
    ) -> i32;

    fn UnregisterEventHotKey(hotkey_ref: *mut std::ffi::c_void) -> i32;

    fn GetEventParameter(
        event: *mut std::ffi::c_void,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: u32,
        actual_count: *mut u32,
        data: *mut std::ffi::c_void,
    ) -> i32;
}

#[derive(Default)]
struct CarbonRuntimeState {
    handler_ref: usize,
    hotkey_refs: Vec<usize>,
    context_ptr: usize,
}

static CARBON_STATE: OnceLock<Mutex<CarbonRuntimeState>> = OnceLock::new();

pub fn start_hotkey_listener(
    registrations: Vec<(String, String)>,
    stop: Arc<AtomicBool>,
) -> Result<mpsc::Receiver<HotkeyEvent>, String> {
    let parsed = parse_registrations(&registrations)?;
    let (tx, rx) = mpsc::channel();

    let mut ctx = InstallContext {
        hotkeys: Some(parsed),
        tx: Some(tx),
        result: Ok(()),
    };
    run_on_main_thread(
        &mut ctx as *mut InstallContext as *mut std::ffi::c_void,
        do_install,
    )?;
    ctx.result?;

    start_cleanup_watcher(stop);
    Ok(rx)
}

fn parse_registrations(registrations: &[(String, String)]) -> Result<Vec<ParsedHotkey>, String> {
    if registrations.is_empty() {
        return Err("没有待注册的快捷键".to_string());
    }

    let mut parsed = Vec::new();
    for (action, accelerator) in registrations {
        match parse_accelerator_macos(accelerator) {
            Ok((key_code, ns_modifiers)) => parsed.push(ParsedHotkey {
                action: action.clone(),
                accelerator: accelerator.clone(),
                key_code,
                modifiers: ns_modifiers_to_carbon(ns_modifiers),
            }),
            Err(e) => warn!(action, accelerator, "快捷键格式无效: {e}"),
        }
    }

    if parsed.is_empty() {
        return Err("没有成功解析任何全局快捷键".to_string());
    }
    Ok(parsed)
}

struct ParsedHotkey {
    action: String,
    accelerator: String,
    key_code: u16,
    modifiers: u32,
}

fn start_cleanup_watcher(stop: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new()
        .name("carbon-hotkey-cleanup".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = run_on_main_thread(std::ptr::null_mut(), do_uninstall);
        });
}

struct InstallContext {
    hotkeys: Option<Vec<ParsedHotkey>>,
    tx: Option<mpsc::Sender<HotkeyEvent>>,
    result: Result<(), String>,
}

extern "C" fn do_install(ctx: *mut std::ffi::c_void) {
    let ctx = unsafe { &mut *(ctx as *mut InstallContext) };
    let hotkeys = ctx.hotkeys.take().unwrap_or_default();
    let tx = match ctx.tx.take() {
        Some(tx) => tx,
        None => {
            ctx.result = Err("Carbon 快捷键事件通道初始化失败".to_string());
            return;
        }
    };

    let state_lock = carbon_state();
    let mut runtime = match state_lock.lock() {
        Ok(guard) => guard,
        Err(_) => {
            ctx.result = Err("Carbon 快捷键运行状态异常".to_string());
            return;
        }
    };

    unsafe {
        uninstall_locked(&mut runtime);

        let target = GetApplicationEventTarget();
        if target.is_null() {
            ctx.result = Err("无法获取 Carbon 应用事件目标".to_string());
            return;
        }
        debug!("GetApplicationEventTarget = {:p}", target);

        let mut context = Box::new(CarbonHotkeyContext {
            id_to_action: HashMap::new(),
            tx,
        });
        let context_ptr = context.as_mut() as *mut CarbonHotkeyContext as *mut std::ffi::c_void;

        let mut handler_ref: *mut std::ffi::c_void = std::ptr::null_mut();
        // 同时监听 'keyb' + 5 和 'hots' + 1 两种事件类
        let event_specs = [
            EventTypeSpec {
                event_class: CARBON_EVENT_CLASS_KEYBOARD,
                event_kind: CARBON_EVENT_HOT_KEY_PRESSED,
            },
            EventTypeSpec {
                event_class: CARBON_EVENT_CLASS_HOT_KEY,
                event_kind: CARBON_EVENT_HOT_KEY_PRESSED_ALT,
            },
        ];
        debug!(
            "InstallEventHandler listening: class=0x{:08X}, kind={} | class=0x{:08X}, kind={}",
            event_specs[0].event_class,
            event_specs[0].event_kind,
            event_specs[1].event_class,
            event_specs[1].event_kind
        );
        let status = InstallEventHandler(
            target,
            Some(hotkey_event_handler),
            2,
            event_specs.as_ptr(),
            context_ptr,
            &mut handler_ref,
        );
        if status != NO_ERR || handler_ref.is_null() {
            ctx.result = Err(format!("InstallEventHandler 失败: status={status}"));
            return;
        }
        debug!("InstallEventHandler 成功: handler_ref={:p}", handler_ref);

        let mut hotkey_refs = Vec::new();
        for (index, hotkey) in hotkeys.into_iter().enumerate() {
            register_hotkey(
                target,
                &mut context,
                &mut hotkey_refs,
                index as u32 + 1,
                hotkey,
            );
        }

        if hotkey_refs.is_empty() {
            let _ = RemoveEventHandler(handler_ref);
            ctx.result = Err("没有成功注册任何全局快捷键".to_string());
            return;
        }

        let registered_count = hotkey_refs.len();
        runtime.handler_ref = handler_ref as usize;
        runtime.hotkey_refs = hotkey_refs.into_iter().map(|r| r as usize).collect();
        runtime.context_ptr = Box::into_raw(context) as usize;
        info!(count = registered_count, "Carbon 全局快捷键监听已启动");
    }
}

extern "C" fn do_uninstall(_ctx: *mut std::ffi::c_void) {
    if let Ok(mut runtime) = carbon_state().lock() {
        unsafe {
            uninstall_locked(&mut runtime);
        }
    }
}

fn run_on_main_thread(
    context: *mut std::ffi::c_void,
    work: extern "C" fn(*mut std::ffi::c_void),
) -> Result<(), String> {
    if is_main_thread()? {
        work(context);
    } else {
        unsafe {
            dispatch_sync_f(
                &DISPATCH_MAIN_QUEUE as *const std::ffi::c_void as *mut std::ffi::c_void,
                context,
                work,
            );
        }
    }
    Ok(())
}

fn is_main_thread() -> Result<bool, String> {
    use objc2::msg_send;

    unsafe {
        let thread_cls = objc2::runtime::AnyClass::get(c"NSThread")
            .ok_or_else(|| "无法获取 NSThread 类".to_string())?;
        let result: i8 = msg_send![thread_cls, isMainThread];
        Ok(result != 0)
    }
}

unsafe fn uninstall_locked(runtime: &mut CarbonRuntimeState) {
    for hotkey_ref in runtime.hotkey_refs.drain(..) {
        let _ = UnregisterEventHotKey(hotkey_ref as *mut std::ffi::c_void);
    }

    if runtime.handler_ref != 0 {
        let _ = RemoveEventHandler(runtime.handler_ref as *mut std::ffi::c_void);
        runtime.handler_ref = 0;
    }

    if runtime.context_ptr != 0 {
        let _ = Box::from_raw(runtime.context_ptr as *mut CarbonHotkeyContext);
        runtime.context_ptr = 0;
    }
}

fn carbon_state() -> &'static Mutex<CarbonRuntimeState> {
    CARBON_STATE.get_or_init(|| Mutex::new(CarbonRuntimeState::default()))
}

unsafe fn register_hotkey(
    target: *mut std::ffi::c_void,
    context: &mut CarbonHotkeyContext,
    hotkey_refs: &mut Vec<*mut std::ffi::c_void>,
    id: u32,
    hotkey: ParsedHotkey,
) {
    let hotkey_id = EventHotKeyID {
        signature: OMNI_SIGNATURE,
        id,
    };
    let mut hotkey_ref: *mut std::ffi::c_void = std::ptr::null_mut();
    let status = RegisterEventHotKey(
        hotkey.key_code as u32,
        hotkey.modifiers,
        hotkey_id,
        target,
        0,
        &mut hotkey_ref,
    );

    if status == NO_ERR && !hotkey_ref.is_null() {
        context.id_to_action.insert(id, hotkey.action.clone());
        hotkey_refs.push(hotkey_ref);
        info!(action = %hotkey.action, accelerator = %hotkey.accelerator, "Carbon 全局热键已注册");
    } else {
        warn!(
            action = %hotkey.action,
            accelerator = %hotkey.accelerator,
            "RegisterEventHotKey 失败: status={status}"
        );
    }
}

unsafe extern "C" fn hotkey_event_handler(
    _next_handler: *mut std::ffi::c_void,
    event: *mut std::ffi::c_void,
    user_data: *mut std::ffi::c_void,
) -> i32 {
    debug!("hotkey_event_handler 被调用");

    if event.is_null() || user_data.is_null() {
        warn!(
            "hotkey_event_handler 收到空指针: event={}, user_data={}",
            event as usize, user_data as usize
        );
        return NO_ERR;
    }

    let mut hotkey_id = EventHotKeyID {
        signature: 0,
        id: 0,
    };
    let status = get_hotkey_id(event, &mut hotkey_id);

    if status != NO_ERR {
        warn!(
            "GetEventParameter 失败: type=0x{:08X}, status={}",
            CARBON_TYPE_EVENT_HOT_KEY_ID, status
        );
        return NO_ERR;
    }

    debug!(
        "GetEventParameter(hkid) 成功: signature=0x{:08X}, id={}, OMNI=0x{:08X}",
        hotkey_id.signature, hotkey_id.id, OMNI_SIGNATURE
    );

    if hotkey_id.signature == OMNI_SIGNATURE {
        let context = &*(user_data as *const CarbonHotkeyContext);
        if let Some(action) = context.id_to_action.get(&hotkey_id.id) {
            info!(action = %action, id = hotkey_id.id, "快捷键触发");
            let _ = context.tx.send(HotkeyEvent {
                action: action.clone(),
            });
        } else {
            warn!(id = hotkey_id.id, "未找到对应 action");
        }
    } else {
        warn!(
            signature = %format_args!("0x{:08X}", hotkey_id.signature),
            expected = %format_args!("0x{:08X}", OMNI_SIGNATURE),
            "signature 不匹配，跳过"
        );
    }

    NO_ERR
}

unsafe fn get_hotkey_id(
    event: *mut std::ffi::c_void,
    out: &mut EventHotKeyID,
) -> i32 {
    GetEventParameter(
        event,
        CARBON_EVENT_PARAM_DIRECT_OBJECT,
        CARBON_TYPE_EVENT_HOT_KEY_ID,
        std::ptr::null_mut(),
        std::mem::size_of::<EventHotKeyID>() as u32,
        std::ptr::null_mut(),
        out as *mut EventHotKeyID as *mut std::ffi::c_void,
    )
}
