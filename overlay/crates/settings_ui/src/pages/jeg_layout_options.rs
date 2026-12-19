use gpui::{ElementId, prelude::*};
use ui::{Switch, ToggleState, Tooltip, prelude::*};
use workspace::jeg_layout::options::{self, CardOption, Position};

/// The active layout's options, in declaration order.
pub(crate) fn render_layout_options_card(cx: &App) -> AnyElement {
    let muted = |text: String| Label::new(text).size(LabelSize::Small).color(Color::Muted);
    let Some(card) = options::card(cx) else {
        return muted(
            "The native workspace is active. Choose a layout with \"Layout:\" in the command palette to see its options."
                .into(),
        )
        .into_any_element();
    };
    let colors = cx.theme().colors();
    v_flex()
        .w_full()
        .p_4()
        .gap_4()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface_background.opacity(0.3))
        .child(Label::new(card.title))
        .when(card.options.is_empty(), |this| {
            this.child(muted("This layout has no options.".into()))
        })
        .children(
            card.options
                .into_iter()
                .map(|option| render_option(&card.layout, option)),
        )
        .children(card.problems.into_iter().map(warning))
        .into_any_element()
}

fn warning(text: String) -> impl IntoElement {
    h_flex()
        .gap_1p5()
        .child(
            Icon::new(IconName::Warning)
                .size(IconSize::Small)
                .color(Color::Warning),
        )
        .child(Label::new(text).size(LabelSize::Small).color(Color::Muted))
}

fn needs(position: &Position) -> Option<String> {
    (!position.missing_mods.is_empty()).then(|| {
        format!(
            "{} needs missing mod: {}",
            position.label,
            position.missing_mods.join(", ")
        )
    })
}

fn render_option(layout: &str, option: CardOption) -> impl IntoElement {
    let id = SharedString::from(format!("layout-option-{layout}-{}", option.id));
    let unavailable: Vec<_> = option
        .positions
        .iter()
        // The fallback message already covers the saved choice.
        .filter(|_| option.fallback.is_none())
        .filter_map(needs)
        .collect();
    let description = option.description.clone().unwrap_or_default();
    let control = if option.is_switch {
        render_switch(&id, layout, &option)
    } else {
        render_choices(&id, layout, &option)
    };
    v_flex()
        .id(id)
        .w_full()
        .gap_1()
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_4()
                .justify_between()
                .flex_wrap()
                .child(v_flex().min_w_0().child(Label::new(option.label)).when(
                    !description.is_empty(),
                    |this| {
                        this.child(
                            Label::new(description)
                                .size(LabelSize::Small)
                                .color(Color::Muted),
                        )
                    },
                ))
                .child(control),
        )
        .children(option.fallback.into_iter().chain(unavailable).map(warning))
}

fn render_switch(id: &SharedString, layout: &str, option: &CardOption) -> AnyElement {
    let on = option
        .positions
        .iter()
        .any(|position| position.applied && position.value == true);
    let other_unavailable = option
        .positions
        .iter()
        .any(|position| !position.applied && !position.missing_mods.is_empty());
    let (layout, option_id) = (layout.to_owned(), option.id.clone());
    Switch::new(
        (ElementId::from(id.clone()), "switch"),
        ToggleState::from(on),
    )
    .tab_index(0_isize)
    .aria_label(option.label.clone())
    .when_some(option.description.clone(), |this, description| {
        this.aria_description(description)
    })
    .disabled(other_unavailable)
    .on_click(move |state, _, cx| {
        let on = *state == ToggleState::Selected;
        options::choose(&layout, &option_id, on.into(), cx);
    })
    .into_any_element()
}

fn render_choices(id: &SharedString, layout: &str, option: &CardOption) -> AnyElement {
    h_flex()
        .gap_1()
        .flex_wrap()
        .children(
            option
                .positions
                .iter()
                .enumerate()
                .map(|(index, position)| {
                    let (layout, option_id) = (layout.to_owned(), option.id.clone());
                    let value = position.value.clone();
                    let selector = format!("{id}-{index}");
                    div().debug_selector(move || selector).child(
                        Button::new(
                            (ElementId::from(id.clone()), index.to_string()),
                            position.label.clone(),
                        )
                        .style(ButtonStyle::Outlined)
                        .tab_index(0_isize)
                        .aria_label(format!("{}: {}", option.label, position.label))
                        .toggle_state(position.applied)
                        .selected_style(ButtonStyle::Tinted(ui::TintColor::Accent))
                        .disabled(!position.missing_mods.is_empty())
                        .when_some(needs(position), |this, needs| {
                            this.tooltip(Tooltip::text(needs))
                        })
                        .on_click(move |_, _, cx| {
                            options::choose(&layout, &option_id, value.clone(), cx);
                        }),
                    )
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext};
    use serde_json::json;
    use std::path::Path;
    use workspace::jeg_layout;

    struct Card;

    impl Render for Card {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(render_layout_options_card(cx))
        }
    }

    #[gpui::test]
    fn clicking_a_choice_applies_it_unless_its_mod_is_missing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            settings::init(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            jeg_layout::init(None, cx);
            let layout = json!({
                "title": "Fixture",
                "options": { "detail": {
                    "kind": "choice", "label": "Details", "default": "a",
                    "choices": [
                        { "value": "a", "label": "Short" },
                        { "value": "b", "label": "Wide" },
                        { "value": "c", "label": "Full" }
                    ],
                    "set": { "c": { "meter": { "hidden": false } } }
                } },
                "root": { "id": "root", "type": "row", "children": [
                    { "id": "editor", "type": "block", "content": { "tab": "active" } },
                    { "id": "meter", "type": "block", "content": { "mod": "meter" }, "hidden": true }
                ] }
            });
            jeg_layout::apply(Path::new("layouts/fixture.json"), Some(&layout), cx).unwrap();
            jeg_layout::execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
            options::set_available_mods(Default::default(), cx);
        });
        let (_, cx) = cx.add_window_view(|_, cx| {
            jeg_layout::observe(cx, |_, cx| cx.notify());
            Card
        });
        for (selector, expected) in [
            ("layout-option-fixture-detail-1", "b"),
            ("layout-option-fixture-detail-2", "b"),
            ("layout-option-fixture-detail-0", "a"),
        ] {
            let bounds = cx.debug_bounds(selector).unwrap();
            cx.simulate_click(bounds.center(), Modifiers::none());
            cx.run_until_parked();
            assert_eq!(cx.update(|_, cx| options::values(cx))["detail"], expected);
        }
    }
}
