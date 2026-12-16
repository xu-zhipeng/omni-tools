use std::collections::HashSet;

use omni_core::{
    validation::{is_modifier_gesture, validate_shortcut_format},
    AppError, AppResult, HotkeySettings,
};
use crate::platform::{HotkeyAdapter, HotkeyRegistration};
use tracing::warn;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppHotkeyBinding {
    pub app_id: String,
    pub accelerator: String,
}

pub struct HotkeyService<A: HotkeyAdapter> {
    adapter: A,
    registered: Vec<(String, String)>,
}

impl<A: HotkeyAdapter> HotkeyService<A> {
    pub fn new(adapter: A) -> Self {
        Self {
            adapter,
            registered: Vec::new(),
        }
    }

    /// 启动时兼容旧版本已写入的冲突配置，优先保留全局入口，不改写用户设置。
    pub fn restore_hotkeys(
        &mut self,
        settings: &HotkeySettings,
        app_bindings: &[AppHotkeyBinding],
    ) -> AppResult<()> {
        let mut registrations = collect_registrations(settings, app_bindings)?;
        let mut seen = HashSet::new();
        registrations.retain(|entry| {
            let unique = seen.insert(conflict_key::<A>(&entry.accelerator));
            if !unique {
                warn!(action = %entry.action, "已跳过重复快捷键，请在设置中修正");
            }
            unique
        });
        self.apply_hotkeys(registrations)
    }

    pub fn prepare_hotkeys(
        settings: &HotkeySettings,
        app_bindings: &[AppHotkeyBinding],
    ) -> AppResult<Vec<HotkeyRegistration>> {
        let registrations = collect_registrations(settings, app_bindings)?;
        let mut seen = HashSet::new();
        for entry in &registrations {
            if !seen.insert(conflict_key::<A>(&entry.accelerator)) {
                return Err(AppError::hotkey_conflict(format!(
                    "快捷键 `{}` 存在应用内部冲突", entry.accelerator
                )));
            }
        }
        Ok(registrations)
    }

    pub fn apply_hotkeys(&mut self, registrations: Vec<HotkeyRegistration>) -> AppResult<()> {
        self.adapter.unregister_all()?;
        self.registered.clear();

        for registration in registrations {
            self.adapter.register(&registration)?;
            self.registered
                .push((registration.action, registration.accelerator));
        }

        Ok(())
    }

    #[allow(dead_code)]
    pub fn unregister_all(&mut self) -> AppResult<()> {
        self.adapter.unregister_all()?;
        self.registered.clear();
        Ok(())
    }

    pub fn registered_hotkeys(&self) -> &Vec<(String, String)> {
        &self.registered
    }
}

fn collect_registrations(
    settings: &HotkeySettings,
    app_bindings: &[AppHotkeyBinding],
) -> AppResult<Vec<HotkeyRegistration>> {
    let mut registrations = Vec::new();

    push_shortcut_registration(
        &mut registrations,
        "open_search",
        settings.open_search.as_deref(),
    )?;
    push_shortcut_registration(
        &mut registrations,
        "open_clipboard_history",
        settings.open_clipboard_history.as_deref(),
    )?;
    push_shortcut_registration(
        &mut registrations,
        "open_quick_link",
        settings.open_quick_link.as_deref(),
    )?;
    push_shortcut_registration(
        &mut registrations,
        "open_app_shortcut",
        settings.open_app_shortcut.as_deref(),
    )?;

    for app_binding in app_bindings {
        push_shortcut_registration(
            &mut registrations,
            &format!("launch_app:{}", app_binding.app_id),
            Some(&app_binding.accelerator),
        )?;
    }

    Ok(registrations)
}

fn push_shortcut_registration(
    registrations: &mut Vec<HotkeyRegistration>,
    action: &str,
    accelerator: Option<&str>,
) -> AppResult<()> {
    let Some(accelerator) = accelerator.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };

    if let Err(e) = validate_shortcut_format(accelerator) {
        warn!("跳过无效快捷键配置 {}: {}", action, e);
        return Ok(());
    }

    if cfg!(not(target_os = "macos")) && is_modifier_gesture(accelerator) {
        warn!("跳过修饰键手势 {}: {}，当前平台不支持", action, accelerator);
        return Ok(());
    }

    registrations.push(HotkeyRegistration {
        action: action.to_string(),
        accelerator: accelerator.to_string(),
    });
    Ok(())
}

fn conflict_key<A: HotkeyAdapter>(accelerator: &str) -> String {
    if let Some(id) = A::native_hotkey_id(accelerator) {
        return id;
    }

    // 修饰键手势和未提供原生标识的平台按名称比较。
    let lower = accelerator.to_ascii_lowercase();
    let mut parts: Vec<_> = lower
        .split('+')
        .map(|part| match part.trim() {
            "ctrl" => "control",
            "alt" => "option",
            "meta" | "win" | "super" => "command",
            other => other,
        })
        .collect();
    parts.sort_unstable();
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use omni_core::{AppResult, HotkeySettings};
    use crate::platform::{HotkeyAdapter, HotkeyRegistration};

    use super::{AppHotkeyBinding, HotkeyService};

    #[derive(Default)]
    struct FakeHotkeyAdapter {
        registered: std::sync::Mutex<Vec<HotkeyRegistration>>,
    }

    impl HotkeyAdapter for FakeHotkeyAdapter {
        fn register(&self, registration: &HotkeyRegistration) -> AppResult<()> {
            self.registered
                .lock()
                .expect("mutex should not be poisoned")
                .push(registration.clone());
            Ok(())
        }

        fn unregister(&self, _accelerator: &str) -> AppResult<()> {
            Ok(())
        }

        fn unregister_all(&self) -> AppResult<()> {
            self.registered
                .lock()
                .expect("mutex should not be poisoned")
                .clear();
            Ok(())
        }
    }

    #[test]
    fn should_register_default_hotkeys() {
        let adapter = FakeHotkeyAdapter::default();
        let mut service = HotkeyService::new(adapter);
        let settings = HotkeySettings::for_platform(omni_core::TargetPlatform::MacOs);

        service
            .restore_hotkeys(&settings, &[])
            .expect("default hotkeys should register");

        assert_eq!(service.registered_hotkeys().len(), 4);
    }

    #[test]
    fn should_detect_conflicting_app_hotkeys() {
        let adapter = FakeHotkeyAdapter::default();
        let mut service = HotkeyService::new(adapter);
        let settings = HotkeySettings {
            open_search: Some("Option+Space".to_string()),
            open_clipboard_history: None,
            open_quick_link: None,
            open_app_shortcut: None,
        };

        let bindings = [AppHotkeyBinding {
            app_id: "demo".to_string(),
            accelerator: "Alt+Space".to_string(),
        }];
        let error = HotkeyService::<FakeHotkeyAdapter>::prepare_hotkeys(&settings, &bindings)
            .expect_err("duplicate hotkey should be rejected");
        assert!(error.to_string().contains("应用内部冲突"));
        service.restore_hotkeys(&settings, &bindings).unwrap();
        assert_eq!(
            service.registered_hotkeys(),
            &[("open_search".into(), "Option+Space".into())]
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn should_register_search_modifier_gesture_when_enabled() {
        let adapter = FakeHotkeyAdapter::default();
        let mut service = HotkeyService::new(adapter);
        let settings = HotkeySettings {
            open_search: Some("Ctrl+Alt".to_string()),
            open_clipboard_history: None,
            open_quick_link: None,
            open_app_shortcut: None,
        };

        service
            .restore_hotkeys(&settings, &[])
            .expect("modifier gesture should register");

        assert_eq!(
            service.registered_hotkeys(),
            &vec![("open_search".to_string(), "Ctrl+Alt".to_string())]
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn should_register_app_modifier_gesture_hotkey() {
        let adapter = FakeHotkeyAdapter::default();
        let mut service = HotkeyService::new(adapter);
        let settings = HotkeySettings {
            open_search: None,
            open_clipboard_history: None,
            open_quick_link: None,
            open_app_shortcut: None,
        };

        service
            .restore_hotkeys(
                &settings,
                &[AppHotkeyBinding {
                    app_id: "demo".to_string(),
                    accelerator: "Ctrl+Alt".to_string(),
                }],
            )
            .expect("app modifier gesture should register");

        assert_eq!(
            service.registered_hotkeys(),
            &vec![("launch_app:demo".to_string(), "Ctrl+Alt".to_string())]
        );
    }
}
