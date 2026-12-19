//! Pane names across restarts. The panes are saved by the workspace database.
//! Names sit beside it, in pane order, so its schema stays the editor's own.
use super::Panes;
use crate::{PaneGroup, WorkspaceId, persistence::model::SerializedPaneGroup};
use db::kvp::KeyValueStore;
use gpui::App;
use std::future::Future;
use util::ResultExt as _;

const NAMESPACE: &str = "jeg_pane_names";

/// Add names to a group saved from `center`.
pub(crate) fn label(group: &mut SerializedPaneGroup, center: &PaneGroup, panes: &Panes) {
    let mut ids = center.panes().into_iter().map(|pane| pane.entity_id());
    group.for_each_pane(&mut |pane| {
        pane.name = ids
            .next()
            .and_then(|id| panes.name(id))
            .map(ToString::to_string);
    });
}

/// Names of the panes that come back, which are those with a saved item.
fn collect(group: &mut SerializedPaneGroup) -> Vec<Option<String>> {
    let mut names = Vec::new();
    group.for_each_pane(&mut |pane| {
        if !pane.children.is_empty() {
            names.push(pane.name.clone());
        }
    });
    if names.iter().all(Option::is_none) {
        names.clear();
    }
    names
}

/// Write the names if they changed. Don't call this while the workspace is
/// still being restored, when some named panes aren't back yet.
pub(crate) fn save(
    id: WorkspaceId,
    group: &mut SerializedPaneGroup,
    panes: &Panes,
    cx: &App,
) -> impl Future<Output = ()> + use<> {
    let names = collect(group);
    let is_changed = *panes.saved_names.borrow() != names;
    let store = KeyValueStore::global(cx);
    if is_changed {
        panes.saved_names.replace(names.clone());
    }
    async move {
        if !is_changed {
            return;
        }
        let store = store.scoped(NAMESPACE);
        let key = i64::from(id).to_string();
        if names.is_empty() {
            store.delete(key).await.log_err();
        } else if let Some(names) = serde_json::to_string(&names).log_err() {
            store.write(key, names).await.log_err();
        }
    }
}

/// Add the saved names to a group read from the database.
pub(crate) fn load(id: WorkspaceId, group: &mut SerializedPaneGroup, panes: &Panes, cx: &App) {
    let saved = KeyValueStore::global(cx)
        .scoped(NAMESPACE)
        .read(&i64::from(id).to_string())
        .log_err()
        .flatten();
    let Some(names) =
        saved.and_then(|names| serde_json::from_str::<Vec<Option<String>>>(&names).log_err())
    else {
        return;
    };
    let mut next = names.iter().cloned();
    group.for_each_pane(&mut |pane| {
        if !pane.children.is_empty() {
            pane.name = next.next().flatten();
        }
    });
    panes.saved_names.replace(names);
}
