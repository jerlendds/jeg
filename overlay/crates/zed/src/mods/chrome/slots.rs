// Layout names are aliases, never catalog entries with implicit grants.
pub(crate) const SLOTS: &[(&str, &str)] = &[
    ("sheet-side", "side"),
    ("sheet-tabs", "sheet-tabs"),
    ("sheet-pane", "header"),
    ("spaces", "spaces"),
    ("agents", "agents"),
    ("tabs", "tabs"),
    ("pane", "header"),
    ("workspace-chrome", "workspace"),
    ("workspace-status", "status"),
    ("menu", "menu"),
    ("prompt", "rename"),
    ("confirm", "confirm"),
    ("help", "welcome"),
    ("picker", "picker"),
    ("toast", "toast"),
    ("peek", "peek"),
];

use std::sync::Arc;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Reuse,
    Install,
    Stock,
}

// Compare the installed definition by identity so a fresh reload can recover
// even when its manifest and source bytes are unchanged.
pub(crate) fn choose<T>(
    name: &str,
    candidate: Option<&Arc<T>>,
    current: Option<(&Arc<T>, bool, Option<&Arc<T>>)>,
) -> Choice {
    let Some((mounted, failed, rejected)) = current else {
        return Choice::Install;
    };
    let Some(candidate) = candidate else {
        return if SLOTS.iter().any(|(slot, _)| *slot == name) && !failed {
            Choice::Reuse
        } else {
            Choice::Stock
        };
    };
    if Arc::ptr_eq(candidate, mounted) {
        if failed && SLOTS.iter().any(|(slot, _)| *slot == name) {
            return Choice::Stock;
        }
        return Choice::Reuse;
    }
    if rejected.is_some_and(|old| Arc::ptr_eq(candidate, old)) {
        return Choice::Reuse;
    }
    Choice::Install
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_tabs_is_local_and_failed_source_is_retried_only_after_reload() {
        let stock = Arc::new("jeg-chrome");
        let tabs = Arc::new("sheet-tabs");
        let original = Some((&stock, false, None));
        assert_eq!(choose("sheet-tabs", Some(&tabs), original), Choice::Install);
        for name in ["spaces", "agents", "sheet-pane", "workspace-status"] {
            assert_eq!(choose(name, None, original), Choice::Reuse);
        }
        let failed = Some((&tabs, true, None));
        assert_eq!(choose("sheet-tabs", Some(&tabs), failed), Choice::Stock);
        assert_eq!(choose("sheet-tabs", None, failed), Choice::Stock);
        let restored = Some((&stock, false, Some(&tabs)));
        assert_eq!(choose("sheet-tabs", Some(&tabs), restored), Choice::Reuse);
        let fixed = Arc::new("sheet-tabs");
        assert_eq!(
            choose("sheet-tabs", Some(&fixed), restored),
            Choice::Install
        );
    }
}
