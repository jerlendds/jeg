//! Placement is scoped to the active composition. Never serialize live views,
//! terminal buffers or focus handles.
use super::state::Layouts;
use anyhow::{Result, ensure};
use gpui::{App, BorrowAppContext as _, Context, Window};
mod model;
use model::snap;
pub use model::{Entry, Float, Frame, Kind, Options, Placement, Stack};

mod blocks;
pub(super) use blocks::Scene;

pub fn scope(cx: &App) -> Option<String> {
    let layouts = cx.try_global::<Layouts>()?;
    layouts
        .saved
        .active
        .clone()
        .filter(|name| layouts.entries.contains_key(name))
}

pub fn placements(cx: &App) -> &[Placement] {
    scope(cx)
        .and_then(|name| cx.global::<Layouts>().saved.windows.get(&name))
        .map_or(&[], Vec::as_slice)
}

pub fn remember(layout: &str, placement: Placement, cx: &mut App) -> Result<()> {
    ensure!(scope(cx).as_deref() == Some(layout), "inactive layout");
    cx.update_global::<Layouts, _>(|layouts, _| {
        let mut next = layouts.saved.clone();
        placement.store(next.windows.entry(layout.to_owned()).or_default())?;
        layouts.persist(&next)?;
        layouts.saved = next;
        Ok(())
    })
}

/// Dragging changes only the position. Coalesce disk writes without deferring
/// the decision to keep or explicitly close a window.
pub fn moved(layout: &str, owner: &str, key: &str, point: [f32; 2], cx: &mut App) {
    if scope(cx).as_deref() != Some(layout) {
        return;
    }
    cx.update_global::<Layouts, _>(|layouts, _| {
        if let Some(record) = layouts.saved.windows.get_mut(layout).and_then(|records| {
            records
                .iter_mut()
                .find(|r| r.owner == owner && r.key == key)
        }) {
            record.position = Some(point);
        }
    });
    Layouts::schedule_save(cx);
}

pub fn observe_in<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
    change: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
) {
    cx.observe_global_in::<Layouts>(window, change).detach();
}

/// Generate IDs for anonymous blocks before running the workspace tree checks.
pub fn embedded(root: &serde_json::Value) -> Result<super::Node> {
    fn normalize(value: &mut serde_json::Value, index: &mut usize, depth: usize) -> Result<()> {
        ensure!(depth <= 12 && *index < 128, "window layout too large");
        *index += 1;
        let node = value
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("expected block"))?;
        node.entry("id")
            .or_insert_with(|| format!("window-{}", index).into());
        if let Some(children) = node.get_mut("children").and_then(|v| v.as_array_mut()) {
            for child in children {
                normalize(child, index, depth + 1)?;
            }
        }
        Ok(())
    }
    fn supported(node: &super::Node) -> bool {
        use super::{Content, schema::Kind};
        node.overlays.is_empty()
            && node.traffic_lights.is_none()
            && !node.window_blur
            && node.kind != Kind::Stack
            && !node.dividers
            && node.divider.is_none()
            && !node.resizable.unwrap_or(false)
            && !node.window_drag
            && node.floating.is_none()
            && node.titlebar.is_none()
            && matches!(
                node.content,
                None | Some(Content::Mod(_) | Content::Terminal { .. })
            )
            && node.children.iter().all(supported)
    }
    let mut root = root.clone();
    normalize(&mut root, &mut 0, 0)?;
    let root: super::Node = serde_json::from_value(root)?;
    root.validate(0, &mut Default::default(), &mut 0)?;
    ensure!(
        supported(&root),
        "expected rows, columns, mod or terminal blocks"
    );
    Ok(root)
}
pub use super::render::render_window;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jeg_layout::{files::Files, state::Saved};
    use serde_json::json;

    #[test]
    fn restart_restores_only_kept_content_in_its_layout() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut state = Saved::default();
        let mut options: Options = serde_json::from_value(json!({
            "kind":"window", "key":"shell", "keep":true,
            "layout":{"type":"block","content":{"terminal":"t7"}}
        }))?;
        for (name, keep) in [("one", true), ("two", false)] {
            options.reopen = keep;
            let entries = state.windows.entry(name.into()).or_default();
            for x in [12., 42.] {
                Placement::window("owner".into(), &options, &json!(null), Some([x, 50.]))
                    .unwrap()
                    .store(entries)?;
            }
        }
        Files::new(dir.path().to_owned()).save_state(&state)?;
        let saved = Files::new(dir.path().to_owned()).load_state()?;
        assert_eq!(saved.windows["one"].len(), 1);
        let record = &saved.windows["one"][0];
        assert_eq!(record.position, Some([42., 50.]));
        assert_eq!(record.restore().unwrap().0.layout, options.layout);
        assert!(saved.windows["two"][0].restore().is_none());
        Ok(())
    }
}
