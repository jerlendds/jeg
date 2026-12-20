use super::*;
use gpui::{
    Context, InteractiveElement, Render, StatefulInteractiveElement, TestAppContext, Window, div,
    point,
};
use serde_json::json;

#[test]
fn rejects_invalid_wire_values() {
    for value in [
        json!({"kind":"spin","seconds":0}),
        json!({"kind":"spin","seconds":1}),
        json!({"kind":"frames","frames":["a"],"ms":30}),
        json!({"kind":"frames","frames":["a","b"],"ms":15}),
        json!({"kind":"loop","property":"opacity","from":0,"to":1.1,"ms":500}),
        json!({"kind":"loop","property":"w","from":-1,"to":40,"ms":500}),
        json!({"kind":"transition","property":"top","from":0,"to":10,"ms":60001}),
        json!({"kind":"transition","property":"color","from":0,"to":10,"ms":500}),
    ] {
        let parsed = serde_json::from_value::<Motion>(value.clone());
        assert!(
            !parsed.is_ok_and(|motion| motion.validate(false).is_ok()),
            "{value}"
        );
    }
}

struct Fixture {
    visible: bool,
    generation: u64,
    clicks: usize,
}

impl Render for Fixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let range = Range {
            property: Property::W,
            from: 20.,
            to: 100.,
            ms: 1000,
        };
        let playback = Playback {
            motion: Some(&Motion::Transition(range)),
            active: self.visible && !cx.reduce_motion(),
            generation: self.generation,
            index: 0,
            key: "button",
        };
        div().size_full().child(
            playback.wrap(
                div()
                    .id("button")
                    .h(px(40.))
                    .debug_selector(|| "button".into())
                    .on_click(cx.listener(|view, _, _, _| view.clicks += 1)),
            ),
        )
    }
}

#[gpui::test]
fn layout_and_clicks_follow_playback(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (view, cx) = cx.add_window_view(|_, _| Fixture {
        visible: true,
        generation: 1,
        clicks: 0,
    });
    cx.run_until_parked();
    let target = point(px(45.), px(15.));
    assert_eq!(cx.debug_bounds("button").unwrap().size.width, px(20.));
    cx.simulate_click(target, Default::default());
    assert_eq!(cx.update(|_, cx| view.read(cx).clicks), 0);
    clock.advance_clock(Duration::from_millis(500));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("button").unwrap().size.width, px(60.));
    cx.simulate_click(target, Default::default());
    assert_eq!(cx.update(|_, cx| view.read(cx).clicks), 1);
    for (visible, reduced, width) in [(true, false, 20.), (false, false, 100.), (true, true, 100.)]
    {
        cx.update(|_, cx| {
            cx.set_reduce_motion(reduced);
            view.update(cx, |view, cx| {
                view.visible = visible;
                view.generation += 1;
                cx.notify();
            });
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("button").unwrap().size.width, px(width));
        if !visible || reduced {
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
            assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
        }
    }
}

struct LoopFixture {
    mounted: bool,
}

impl Render for LoopFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.mounted.then(|| {
            let motion = Motion::Loop(Range {
                property: Property::W,
                from: 20.,
                to: 100.,
                ms: 1000,
            });
            Playback {
                motion: Some(&motion),
                active: !cx.reduce_motion(),
                generation: 1,
                index: 0,
                key: "loop",
            }
            .wrap(div().h(px(10.)).debug_selector(|| "loop".into()))
        }))
    }
}

#[gpui::test]
fn loop_returns_to_start_and_stops_on_unmount(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (view, cx) = cx.add_window_view(|_, _| LoopFixture { mounted: true });
    cx.run_until_parked();
    for width in [100., 20.] {
        clock.advance_clock(Duration::from_millis(500));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("loop").unwrap().size.width, px(width));
    }
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.mounted = false;
            cx.notify();
        });
    });
    cx.run_until_parked();
    // Drain the last request from the mounted loop.
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);
}
