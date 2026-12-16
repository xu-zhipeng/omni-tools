//! macOS 快捷键字符串解析与虚拟键码映射。

/// NSEventModifierFlags（只保留热键修饰键位）。
pub(super) const NS_COMMAND: u64 = 0x100000;
pub(super) const NS_CONTROL: u64 = 0x40000;
pub(super) const NS_OPTION: u64 = 0x80000;
pub(super) const NS_SHIFT: u64 = 0x20000;

/// Carbon 修饰键常量，数值不同于 NSEventModifierFlags。
pub(super) const CARBON_CMD: u32 = 0x0100;
pub(super) const CARBON_SHIFT: u32 = 0x0200;
pub(super) const CARBON_OPTION: u32 = 0x0800;
pub(super) const CARBON_CONTROL: u32 = 0x1000;

/// 将 NSEvent 修饰键掩码转换为 Carbon 修饰键掩码。
pub(super) fn ns_modifiers_to_carbon(ns_mods: u64) -> u32 {
    let mut carbon = 0u32;
    if ns_mods & NS_COMMAND != 0 {
        carbon |= CARBON_CMD;
    }
    if ns_mods & NS_CONTROL != 0 {
        carbon |= CARBON_CONTROL;
    }
    if ns_mods & NS_OPTION != 0 {
        carbon |= CARBON_OPTION;
    }
    if ns_mods & NS_SHIFT != 0 {
        carbon |= CARBON_SHIFT;
    }
    carbon
}

/// macOS 虚拟键码（基于 HID 物理键位置，与 Carbon 时代一致）。
pub(super) fn macos_key_code(name: &str) -> Option<u16> {
    Some(match name {
        "A" => 0x00,
        "B" => 0x0B,
        "C" => 0x08,
        "D" => 0x02,
        "E" => 0x0E,
        "F" => 0x03,
        "G" => 0x05,
        "H" => 0x04,
        "I" => 0x22,
        "J" => 0x26,
        "K" => 0x28,
        "L" => 0x25,
        "M" => 0x2E,
        "N" => 0x2D,
        "O" => 0x1F,
        "P" => 0x23,
        "Q" => 0x0C,
        "R" => 0x0F,
        "S" => 0x01,
        "T" => 0x11,
        "U" => 0x20,
        "V" => 0x09,
        "W" => 0x0D,
        "X" => 0x07,
        "Y" => 0x10,
        "Z" => 0x06,
        "0" => 0x1D,
        "1" => 0x12,
        "2" => 0x13,
        "3" => 0x14,
        "4" => 0x15,
        "5" => 0x17,
        "6" => 0x16,
        "7" => 0x1A,
        "8" => 0x1C,
        "9" => 0x19,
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
        "F1" => 0x7A,
        "F2" => 0x78,
        "F3" => 0x63,
        "F4" => 0x76,
        "F5" => 0x60,
        "F6" => 0x61,
        "F7" => 0x62,
        "F8" => 0x64,
        "F9" => 0x65,
        "F10" => 0x6D,
        "F11" => 0x67,
        "F12" => 0x6F,
        "F13" => 0x69,
        "F14" => 0x6B,
        "F15" => 0x71,
        "F16" => 0x6A,
        "F17" => 0x40,
        "F18" => 0x4F,
        "F19" => 0x50,
        "F20" => 0x5A,
        "F21" => 0x41,
        "F22" => 0x43,
        "F23" => 0x44,
        "F24" => 0x45,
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

/// 解析快捷键字符串为 macOS 虚拟键码 + NSEvent 修饰键掩码。
pub(in crate::macos) fn parse_accelerator_macos(accelerator: &str) -> Result<(u16, u64), String> {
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

    let key_name = keys
        .first()
        .ok_or_else(|| format!("快捷键「{accelerator}」缺少主键"))?;
    if keys.len() > 1 {
        return Err(format!("无效快捷键组合：{accelerator}"));
    }

    let key_code = macos_key_code(key_name).ok_or_else(|| format!("未知按键：{key_name}"))?;
    Ok((key_code, modifiers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_map_letters_digits_and_special_keys() {
        assert_eq!(macos_key_code("A"), Some(0x00));
        assert_eq!(macos_key_code("Z"), Some(0x06));
        assert_eq!(macos_key_code("5"), Some(0x17));
        assert_eq!(macos_key_code("Space"), Some(0x31));
        assert_eq!(macos_key_code("Return"), Some(0x24));
        assert_eq!(macos_key_code("Escape"), Some(0x35));
        assert_eq!(macos_key_code("Tab"), Some(0x30));
    }

    #[test]
    fn should_map_arrow_and_function_keys() {
        assert_eq!(macos_key_code("Up"), Some(0x7E));
        assert_eq!(macos_key_code("ArrowDown"), Some(0x7D));
        assert_eq!(macos_key_code("Left"), Some(0x7B));
        assert_eq!(macos_key_code("ArrowRight"), Some(0x7C));
        assert_eq!(macos_key_code("F1"), Some(0x7A));
        assert_eq!(macos_key_code("F12"), Some(0x6F));
        assert_eq!(macos_key_code("F24"), Some(0x45));
    }

    #[test]
    fn should_return_none_for_unknown_key() {
        assert_eq!(macos_key_code("Invalid"), None);
        assert_eq!(macos_key_code(""), None);
    }

    #[test]
    fn should_parse_single_and_multi_modifier_shortcuts() {
        let (key, mods) = parse_accelerator_macos("Command+Space").unwrap();
        assert_eq!(key, 0x31);
        assert_eq!(mods, NS_COMMAND);

        let (key, mods) = parse_accelerator_macos("Command+Shift+V").unwrap();
        assert_eq!(key, 0x09);
        assert_eq!(mods, NS_COMMAND | NS_SHIFT);

        let (key, mods) = parse_accelerator_macos("Ctrl+Alt+Shift+Command+F").unwrap();
        assert_eq!(key, 0x03);
        assert_eq!(mods, NS_CONTROL | NS_OPTION | NS_SHIFT | NS_COMMAND);
    }

    #[test]
    fn should_parse_modifier_aliases() {
        assert_eq!(parse_accelerator_macos("Control+K").unwrap().1, NS_CONTROL);
        assert_eq!(parse_accelerator_macos("Alt+X").unwrap().1, NS_OPTION);
        assert_eq!(parse_accelerator_macos("Meta+Space").unwrap().1, NS_COMMAND);
        assert_eq!(parse_accelerator_macos("Win+Space").unwrap().1, NS_COMMAND);
        assert_eq!(
            parse_accelerator_macos("Super+Space").unwrap().1,
            NS_COMMAND
        );
    }

    #[test]
    fn should_reject_invalid_shortcuts() {
        assert!(parse_accelerator_macos("").is_err());
        assert!(parse_accelerator_macos("Ctrl+").is_err());
        assert!(parse_accelerator_macos("Command+K+V").is_err());
        assert!(parse_accelerator_macos("Command+NotExist").is_err());
    }

    #[test]
    fn should_convert_ns_modifiers_to_carbon() {
        assert_eq!(ns_modifiers_to_carbon(NS_COMMAND), CARBON_CMD);
        assert_eq!(ns_modifiers_to_carbon(NS_OPTION), CARBON_OPTION);
        assert_eq!(ns_modifiers_to_carbon(NS_CONTROL), CARBON_CONTROL);
        assert_eq!(ns_modifiers_to_carbon(NS_SHIFT), CARBON_SHIFT);
        assert_eq!(
            ns_modifiers_to_carbon(NS_COMMAND | NS_OPTION | NS_CONTROL | NS_SHIFT),
            CARBON_CMD | CARBON_OPTION | CARBON_CONTROL | CARBON_SHIFT
        );
        assert_eq!(ns_modifiers_to_carbon(0x1000000 | NS_COMMAND), CARBON_CMD);
    }
}
