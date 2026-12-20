//! CSI-u key presses and negotiated releases. Keep IME text and legacy function-key sequences on their native paths.
use super::{Keystroke, Modes};

pub(super) fn encode(key: &Keystroke, mode: Modes, modifiers: u32) -> Option<String> {
    encode_event(key, mode, modifiers, false)
}

fn encode_event(key: &Keystroke, mode: Modes, modifiers: u32, release: bool) -> Option<String> {
    if release
        && (!mode.contains(Modes::REPORT_EVENT_TYPES)
            || !mode.intersects(Modes::DISAMBIGUATE | Modes::REPORT_ALL_KEYS))
    {
        return None;
    }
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
    Some(if release {
        format!("\x1b[{code};{modifiers}:3u")
    } else if modifiers == 1 {
        format!("\x1b[{code}u")
    } else {
        format!("\x1b[{code};{modifiers}u")
    })
}

impl crate::Terminal {
    pub fn jeg_release(&self, key: &Keystroke) {
        if !self.vi_mode_enabled()
            && let Some(sequence) =
                encode_event(key, self.last_content.mode, super::modifier_code(key), true)
        {
            self.write_to_pty(sequence.into_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::to_esc_str;
    use super::*;

    #[test]
    fn release_requires_event_reporting_and_an_encoded_press() {
        let key = Keystroke::parse("a").unwrap();
        let all = Modes::REPORT_ALL_KEYS;
        let events = Modes::REPORT_EVENT_TYPES;
        assert_eq!(encode_event(&key, all, 1, true), None);
        assert_eq!(
            encode_event(&key, events | Modes::DISAMBIGUATE, 1, true),
            None
        );
        assert_eq!(
            encode_event(&key, events | all, 1, true).as_deref(),
            Some("\x1b[97;1:3u")
        );
    }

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
