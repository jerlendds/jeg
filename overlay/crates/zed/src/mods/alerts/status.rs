use super::Alerts;
use gpui::{App, Context, EntityId, Window};
use ui::{Label, prelude::*};
use workspace::{HideStatusItem, ItemHandle, StatusItemView};

pub(super) struct Badge(pub(super) EntityId);
impl StatusItemView for Badge {
    fn set_active_pane_item(
        &mut self,
        _: Option<&dyn ItemHandle>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }
    fn hide_setting(&self, _: &App) -> Option<HideStatusItem> {
        None
    }
}
impl Render for Badge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = cx.try_global::<Alerts>().map_or(0, |alerts| {
            alerts
                .0
                .iter()
                .filter(|((owner, _), state)| *owner == self.0 && state.badge)
                .count()
        });
        if count == 0 {
            return gpui::Empty.into_any_element();
        }
        Label::new(format!("Mod alerts · {count}")).into_any_element()
    }
}
