use super::*;
use crate::{
    item::test::TestItem,
    jeg_layout::{self, Resource, apply, execute},
};
use gpui::{
    AppContext as _, BorrowAppContext as _, Focusable, Global, InteractiveElement as _,
    IntoElement, Modifiers, MouseButton, Point, Render, TestAppContext, VisualTestContext, div,
    point, px, size,
};
use serde_json::json;
use std::path::Path;

/// A focusable view that stands for a mod or a terminal.
struct Tool(FocusHandle);

impl Render for Tool {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.0)
    }
}

/// What the fixture host serves.
struct Fixture {
    tool: Entity<Tool>,
    is_reachable: bool,
    headers: HashMap<EntityId, (Option<String>, Entity<Tool>)>,
    mounted: usize,
    scroll: Option<Scroll>,
    color: Option<gpui::Hsla>,
    changes: usize,
}

impl Global for Fixture {}

fn tool(_: &Workspace, _: &mut Window, cx: &mut App) -> Option<Resource> {
    let fixture = cx.global::<Fixture>();
    let view = fixture.tool.clone();
    Some(Resource {
        view: view.clone().into(),
        exclusive: None,
        focus: Some(BlockFocus {
            handle: view.read(cx).0.clone(),
            is_reachable: fixture.is_reachable,
        }),
    })
}

fn headers(
    _: &Workspace,
    slot: Option<&jeg_layout::ModSlot>,
    panes: &[HeaderSlot],
    _: &mut Window,
    cx: &mut App,
) -> Vec<Option<AnyView>> {
    cx.update_global::<Fixture, _>(|fixture, cx| {
        fixture
            .headers
            .retain(|id, _| panes.iter().any(|pane| pane.pane == *id));
        panes
            .iter()
            .map(|pane| {
                slot?;
                let (_, view) = fixture.headers.entry(pane.pane).or_insert_with(|| {
                    fixture.mounted += 1;
                    let view = cx.new(|cx| Tool(cx.focus_handle()));
                    (pane.terminal.clone(), view)
                });
                Some(view.clone().into())
            })
            .collect()
    })
}

/// A row with a 200px tool beside the editor block.
fn show(pane: Value, root: Value, cx: &mut App) {
    let mut layout = json!({ "title": "Fixture", "root": {
        "id": "root", "type": "row", "children": [
            { "id": "tool", "type": "block", "content": { "slot": "tool" },
              "size": { "px": 200 } },
            { "id": "editor", "type": "block", "background": "#101010",
              "content": { "tab": "active", "pane": pane } }
        ]
    } });
    let Value::Object(fields) = root else {
        panic!("expected node fields");
    };
    layout["root"].as_object_mut().unwrap().extend(fields);
    apply(Path::new("layouts/fixture.json"), Some(&layout), cx).unwrap();
    execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
}

async fn open(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    crate::tests::init_test(cx);
    cx.update(|cx| {
        jeg_layout::init(None, cx);
        jeg_layout::register_slot("tool", tool, cx);
        let tool = cx.new(|cx| Tool(cx.focus_handle()));
        cx.set_global(Fixture {
            tool,
            is_reachable: true,
            headers: HashMap::new(),
            mounted: 0,
            scroll: None,
            color: None,
            changes: 0,
        });
        cx.set_global(Host {
            describe: |item, cx| Item {
                terminal: Some(item.item_id().to_string()),
                scroll: cx.global::<Fixture>().scroll,
                ..Item::default()
            },
            program_background: |_, cx| cx.global::<Fixture>().color,
            headers,
            is_watched: |_, _| true,
            changed: |cx| cx.global_mut::<Fixture>().changes += 1,
        });
        show(json!({}), json!({}), cx);
    });
    let project = project::Project::test(::fs::FakeFs::new(cx.executor()), [], cx).await;
    let (workspace, cx) = cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
    workspace.update(cx, |_, cx| jeg_layout::observe(cx, |_, cx| cx.notify()));
    cx.simulate_resize(size(px(1000.), px(800.)));
    (workspace, cx)
}

fn add_item(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<TestItem> {
    let item = cx.new(|cx| TestItem::new(cx).with_dirty(true));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(item.clone()), None, true, window, cx);
    });
    cx.run_until_parked();
    item
}

/// Split `pane` and give the new pane its own item and the keyboard.
fn split(
    workspace: &Entity<Workspace>,
    pane: &Entity<Pane>,
    direction: SplitDirection,
    cx: &mut VisualTestContext,
) -> Entity<Pane> {
    let new = workspace.update_in(cx, |workspace, window, cx| {
        workspace.split_pane(pane.clone(), direction, window, cx)
    });
    focus(&new, cx);
    add_item(workspace, cx);
    new
}

fn focus(pane: &Entity<Pane>, cx: &mut VisualTestContext) {
    pane.update_in(cx, |pane, window, cx| {
        window.focus(&pane.focus_handle(cx), cx)
    });
    cx.run_until_parked();
}

/// left | (top / bottom), with the keyboard in the last one.
fn grid(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> [Entity<Pane>; 3] {
    add_item(workspace, cx);
    let left = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());
    let top = split(workspace, &left, SplitDirection::Right, cx);
    let bottom = split(workspace, &top, SplitDirection::Down, cx);
    [left, top, bottom]
}

fn order(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<Entity<Pane>> {
    workspace.read_with(cx, |workspace, _| {
        workspace.center_panes().into_iter().cloned().collect()
    })
}

fn bounds(
    workspace: &Entity<Workspace>,
    pane: &Entity<Pane>,
    cx: &mut VisualTestContext,
) -> Bounds<Pixels> {
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        regions(workspace)
            .into_iter()
            .find(|region| region.id == *pane)
            .unwrap()
            .bounds
    })
}

fn act<R>(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    act: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
) -> R {
    let result = workspace.update_in(cx, act);
    cx.run_until_parked();
    result
}

fn focused(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Entity<Pane>> {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .center_panes()
            .into_iter()
            .find(|pane| has_keyboard(workspace, pane, window, cx))
            .cloned()
    })
}

fn read(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Value {
    workspace.update_in(cx, |workspace, window, cx| facts(workspace, window, cx))
}

fn layout(pane: Value, root: Value, cx: &mut VisualTestContext) {
    cx.update(|_, cx| show(pane, root, cx));
    cx.run_until_parked();
}

fn mouse(cx: &mut VisualTestContext, position: Point<Pixels>, button: Option<MouseButton>) {
    cx.simulate_mouse_move(position, button, Modifiers::default());
    cx.run_until_parked();
}

/// Press a pane's grip and move to a point without letting go.
fn drag(from: Bounds<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    let grip = point(from.center().x, from.top() + px(4.));
    mouse(cx, grip, None);
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::default());
    mouse(cx, grip + point(px(8.), px(8.)), Some(MouseButton::Left));
    mouse(cx, to, Some(MouseButton::Left));
}

fn release(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

#[test]
fn directions_prefer_the_nearest_edge_then_recent_focus() {
    let region = |id, x: f32, y: f32, w: f32, h: f32| Region {
        id,
        bounds: Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
    };
    let regions = [
        region("top", 100., 0., 50., 30.),
        region("bottom", 100., 30., 50., 70.),
        region("far", 150., 0., 50., 100.),
        region("above", 0., -50., 100., 50.),
    ];
    let from = region("left", 0., 0., 100., 100.).bounds;
    let right = |recent: &[&str]| {
        *policy::neighbor(from, &regions, SplitDirection::Right, |id| {
            recent.iter().position(|recent| recent == id)
        })
        .unwrap()
    };
    assert_eq!(right(&[]), "bottom");
    assert_eq!(right(&["far", "top", "bottom"]), "top");
    assert!(policy::neighbor(from, &regions, SplitDirection::Left, |_| None).is_none());

    // With equal overlap, the first in layout order.
    let halves = [
        region("second", 100., 50., 50., 50.),
        region("first", 100., 0., 50., 50.),
    ];
    let next = policy::neighbor(from, &halves, SplitDirection::Right, |_| None);
    assert_eq!(next, Some(&"first"));
}

#[test]
fn a_drop_zone_is_the_closest_edge_or_the_center() {
    let bounds = Bounds::new(point(px(10.), px(10.)), size(px(200.), px(100.)));
    let at = |x: f32, y: f32| policy::zone(bounds, point(px(x), px(y)), 0.2);
    assert_eq!(at(110., 60.), Zone::Swap);
    assert_eq!(at(15., 60.), Zone::Beside(SplitDirection::Left));
    assert_eq!(at(205., 60.), Zone::Beside(SplitDirection::Right));
    assert_eq!(at(110., 12.), Zone::Beside(SplitDirection::Up));
    assert_eq!(at(110., 105.), Zone::Beside(SplitDirection::Down));
    assert_eq!(at(20., 12.), Zone::Beside(SplitDirection::Up));
}

#[gpui::test]
async fn dragging_a_grip_keeps_items_unsaved_changes_and_focus(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let [left, top, bottom] = grid(&workspace, cx);
    let items = |cx: &mut VisualTestContext| {
        [&left, &top, &bottom].map(|pane| {
            pane.read_with(cx, |pane, cx| {
                let item = pane.active_item().unwrap();
                (item.item_id(), item.is_dirty(cx))
            })
        })
    };
    let before = items(cx);
    assert!(before.iter().all(|(_, is_dirty)| *is_dirty));
    let all = [left.clone(), top.clone(), bottom.clone()];
    assert_eq!(order(&workspace, cx), all);

    // The center swaps.
    let target = bounds(&workspace, &bottom, cx).center();
    drag(bounds(&workspace, &left, cx), target, cx);
    release(target, cx);
    assert_eq!(
        order(&workspace, cx),
        [bottom.clone(), top.clone(), left.clone()]
    );
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&bottom));

    // An edge puts the pane beside its target, here as a third column.
    let target = bounds(&workspace, &bottom, cx);
    let target = point(target.left() + px(6.), target.center().y);
    drag(bounds(&workspace, &left, cx), target, cx);
    release(target, cx);
    assert_eq!(
        order(&workspace, cx),
        [left.clone(), bottom.clone(), top.clone()]
    );
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&bottom));
    assert_eq!(items(cx), before);

    // Escape, the tool beside the editor, and the pane itself all cancel.
    let settled = order(&workspace, cx);
    let target = bounds(&workspace, &bottom, cx).center();
    drag(bounds(&workspace, &left, cx), target, cx);
    assert!(workspace.read_with(cx, |workspace, _| workspace.jeg_panes.drop.is_some()));
    cx.simulate_keystrokes("escape");
    assert!(cx.update(|_, cx| !cx.has_active_drag()));
    release(target, cx);
    assert_eq!(order(&workspace, cx), settled);
    let itself = bounds(&workspace, &left, cx).center();
    for outside in [point(px(50.), px(400.)), itself] {
        drag(bounds(&workspace, &left, cx), outside, cx);
        release(outside, cx);
        assert_eq!(order(&workspace, cx), settled);
    }
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.jeg_panes.dragging.is_none())
    });
    assert_eq!(items(cx), before);
}

#[gpui::test]
async fn grips_respect_movable_zoom_and_single_panes(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let has_grip = |pane: &Entity<Pane>, cx: &mut VisualTestContext| {
        let bounds = bounds(&workspace, pane, cx);
        mouse(cx, bounds.center(), None);
        assert!(cx.debug_bounds("jeg-pane-grip").is_none());
        mouse(
            cx,
            point(bounds.left() + px(9.), bounds.top() + px(4.)),
            None,
        );
        cx.debug_bounds("jeg-pane-grip").is_some()
    };
    add_item(&workspace, cx);
    let left = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());
    assert!(!has_grip(&left, cx));
    let right = split(&workspace, &left, SplitDirection::Right, cx);
    assert!(has_grip(&left, cx));
    assert_eq!(read(&workspace, cx)[0]["movable"], true);

    layout(json!({}), json!({ "movable": false }), cx);
    assert!(!has_grip(&left, cx));
    assert_eq!(read(&workspace, cx)[0]["movable"], false);
    // The nearest explicit value wins.
    cx.update(|_, cx| {
        let layout = json!({ "title": "Fixture", "root": {
            "id": "root", "type": "row", "movable": false, "children": [
                { "id": "editor", "type": "block", "movable": true,
                  "content": { "tab": "active" } }
            ] } });
        apply(Path::new("layouts/fixture.json"), Some(&layout), cx).unwrap();
    });
    assert!(has_grip(&left, cx));

    act(&workspace, cx, |workspace, window, cx| {
        zoom(workspace, &right, window, cx)
    })
    .unwrap();
    assert!(!has_grip(&right, cx));
    cx.update(|_, cx| execute("layout.switch", json!({ "name": "native" }), cx).unwrap());
    act(&workspace, cx, |workspace, window, cx| {
        zoom(workspace, &right, window, cx)
    })
    .unwrap();
    assert!(!has_grip(&right, cx));
}

#[gpui::test]
async fn navigation_reaches_opted_in_blocks_and_remembers_panes(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let [left, top, bottom] = grid(&workspace, cx);
    let tool = cx.update(|_, cx| {
        let tool = cx.global::<Fixture>().tool.clone();
        tool.read(cx).0.clone()
    });
    let press = |direction, cx: &mut VisualTestContext| {
        act(&workspace, cx, |workspace, window, cx| {
            go(workspace, direction, window, cx)
        })
    };
    use SplitDirection::{Down, Left, Right, Up};

    press(Up, cx).unwrap();
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&top));
    press(Left, cx).unwrap();
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&left));
    press(Right, cx).unwrap();
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&top));
    press(Down, cx).unwrap();
    press(Left, cx).unwrap();
    press(Right, cx).unwrap();
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&bottom));
    assert_eq!(press(Right, cx), Err(Refusal::Missing));

    // On to the tool and back.
    press(Left, cx).unwrap();
    press(Left, cx).unwrap();
    assert_eq!(focused(&workspace, cx), None);
    assert!(cx.update(|window, _| tool.is_focused(window)));
    press(Right, cx).unwrap();
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&left));

    // Without the opt-in it isn't reached, and commands don't start from it.
    cx.update(|_, cx| cx.global_mut::<Fixture>().is_reachable = false);
    act(&workspace, cx, |_, _, cx| cx.notify());
    assert_eq!(press(Left, cx), Err(Refusal::Missing));
    cx.update(|window, cx| window.focus(&tool, cx));
    cx.run_until_parked();
    assert_eq!(press(Right, cx), Err(Refusal::Missing));

    // Nor do native actions change the pane that was active before.
    let before = order(&workspace, cx);
    act(&workspace, cx, |workspace, window, cx| {
        assert!(block_is_focused(workspace));
        workspace.swap_pane_in_direction(Right, cx);
        workspace.move_pane_to_border(Right, cx);
        workspace.toggle_editor_zoom(&crate::ToggleEditorZoom, window, cx);
        assert!(!workspace.is_pane_maximized());
    });
    assert_eq!(order(&workspace, cx), before);
    // Native focus keys leave the block from where it is.
    act(&workspace, cx, |workspace, window, cx| {
        workspace.activate_pane_in_direction(Right, window, cx)
    });
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&left));
}

#[gpui::test]
async fn commands_swap_resize_zoom_rename_and_close(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let [left, top, bottom] = grid(&workspace, cx);
    use SplitDirection::{Down, Left, Right};

    // Geometry alone picks the target: both share half of the left pane's edge.
    act(&workspace, cx, |workspace, window, cx| {
        swap_toward(workspace, &left, Right, window, cx)
    })
    .unwrap();
    let swapped = [top.clone(), left.clone(), bottom.clone()];
    assert_eq!(order(&workspace, cx), swapped);
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&bottom));
    act(&workspace, cx, |workspace, window, cx| {
        swap(workspace, &left, &top, window, cx)
    })
    .unwrap();

    // The border moves in the given direction, on whichever side it is.
    let width = |pane: &Entity<Pane>, cx: &mut VisualTestContext| {
        bounds(&workspace, pane, cx).size.width.as_f32()
    };
    let before = width(&left, cx);
    for (pane, direction, change) in [
        (&left, Right, 40.),
        (&bottom, Right, 80.),
        (&top, Left, 40.),
    ] {
        act(&workspace, cx, |workspace, window, cx| {
            resize(workspace, pane, direction, px(40.), window, cx)
        })
        .unwrap();
        assert!((width(&left, cx) - before - change).abs() <= 1.);
    }
    let resize_down = |pane: &Entity<Pane>, cx: &mut VisualTestContext| {
        act(&workspace, cx, |workspace, window, cx| {
            resize(workspace, pane, Down, px(40.), window, cx)
        })
    };
    assert_eq!(resize_down(&left, cx), Err(Refusal::Missing));
    resize_down(&top, cx).unwrap();

    act(&workspace, cx, |workspace, window, cx| {
        rename(workspace, &top, "  build  ", window, cx)
    })
    .unwrap();
    let toggle = |pane: &Entity<Pane>, cx: &mut VisualTestContext| {
        act(&workspace, cx, |workspace, window, cx| {
            zoom(workspace, pane, window, cx)
        })
    };
    toggle(&top, cx).unwrap();
    let state = read(&workspace, cx);
    assert_eq!(state[1]["name"], "build");
    assert_eq!(state[1]["zoomed"], true);
    assert_eq!(state[1]["focused"], true);
    assert_eq!(state[0]["name"], Value::Null);
    toggle(&top, cx).unwrap();
    assert_eq!(read(&workspace, cx)[1]["zoomed"], false);
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&top));
    act(&workspace, cx, |workspace, window, cx| {
        rename(workspace, &top, "", window, cx)
    })
    .unwrap();
    assert_eq!(read(&workspace, cx)[1]["name"], Value::Null);

    // Unsaved changes are asked about, then zoom ends with the split.
    for pane in [&bottom, &left] {
        act(&workspace, cx, |workspace, window, cx| {
            close(workspace, pane, window, cx)
        })
        .unwrap();
        assert!(cx.has_pending_prompt());
        assert!(order(&workspace, cx).contains(pane));
        cx.simulate_prompt_answer("Don't Save");
        cx.run_until_parked();
        assert!(!order(&workspace, cx).contains(pane));
        if pane == &bottom {
            toggle(&top, cx).unwrap();
        }
    }
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.is_pane_maximized());
    });
    assert_eq!(toggle(&top, cx), Err(Refusal::Alone));
    let gone = act(&workspace, cx, |workspace, window, cx| {
        close(workspace, &left, window, cx)
    });
    assert_eq!(gone, Err(Refusal::Missing));
}

#[gpui::test]
async fn headers_frames_and_veils_follow_lone_split_and_zoom(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let header = json!({ "content": { "mod": "pane" }, "height": 24 });
    let frame = json!({ "gap": 8, "veil": 0.4, "header": header,
        "border": { "width": 1, "color": "#aa0000" },
        "focus": { "width": 1, "color": "#00aa00" } });
    layout(frame.clone(), json!({}), cx);
    add_item(&workspace, cx);
    let left = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());
    let count = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| workspace.jeg_panes.headers.len())
    };
    // Lines by color, and veils, painted in the last frame.
    let painted = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            use theme::ActiveTheme as _;
            let veil: gpui::Background = cx.theme().colors().editor_background.alpha(0.4).into();
            let quads = window.painted_quads();
            let lines = |color: u32| {
                // GPUI fills a square border's sides as strips of one quad.
                let color: gpui::Background = gpui::rgb(color).into();
                let mut frames: Vec<_> = quads
                    .iter()
                    .filter(|quad| quad.background == color)
                    .map(|quad| quad.bounds)
                    .collect();
                frames.dedup();
                frames.len()
            };
            let veils = quads.iter().filter(|quad| quad.background == veil).count();
            (lines(0xaa0000), lines(0x00aa00), veils)
        })
    };

    // Alone: bare, with its native tabs.
    assert_eq!((count(cx), painted(cx)), (0, (0, 0, 0)));
    assert!(!tab_bar_is_hidden(&workspace, &left, cx));

    let right = split(&workspace, &left, SplitDirection::Right, cx);
    assert_eq!((count(cx), painted(cx)), (2, (1, 1, 1)));
    assert!(tab_bar_is_hidden(&workspace, &left, cx));
    let mounted = cx.update(|_, cx| cx.global::<Fixture>().mounted);
    assert_eq!(mounted, 2);

    // Another item in the same pane keeps the header's copy.
    add_item(&workspace, cx);
    let toggle = |cx: &mut VisualTestContext| {
        act(&workspace, cx, |workspace, window, cx| {
            zoom(workspace, &right, window, cx)
        })
        .unwrap()
    };
    toggle(cx);
    assert_eq!((count(cx), painted(cx)), (1, (0, 1, 0)));
    let mut plain = frame.clone();
    plain["focus_lone"] = json!(false);
    layout(plain, json!({}), cx);
    assert_eq!(painted(cx), (1, 0, 0));
    layout(frame.clone(), json!({}), cx);
    toggle(cx);
    assert_eq!((count(cx), painted(cx)), (2, (1, 1, 1)));
    assert_eq!(cx.update(|_, cx| cx.global::<Fixture>().mounted), mounted);

    // The keyboard in a block or dialog doesn't move the veil.
    let tool = cx.update(|_, cx| cx.global::<Fixture>().tool.clone());
    tool.update_in(cx, |tool, window, cx| window.focus(&tool.0, cx));
    assert_eq!(painted(cx), (2, 0, 1));

    // A press on a header gives its pane the keyboard.
    let area = bounds(&workspace, &left, cx);
    let row = point(area.left() + px(20.), area.top() + px(20.));
    cx.simulate_click(row, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(focused(&workspace, cx).as_ref(), Some(&left));

    let mut lone = frame;
    lone["lone"] = json!(true);
    layout(lone, json!({}), cx);
    act(&workspace, cx, |workspace, window, cx| {
        workspace.join_all_panes(window, cx)
    });
    assert_eq!((count(cx), painted(cx)), (1, (0, 1, 0)));
}

fn tab_bar_is_hidden(
    workspace: &Entity<Workspace>,
    pane: &Entity<Pane>,
    cx: &mut VisualTestContext,
) -> bool {
    workspace.read_with(cx, |workspace, _| {
        workspace.jeg_panes.tab_bar(pane.entity_id()).hidden
    })
}

/// An item that reports its height.
struct Measured(FocusHandle, Rc<Cell<Pixels>>);

impl gpui::EventEmitter<()> for Measured {}
impl Focusable for Measured {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}
impl crate::Item for Measured {
    type Event = ();
    fn tab_content_text(&self, _: usize, _: &App) -> SharedString {
        "measured".into()
    }
}
impl Render for Measured {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::ParentElement as _;
        let height = self.1.clone();
        div().size_full().track_focus(&self.0).child(
            canvas(
                move |bounds, _, _| height.set(bounds.size.height),
                |_, _, _, _| {},
            )
            .size_full(),
        )
    }
}

#[gpui::test]
async fn hover_headers_never_resize_the_content(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let height = Rc::new(Cell::new(px(0.)));
    let item = cx.new(|cx| Measured(cx.focus_handle(), height.clone()));
    act(&workspace, cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx)
    });
    let pane = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());
    let mod_header = |reveal: &str, position: &str| {
        json!({ "lone": true, "header": { "content": { "mod": "pane" }, "height": 24,
            "reveal": reveal, "position": position } })
    };
    let native = |header: Value| json!({ "lone": true, "header": header });
    let full = {
        layout(native(json!({ "hidden": true })), json!({}), cx);
        height.get()
    };
    layout(mod_header("always", "bottom"), json!({}), cx);
    assert_eq!(height.get(), full - px(24.));

    for look in [
        mod_header("hover", "top"),
        mod_header("hover", "bottom"),
        native(json!({ "reveal": "hover" })),
        native(json!({ "reveal": "hover", "position": "bottom" })),
    ] {
        layout(look, json!({}), cx);
        let inside = bounds(&workspace, &pane, cx).center();
        for position in [point(px(5.), px(400.)), inside, point(px(5.), px(400.))] {
            mouse(cx, position, None);
            assert_eq!(height.get(), full);
        }
    }
}

#[gpui::test]
async fn pane_corners_need_a_known_square_backdrop(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    add_item(&workspace, cx);
    let corners = json!({ "radii": [11, 11, 11, 11], "outside": "#101010" });
    let has_cut = |pane: Value, root: Value, cx: &mut VisualTestContext| {
        let mut look = json!({ "gap": 6, "corners": corners });
        let Value::Object(pane) = pane else {
            unreachable!()
        };
        look.as_object_mut().unwrap().extend(pane);
        layout(look, root, cx);
        workspace.read_with(cx, |workspace, _| {
            let style = workspace.jeg_panes.style.as_ref().unwrap();
            style.cut.is_some()
        })
    };
    let line = |color: &str| json!({ "width": 1, "color": color });
    for pane in [
        json!({}),
        json!({ "border": line("#ffffff"), "focus": line("#00ff00") }),
        json!({ "border": line("#ffffff80"), "background": "#202020" }),
    ] {
        assert!(has_cut(pane.clone(), json!({}), cx), "{pane}");
    }
    for pane in [
        json!({ "radius": 6 }),
        json!({ "border": line("#ffffff80") }),
        json!({ "corners": { "radii": [9, 9, 9, 9], "outside": "#111111" } }),
        json!({ "corners": { "radii": [9, 9, 9, 9], "outside": "#10101080" } }),
        json!({ "corners": { "radii": [0, 0, 0, 0], "outside": "#101010" } }),
    ] {
        assert!(!has_cut(pane.clone(), json!({}), cx), "{pane}");
    }
    for root in [json!({ "radius": 8 }), json!({ "corners": corners })] {
        assert!(!has_cut(json!({}), root.clone(), cx), "{root}");
    }
}

#[gpui::test]
async fn facts_are_live_but_only_transitions_refresh_mods(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let header = json!({ "content": { "mod": "pane" }, "program_background": true });
    layout(json!({ "header": header, "veil": 0.5 }), json!({}), cx);
    let [left, ..] = grid(&workspace, cx);
    let changes = |scroll: Option<Scroll>, cx: &mut VisualTestContext| {
        let before = cx.update(|_, cx| {
            let fixture = cx.global_mut::<Fixture>();
            fixture.scroll = scroll;
            fixture.changes
        });
        // Output redraws the terminal, which redraws the views around it.
        act(&workspace, cx, |_, _, cx| cx.notify());
        cx.update(|_, cx| cx.global::<Fixture>().changes - before)
    };
    let at = |total, from_bottom| {
        Some(Scroll {
            total,
            offset: total - 50 - from_bottom,
            len: 50,
            from_bottom,
        })
    };
    assert_eq!(changes(at(100, 0), cx), 1);
    assert_eq!(changes(at(101, 0), cx), 0);
    assert_eq!(read(&workspace, cx)[0]["scroll"]["total"], 101);
    let published = workspace.read_with(cx, |workspace, _| snapshot(workspace));
    assert_eq!(published[0]["scroll"]["total"], 101);
    assert_eq!(changes(at(101, 5), cx), 1);
    assert_eq!(changes(at(140, 44), cx), 0);
    assert_eq!(changes(None, cx), 1);
    assert_eq!(read(&workspace, cx)[0]["scroll"], Value::Null);

    cx.update(|_, cx| cx.global_mut::<Fixture>().color = Some(gpui::rgb(0x336699).into()));
    act(&workspace, cx, |_, _, cx| cx.notify());
    let state = read(&workspace, cx);
    assert_eq!(state[2]["program_background"], "#336699");
    let veiled = state[0]["program_background"].as_str().unwrap();
    assert!(veiled.starts_with('#') && veiled != "#336699");
    assert_eq!(state[0]["pane"], left.entity_id().to_string());
    assert!(state[0]["terminal"].is_string());
    layout(
        json!({ "header": { "content": { "mod": "pane" } } }),
        json!({}),
        cx,
    );
    assert_eq!(read(&workspace, cx)[2]["program_background"], Value::Null);
}

#[gpui::test]
async fn names_come_back_with_their_panes(cx: &mut TestAppContext) {
    use crate::persistence::model::{SerializedItem, SerializedPane, SerializedPaneGroup};
    let (workspace, cx) = open(cx).await;
    let [left, top, bottom] = grid(&workspace, cx);
    // The middle pane has nothing that can be saved.
    let group = || {
        let pane = |items| SerializedPaneGroup::Pane(SerializedPane::new(items, false, 0));
        SerializedPaneGroup::Group {
            axis: crate::persistence::SerializedAxis(gpui::Axis::Horizontal),
            flexes: None,
            children: vec![
                pane(vec![SerializedItem::default()]),
                pane(vec![]),
                pane(vec![SerializedItem::default()]),
            ],
        }
    };
    let id = crate::WorkspaceId::from_i64(8_000_008);
    let save = workspace.update(cx, |workspace, cx| {
        let panes = &mut workspace.jeg_panes;
        panes.set_name(top.entity_id(), "gone");
        panes.set_name(bottom.entity_id(), "server");
        let mut saved = group();
        label(&mut saved, &workspace.center, &workspace.jeg_panes);
        save(id, &mut saved, &workspace.jeg_panes, cx)
    });
    save.await;
    let names = |cx: &mut VisualTestContext| {
        workspace.update(cx, |_, cx| {
            let mut loaded = group();
            load(id, &mut loaded, &Panes::default(), cx);
            let mut names = Vec::new();
            loaded.for_each_pane(&mut |pane| names.push(pane.name.clone()));
            names
        })
    };
    assert_eq!(names(cx), [None, None, Some("server".into())]);
    let clear = workspace.update(cx, |workspace, cx| {
        workspace.jeg_panes.set_name(bottom.entity_id(), " ");
        let mut saved = group();
        label(&mut saved, &workspace.center, &workspace.jeg_panes);
        super::save(id, &mut saved, &workspace.jeg_panes, cx)
    });
    clear.await;
    assert_eq!(names(cx), [None, None, None]);
    assert_eq!(order(&workspace, cx)[0], left);
}

#[gpui::test]
async fn layout_round_trip_keeps_dirty_items_and_terminal_ids(cx: &mut TestAppContext) {
    let (workspace, cx) = open(cx).await;
    let panes = grid(&workspace, cx);
    let identities = |cx: &mut VisualTestContext| {
        let facts = read(&workspace, cx);
        panes.each_ref().map(|pane| {
            pane.read_with(cx, |pane, cx| {
                let item = pane.active_item().unwrap();
                assert!(item.is_dirty(cx));
                let id = item.item_id().to_string();
                assert!(
                    facts
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|fact| fact["terminal"] == id)
                );
                id
            })
        })
    };
    let before = identities(cx);
    cx.update(|_, cx| {
        let tree = json!({"id":"root","type":"row","gap":8,
            "divider":{"width":1,"color":"border","hover":"accent"},
            "children":[
                {"id":"tool","type":"block","content":{"slot":"tool"}},
                {"id":"main","type":"block","content":{"tab":"active","pane":{"gap":6}},
                 "floating":[{"id":"board","content":{"mod":"board"},"edge":"left","align":"center","peek":52}]}
            ]});
        apply(Path::new("layouts/portable.json"), Some(&tree), cx).unwrap();
        execute("layout.switch", json!({"name":"portable"}), cx).unwrap();
        execute("layout.resize", json!({"id":"main","weight":3}), cx).unwrap();
    });
    let first = bounds(&workspace, &panes[0], cx);
    assert!((first.left().as_f32() - 257.).abs() < 2.);
    assert!(workspace.read_with(cx, |workspace, _| workspace.jeg_panes.has_gap()));
    for name in ["fixture", "native", "portable"] {
        cx.update(|_, cx| {
            execute("layout.switch", json!({"name":name}), cx).unwrap();
        });
        cx.run_until_parked();
        assert_eq!(order(&workspace, cx), panes);
        assert_eq!(identities(cx), before);
    }
    assert_eq!(bounds(&workspace, &panes[0], cx), first);
}
