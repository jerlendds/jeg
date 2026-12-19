//! Placement is scoped to the active composition. Never serialize live views,
//! terminal buffers, focus handles, or mod props.
use super::state::Layouts;
use anyhow::{Result, ensure};
use gpui::{App, BorrowAppContext as _, Context, Window};
mod model;
use model::snap;
pub use model::{Entry, Float, Kind, Options, Placement, Stack};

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
        let entries = layouts.saved.windows.entry(layout.to_owned()).or_default();
        placement.store(entries)
    })?;
    Layouts::schedule_save(cx);
    Ok(())
}

pub fn observe_in<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
    change: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
) {
    cx.observe_global_in::<Layouts>(window, change).detach();
}
