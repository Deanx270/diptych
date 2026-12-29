use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_DELETE, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT,
    VK_NEXT, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA,
    VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_SPACE, VK_TAB,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub modifiers: u32,
    pub vk: u16,
    pub label: String,
}

impl Default for HotkeySpec {
    fn default() -> Self {
        Self {
            modifiers: MOD_CONTROL,
            vk: VK_OEM_3,
            label: "Ctrl+`".to_string(),
        }
    }
}

/// Parses a human-readable shortcut such as `"Ctrl+`"` or `"Ctrl+Shift+V"`.
///
/// Rejects bare non-function keys so callers cannot accidentally hijack typing keys globally.
#[must_use]
pub fn parse_global_hotkey(spec: &str) -> Option<HotkeySpec> {
    let parsed = parse_key_combo(spec)?;
    let is_fn_key = (0x70..=0x7B).contains(&parsed.vk);
    if parsed.modifiers == 0 && !is_fn_key {
        return None;
    }
    Some(parsed)
}

/// Parses any key combination, including modifier-less keys.
#[must_use]
pub fn parse_key_combo(spec: &str) -> Option<HotkeySpec> {
    let mut modifiers = 0u32;
    let mut vk: Option<u16> = None;

    for raw in spec.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => modifiers |= MOD_CONTROL,
            "shift" => modifiers |= MOD_SHIFT,
            "alt" => modifiers |= MOD_ALT,
            "win" | "super" | "meta" => modifiers |= MOD_WIN,
            _ => {
                if vk.is_some() {
                    return None;
                }
                vk = parse_vk(&lower);
            }
        }
    }

    let vk = vk?;
    let label = format_hotkey(modifiers, vk)?;
    Some(HotkeySpec {
        modifiers,
        vk,
        label,
    })
}

/// Formats Win32 modifiers and virtual-key code into a canonical display label.
///
/// Returns `None` for bare modifier keys and unsupported codes.
#[must_use]
pub fn format_hotkey(modifiers: u32, vk: u16) -> Option<String> {
    let key_name = format_vk(vk)?;
    let mut parts = Vec::with_capacity(5);
    if modifiers & MOD_CONTROL != 0 {
        parts.push("Ctrl");
    }
    if modifiers & MOD_SHIFT != 0 {
        parts.push("Shift");
    }
    if modifiers & MOD_ALT != 0 {
        parts.push("Alt");
    }
    if modifiers & MOD_WIN != 0 {
        parts.push("Win");
    }
    parts.push(&key_name);
    Some(parts.join("+"))
}

/// Formats currently held modifiers while a user is pressing a shortcut chord.
#[must_use]
pub fn format_modifier_prefix(modifiers: u32) -> Option<String> {
    let mut parts = Vec::with_capacity(4);
    if modifiers & MOD_CONTROL != 0 {
        parts.push("Ctrl");
    }
    if modifiers & MOD_SHIFT != 0 {
        parts.push("Shift");
    }
    if modifiers & MOD_ALT != 0 {
        parts.push("Alt");
    }
    if modifiers & MOD_WIN != 0 {
        parts.push("Win");
    }
    (!parts.is_empty()).then(|| format!("{}+...", parts.join("+")))
}

fn parse_vk(lower: &str) -> Option<u16> {
    if lower.len() == 1 {
        let ch = lower.as_bytes()[0];
        if ch.is_ascii_lowercase() {
            return Some(u16::from(ch.to_ascii_uppercase()));
        }
        if ch.is_ascii_digit() {
            return Some(u16::from(ch));
        }
    }
    if let Some(rest) = lower.strip_prefix('f')
        && let Ok(n) = rest.parse::<u16>()
        && (1..=12).contains(&n)
    {
        return Some(0x70 + (n - 1));
    }
    match lower {
        "`" | "~" | "backquote" | "grave" => Some(VK_OEM_3),
        "-" | "minus" => Some(VK_OEM_MINUS),
        "=" | "plus" | "equal" => Some(VK_OEM_PLUS),
        "[" => Some(VK_OEM_4),
        "]" => Some(VK_OEM_6),
        "\\" => Some(VK_OEM_5),
        ";" => Some(VK_OEM_1),
        "'" => Some(VK_OEM_7),
        "," => Some(VK_OEM_COMMA),
        "." => Some(VK_OEM_PERIOD),
        "/" => Some(VK_OEM_2),
        "space" => Some(VK_SPACE),
        "tab" => Some(VK_TAB),
        "enter" | "return" => Some(VK_RETURN),
        "esc" | "escape" => Some(VK_ESCAPE),
        "ins" | "insert" => Some(VK_INSERT),
        "del" | "delete" => Some(VK_DELETE),
        "home" => Some(VK_HOME),
        "end" => Some(VK_END),
        "pgup" | "pageup" => Some(VK_PRIOR),
        "pgdn" | "pagedown" => Some(VK_NEXT),
        _ => None,
    }
}

fn format_vk(vk: u16) -> Option<String> {
    if (b'A' as u16..=b'Z' as u16).contains(&vk) || (b'0' as u16..=b'9' as u16).contains(&vk) {
        return Some((vk as u8 as char).to_string());
    }
    if (0x70..=0x7B).contains(&vk) {
        return Some(format!("F{}", vk - 0x70 + 1));
    }
    let name = match vk {
        VK_OEM_3 => "`",
        VK_OEM_MINUS => "-",
        VK_OEM_PLUS => "=",
        VK_OEM_4 => "[",
        VK_OEM_6 => "]",
        VK_OEM_5 => "\\",
        VK_OEM_1 => ";",
        VK_OEM_7 => "'",
        VK_OEM_COMMA => ",",
        VK_OEM_PERIOD => ".",
        VK_OEM_2 => "/",
        VK_SPACE => "Space",
        VK_TAB => "Tab",
        VK_RETURN => "Enter",
        VK_ESCAPE => "Esc",
        VK_INSERT => "Insert",
        VK_DELETE => "Delete",
        VK_HOME => "Home",
        VK_END => "End",
        VK_PRIOR => "PgUp",
        VK_NEXT => "PgDn",
        _ => return None,
    };
    Some(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_global_hotkeys() {
        let dflt = parse_global_hotkey("Ctrl+`").unwrap();
        assert_eq!(dflt, HotkeySpec::default());

        let combo = parse_global_hotkey("shift + ctrl + v").unwrap();
        assert_eq!(combo.modifiers, MOD_CONTROL | MOD_SHIFT);
        assert_eq!(combo.vk, u16::from(b'V'));
        assert_eq!(combo.label, "Ctrl+Shift+V");

        let fn_key = parse_global_hotkey("F9").unwrap();
        assert_eq!(fn_key.modifiers, 0);
        assert_eq!(fn_key.vk, 0x78);
        assert_eq!(fn_key.label, "F9");
    }

    #[test]
    fn formats_live_modifier_prefix_while_holding_keys() {
        assert_eq!(format_modifier_prefix(0), None);
        assert_eq!(format_modifier_prefix(MOD_CONTROL).as_deref(), Some("Ctrl+..."));
        assert_eq!(
            format_modifier_prefix(MOD_CONTROL | MOD_SHIFT | MOD_ALT).as_deref(),
            Some("Ctrl+Shift+Alt+...")
        );
    }

    #[test]
    fn rejects_bare_typing_keys_and_modifier_only_specs() {
        assert_eq!(parse_global_hotkey("v"), None);
        assert_eq!(parse_global_hotkey("Ctrl+Shift"), None);
        assert_eq!(parse_global_hotkey("Ctrl+A+B"), None);
        assert_eq!(format_hotkey(MOD_CONTROL, 0x11), None);
    }
}
