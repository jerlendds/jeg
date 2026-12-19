//! CSI-u key presses. Keep IME text and legacy function-key sequences on their native paths.
use super::{Keystroke, Modes};

pub(super) fn encode(key: &Keystroke, mode: Modes, modifiers: u32) -> Option<String> {
    let all = mode.contains(Modes::REPORT_ALL_KEYS);
    let code = match key.key.as_str() {
        "escape" => 27,
        "enter" if all || modifiers > 1 => 13,
        "tab" if all || modifiers > 1 => 9,
        "backspace" if all || modifiers > 1 => 127,
        "space" if all || modifiers > 2 => 32,
        text if all || modifiers > 2 => {
            let mut chars = text.chars();
            let first = chars.next()?;
            if chars.next().is_some() || first.is_control() {
                return None;
            }
            first.to_ascii_lowercase() as u32
        }
        _ => return None,
    };
    let modifiers = modifiers + 8 * u32::from(key.modifiers.platform);
    Some(if modifiers == 1 {
        format!("\x1b[{code}u")
    } else {
        format!("\x1b[{code};{modifiers}u")
    })
}

#[cfg(test)]
mod tests {
    use super::super::to_esc_str;
    use super::*;

    #[test]
    fn negotiated_keys_revert_to_legacy() {
        let key = Keystroke::parse("ctrl-i").unwrap();
        assert_eq!(
            to_esc_str(&key, Modes::DISAMBIGUATE, false).as_deref(),
            Some("\x1b[105;5u")
        );
        assert_eq!(to_esc_str(&key, Modes::NONE, false).as_deref(), Some("\t"));
        let enter = Keystroke::parse("enter").unwrap();
        assert_eq!(
            to_esc_str(&enter, Modes::REPORT_ALL_KEYS, false).as_deref(),
            Some("\x1b[13u")
        );
        assert_eq!(
            to_esc_str(&enter, Modes::DISAMBIGUATE, false).as_deref(),
            Some("\r")
        );
    }
}
