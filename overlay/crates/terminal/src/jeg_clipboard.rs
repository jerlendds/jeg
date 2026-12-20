//! The parser only admits OSC 52 stores. Check the current user setting at dispatch.
pub(super) fn can_write(enabled: bool, data: &str) -> bool {
    enabled && data.len() <= 64 * 1024
}

impl super::Terminal {
    pub fn clear_selection(&mut self) {
        self.set_selection(None);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn neither_backend_allows_clipboard_queries() {
        use alacritty_terminal::term::Osc52;
        let live = crate::alacritty::pty_term_config(100, Default::default());
        let display = crate::alacritty::display_only_term_config(100, Default::default());
        assert_eq!(live.osc52, Osc52::OnlyCopy);
        assert_eq!(display.osc52, Osc52::Disabled);
    }

    #[test]
    fn osc52_is_opt_in_and_bounded_in_bytes() {
        assert!(!super::can_write(false, "text"));
        let limit = "é".repeat(32768);
        assert!(super::can_write(true, &limit));
        assert!(!super::can_write(true, &(limit + "x")));
    }
}
