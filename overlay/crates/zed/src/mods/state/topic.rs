use serde::Deserialize;
use std::collections::BTreeSet;

/// Providers publish a topic only when their snapshot changes. Consumers
/// replace their subscriptions on each successful render.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(in super::super) enum Topic {
    Diagnostics,
    Visibility,
    Project,
    Workspace,
    Focus,
    Panes,
    Terminals,
    Placement,
    Window,
    Settings,
    Theme,
    Layouts,
    Keys,
    Features,
    LocalStorage,
    Shared,
}

#[derive(Default, Deserialize)]
#[serde(transparent)]
pub(in super::super) struct Topics(BTreeSet<Topic>);

impl Topics {
    pub(in super::super) fn contains(&self, topic: Topic) -> bool {
        self.0.contains(&topic)
    }
}
