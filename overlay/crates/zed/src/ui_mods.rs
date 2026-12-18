#[path = "ui_mods/catalog.rs"]
mod catalog;
#[path = "ui_mods/config.rs"]
mod config;
#[path = "ui_mods/errors.rs"]
mod errors;
#[path = "ui_mods/recovery.rs"]
mod recovery;
#[path = "ui_mods/reload.rs"]
mod reload;
#[path = "ui_mods/runtime.rs"]
mod runtime;
#[path = "ui_mods/watch.rs"]
mod watch;

use anyhow::{Context as _, Result, bail, ensure};
use catalog::{Definition, Permission, Surface};
use command_palette_hooks::CommandPaletteContributions;
use gpui::{
    Action, AnyElement, AnyWindowHandle, App, AppContext as _, Context, DismissEvent,
    DragMoveEvent, Entity, EntityId, EventEmitter, FocusHandle, Focusable, Global, IntoElement,
    Pixels, Point, SharedString, Subscription, Task, WeakEntity,
};
use project::Project;
use reload::Registry;
use runtime::{Mode, Node, Queue, Request, Script};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::{Cell, OnceCell};
use std::path::Path;
use std::sync::Arc;
use ui::{Button, ButtonStyle, IconName, Label, prelude::*, v_flex};
use workspace::{
    ModalView, SplitDirection, Toast, Workspace,
    dock::{DockPosition, Panel, PanelEvent},
    item::Item,
    notifications::NotificationId,
};

const MAX_VIEWS: usize = 12;

gpui::actions!(
    ui_mods,
    [
        /// Opens or closes Jeg's native UI extensions panel.
        Toggle,
        /// Rereads native UI mods and replaces their runtimes in place.
        Reload,
    ]
);

#[derive(Action, Clone, Debug, PartialEq)]
#[action(namespace = ui_mods, no_json, no_register)]
struct OpenContribution {
    id: String,
    surface: Surface,
    generation: u64,
}

struct Mods(Entity<Registry>);
impl Global for Mods {}

pub(super) fn enable_config_status(cx: &mut App) {
    if cx.try_global::<errors::Status>().is_none() {
        cx.set_global(errors::Status::default());
    }
}

pub(super) fn config_error(path: &Path, error: Option<String>, cx: &mut App) {
    errors::set(path, error, cx);
}

pub fn init(fs: Arc<dyn fs::Fs>, cx: &mut App) {
    let registry = reload::start(fs, cx);
    cx.set_global(Mods(registry.clone()));

    CommandPaletteContributions::set(cx, move |cx| {
        let registry = registry.read(cx);
        registry
            .mods
            .values()
            .filter(|definition| definition.source.is_some())
            .flat_map(|definition| {
                definition.manifest.commands.iter().map(|command| {
                    let action = OpenContribution {
                        id: definition.id.clone(),
                        surface: command.surface,
                        generation: registry.generation,
                    };
                    (
                        format!("UI Mods: {}", command.title).into(),
                        action.boxed_clone(),
                    )
                })
            })
            .collect()
    });
}

pub fn register(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let registry = cx.global::<Mods>().0.clone();
    let weak_workspace = cx.entity().downgrade();
    let panel = cx.new(|cx| ModsPanel::new(weak_workspace, registry, cx));
    workspace.add_panel(panel, window, cx);
    workspace.register_action(|workspace, _: &Toggle, window, cx| {
        workspace.toggle_panel_focus::<ModsPanel>(window, cx);
    });
    workspace.register_action(|_, _: &Reload, _, cx| {
        let registry = cx.global::<Mods>().0.clone();
        registry.read(cx).reload();
    });
    workspace.register_action(|_, action: &OpenContribution, window, cx| {
        let action = action.clone();
        cx.defer_in(window, move |workspace, window, cx| {
            let initial_props = if action.surface == Surface::Split {
                json!({ "inSplit": true })
            } else {
                Value::Null
            };
            if let Err(error) = open_view(
                action,
                initial_props,
                SplitDirection::Right,
                workspace,
                window,
                cx,
            ) {
                show_error(workspace, error, cx);
            }
        });
    });
}

fn open_view(
    action: OpenContribution,
    props: Value,
    direction: SplitDirection,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<()> {
    let registry = cx.global::<Mods>().0.clone();
    let definition = {
        let registry = registry.read(cx);
        ensure!(
            action.generation == registry.generation,
            "Mod list changed; choose the command again"
        );
        registry
            .mods
            .get(&action.id)
            .cloned()
            .context("UI mod is unavailable")?
    };
    ensure!(definition.source.is_some(), "UI mod is not approved");
    ensure!(
        definition.still_authorized(paths::config_dir()),
        "UI mod is no longer approved or installed"
    );
    let project = workspace.project().downgrade();
    let owner = cx.entity().downgrade();
    let window_handle = window.window_handle();

    let panel = if action.surface == Surface::Dock {
        Some(
            workspace
                .panel::<ModsPanel>(cx)
                .context("UI Mods panel not available")?,
        )
    } else {
        None
    };

    // Reopening or replacing the dock selection frees that instance's slot.
    if let Some(panel) = &panel {
        panel.update(cx, |panel, cx| {
            panel.selected = None;
            cx.notify();
        });
    }

    let view = registry.update(cx, |registry, cx| {
        registry.views.retain(|view| view.upgrade().is_some());
        ensure!(
            registry.views.len() < MAX_VIEWS,
            "Close a UI mod view before opening another"
        );
        let view = cx.new(|cx| {
            ModView::new(
                definition,
                props,
                owner,
                project,
                action.surface,
                window_handle,
                cx,
            )
        });
        registry.views.push(view.downgrade());
        Ok::<_, anyhow::Error>(view)
    })?;

    match action.surface {
        Surface::Dock => {
            if let Some(panel) = panel {
                panel.update(cx, |panel, cx| {
                    panel.selected = Some(view);
                    cx.notify();
                });
                workspace.focus_panel::<ModsPanel>(window, cx);
            }
        }
        Surface::Tab => {
            ensure!(
                workspace.add_item_to_center(Box::new(view), window, cx),
                "No center pane is available"
            );
        }
        Surface::Split => workspace.split_item(direction, Box::new(view), window, cx),
        Surface::Modal => {
            if workspace.active_modal::<ModModal>(cx).is_some() {
                ensure!(
                    workspace.hide_modal(window, cx),
                    "Could not close the active modal"
                );
            }
            workspace.toggle_modal(window, cx, |_, cx| ModModal {
                view,
                focus: cx.focus_handle(),
            });
        }
        Surface::Overlay => {
            let previous_focus = window.focused(cx);
            let overlay = cx.new(|cx| FloatingMod::new(view, previous_focus, cx));
            let focus = overlay.focus_handle(cx);
            workspace.add_floating_view(overlay.into(), cx);
            window.focus(&focus, cx);
        }
    }

    Ok(())
}

fn show_error(workspace: &mut Workspace, error: anyhow::Error, cx: &mut Context<Workspace>) {
    workspace.show_toast(
        Toast::new(NotificationId::unique::<Mods>(), format!("{error:#}")).autohide(),
        cx,
    );
}

struct ModsPanel {
    focus: FocusHandle,
    workspace: WeakEntity<Workspace>,
    registry: Entity<Registry>,
    selected: Option<Entity<ModView>>,
    _catalog: Subscription,
}

impl ModsPanel {
    fn new(
        workspace: WeakEntity<Workspace>,
        registry: Entity<Registry>,
        cx: &mut Context<Self>,
    ) -> Self {
        let catalog = cx.observe(&registry, |_, _, cx| cx.notify());
        Self {
            focus: cx.focus_handle(),
            workspace,
            registry,
            selected: None,
            _catalog: catalog,
        }
    }
}

impl Focusable for ModsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<PanelEvent> for ModsPanel {}

impl Panel for ModsPanel {
    fn persistent_name() -> &'static str {
        "UI Mods"
    }
    fn panel_key() -> &'static str {
        "jeg_ui_mods"
    }

    fn position(&self, _: &Window, _: &App) -> DockPosition {
        DockPosition::Right
    }
    fn position_is_valid(&self, position: DockPosition) -> bool {
        position == DockPosition::Right
    }
    fn set_position(&mut self, _: DockPosition, _: &mut Window, _: &mut Context<Self>) {}
    fn default_size(&self, _: &Window, _: &App) -> gpui::Pixels {
        gpui::px(320.)
    }

    fn icon(&self, _: &Window, _: &App) -> Option<IconName> {
        Some(IconName::ZedSrcExtension)
    }
    fn icon_tooltip(&self, _: &Window, _: &App) -> Option<&'static str> {
        Some("UI Mods")
    }
    fn toggle_action(&self) -> Box<dyn Action> {
        Toggle.boxed_clone()
    }
    fn activation_priority(&self) -> u32 {
        0
    }
}

impl Render for ModsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let registry = self.registry.read(cx);
        let mut content = v_flex()
            .size_full()
            .track_focus(&self.focus)
            .id("jeg-ui-mods")
            .overflow_y_scroll()
            .gap_2()
            .p_3()
            .child(Label::new("UI Mods"))
            .child(
                Button::new("reload-ui-mods", "Reload Mods").on_click(|_, _, cx| {
                    let registry = cx.global::<Mods>().0.clone();
                    registry.read(cx).reload();
                }),
            );
        if registry.generation == 0 {
            return content.child(Label::new("Loading mods…"));
        }

        if let Some(status) = cx.try_global::<errors::Status>() {
            for (path, error) in &status.0 {
                content = content.child(
                    Label::new(format!("{}: {error}", path.display())).color(ui::Color::Error),
                );
            }
        }

        if let Some(view) = &self.selected {
            return content
                .child(
                    Button::new("back-to-mods", "All Mods").on_click(cx.listener(
                        |panel, _, _, cx| {
                            panel.selected = None;
                            cx.notify();
                        },
                    )),
                )
                .child(view.clone());
        }

        for definition in registry.mods.values() {
            let id = SharedString::from(definition.id.clone());
            let action = OpenContribution {
                id: definition.id.clone(),
                surface: Surface::Dock,
                generation: registry.generation,
            };
            let workspace = self.workspace.clone();
            content = content.child(
                v_flex()
                    .gap_1()
                    .child(
                        Button::new(id, definition.manifest.name.clone())
                            .style(ButtonStyle::Outlined)
                            .disabled(definition.source.is_none())
                            .on_click(move |_, window, cx| {
                                if let Some(workspace) = workspace.upgrade() {
                                    workspace.update(cx, |workspace, cx| {
                                        if let Err(error) = open_view(
                                            action.clone(),
                                            Value::Null,
                                            SplitDirection::Right,
                                            workspace,
                                            window,
                                            cx,
                                        ) {
                                            show_error(workspace, error, cx);
                                        }
                                    });
                                }
                            }),
                    )
                    .when(!definition.manifest.description.is_empty(), |row| {
                        row.child(Label::new(definition.manifest.description.clone()))
                    })
                    .when(definition.source.is_none(), |row| {
                        row.child(
                            Label::new("Not approved in ui-mod-permissions.json")
                                .color(ui::Color::Muted),
                        )
                    }),
            );
        }
        content
    }
}

struct ModView {
    focus: FocusHandle,
    definition: Arc<Definition>,
    workspace: WeakEntity<Workspace>,
    project: WeakEntity<Project>,
    props: Value,
    surface: Surface,
    window: AnyWindowHandle,
    visible: bool,
    jobs: Queue<Task<()>>,
    runtime_generation: u64,
    active_drag: bool,
    snapshot_generation: u64,
    script: Option<Script>,
    tree: Option<Node>,
    dirty: bool,
    error: Option<String>,
    _project_subscription: Option<Subscription>,
    _release: Subscription,
    _quit: Subscription,
}

struct ModDrag {
    owner: EntityId,
    pointer_start: Cell<Option<Point<Pixels>>>,
    pane_origin: OnceCell<Point<Pixels>>,
}

impl ModDrag {
    fn new(owner: EntityId) -> Self {
        Self {
            owner,
            pointer_start: Cell::default(),
            pane_origin: OnceCell::new(),
        }
    }

    fn start(
        &self,
        view: &WeakEntity<ModView>,
        callback: Option<usize>,
        generation: u64,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<gpui::Empty> {
        if view
            .update(cx, |view, cx| view.start_drag(callback, generation, cx))
            .unwrap_or(false)
        {
            self.pointer_start.set(Some(window.mouse_position()));
        }
        cx.new(|_| gpui::Empty)
    }
}

impl ModView {
    fn new(
        definition: Arc<Definition>,
        props: Value,
        workspace: WeakEntity<Workspace>,
        project: WeakEntity<Project>,
        surface: Surface,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let result = Self::prepare(&definition, &props, Some(&project), Mode::Live, cx);
        let release = cx.on_release(|view, cx| {
            if let Some((script, definition)) = view.take_script() {
                let executor = cx.background_executor().clone();
                cx.spawn(async move |_| finish_script(script, definition, executor).await)
                    .detach();
            }
        });
        let quit = cx.on_app_quit(|view, cx| {
            let script = view.take_script();
            let executor = cx.background_executor().clone();
            async move {
                if let Some((script, definition)) = script {
                    finish_script(script, definition, executor).await;
                }
            }
        });
        let mut view = Self {
            focus: cx.focus_handle(),
            definition: definition.clone(),
            workspace,
            project,
            props,
            surface,
            window,
            visible: false,
            jobs: Queue::new(),
            runtime_generation: 0,
            active_drag: false,
            snapshot_generation: 0,
            script: None,
            tree: None,
            dirty: false,
            error: None,
            _project_subscription: None,
            _release: release,
            _quit: quit,
        };
        match result {
            Ok((script, tree)) => view.install(definition, script, tree, cx),
            Err(error) => view.fail(error, cx),
        }
        view
    }

    fn prepare(
        definition: &Definition,
        props: &Value,
        project: Option<&WeakEntity<Project>>,
        mode: Mode,
        cx: &App,
    ) -> Result<(Script, Node)> {
        let snapshot = snapshot(definition, project, false, cx);
        let source = definition.source.clone().context("No source")?;
        let script =
            Script::new(source, props, &snapshot, mode).context("Mod initialization failed")?;
        let tree = script
            .render(&snapshot)
            .context("Initial mod render failed")?;
        script.pending()?;
        Ok((script, tree))
    }

    fn install(
        &mut self,
        definition: Arc<Definition>,
        script: Script,
        tree: Node,
        cx: &mut Context<Self>,
    ) {
        if let Some((old, previous)) = self.take_script() {
            let executor = cx.background_executor().clone();
            cx.spawn(async move |_, _| finish_script(old, previous, executor).await)
                .detach();
        }
        self.definition = definition;
        self.script = Some(script);
        self.tree = Some(tree);
        self.error = None;
        self.dirty = true; // The staged render did not have a live window.
        self.runtime_generation += 1;
        self.snapshot_generation += 1;
        self.active_drag = false;
        self._project_subscription = self
            .definition
            .allows(Permission::ReadDiagnostics)
            .then(|| self.project.upgrade())
            .flatten()
            .map(|project| {
                cx.subscribe(&project, |view, _, event, cx| {
                    if matches!(
                        event,
                        project::Event::DiagnosticsUpdated { .. }
                            | project::Event::DiskBasedDiagnosticsFinished { .. }
                            | project::Event::WorktreeRemoved(_)
                            | project::Event::LanguageServerRemoved(..)
                    ) && view.script.is_some()
                    {
                        view.dirty = true;
                        cx.notify();
                    }
                })
            });
        self.sync_jobs(cx);
        cx.notify();
    }

    fn take_script(&mut self) -> Option<(Script, Arc<Definition>)> {
        self.jobs.cancel();
        self.script
            .take()
            .map(|script| (script, self.definition.clone()))
    }

    fn sync_jobs(&mut self, cx: &mut Context<Self>) {
        let Some(script) = &self.script else { return };
        let pending = match script.pending() {
            Ok(pending) => pending,
            Err(error) => {
                self.fail(error, cx);
                return;
            }
        };
        if pending.dirty {
            self.dirty = true;
            cx.notify();
        }
        let generation = self.runtime_generation;
        let window = self.window;
        self.jobs.reconcile(pending.jobs, |job| {
            let timer = cx.background_executor().timer(job.delay());
            cx.spawn(async move |view, cx| {
                timer.await;
                window
                    .update(cx, |_, window, cx| {
                        let _ = view
                            .update(cx, |view, cx| view.fire_job(job.id, generation, window, cx));
                    })
                    .ok();
            })
        });
    }

    fn fire_job(&mut self, id: u32, generation: u64, window: &Window, cx: &mut Context<Self>) {
        if generation != self.runtime_generation || !self.authorized(cx) {
            return;
        }
        let Some(_running) = self.jobs.take(id) else {
            return;
        };
        // Keep the current task alive until this update has finished.
        let visible = self.is_visible(window, cx);
        let snapshot = snapshot(&self.definition, Some(&self.project), visible, cx);
        if let Some(script) = &self.script {
            if let Err(error) = script.fire(id, &snapshot) {
                self.fail(error, cx);
                return;
            }
            self.sync_jobs(cx);
        }
    }

    fn is_visible(&self, window: &Window, cx: &Context<Self>) -> bool {
        if !window.is_visible()
            || Workspace::for_window(window, cx)
                .is_none_or(|owner| owner.downgrade() != self.workspace)
        {
            return false;
        }
        let Some(owner) = self.workspace.upgrade() else {
            return false;
        };
        let workspace = owner.read(cx);
        match self.surface {
            Surface::Tab | Surface::Split => workspace.panes().iter().any(|pane| {
                workspace
                    .zoomed_item()
                    .is_none_or(|zoomed| zoomed == &pane.downgrade().into())
                    && pane
                        .read(cx)
                        .active_item()
                        .is_some_and(|item| item.item_id() == cx.entity_id())
            }),
            Surface::Dock => workspace.panel::<ModsPanel>(cx).is_some_and(|panel| {
                workspace
                    .zoomed_item()
                    .is_none_or(|zoomed| zoomed == &panel.downgrade().into())
                    && workspace
                        .right_dock()
                        .read(cx)
                        .visible_panel()
                        .is_some_and(|active| active.panel_id() == panel.entity_id())
            }),
            Surface::Modal => workspace
                .active_modal::<ModModal>(cx)
                .is_some_and(|modal| modal.read(cx).view.entity_id() == cx.entity_id()),
            Surface::Overlay => {
                // The workspace renders only the top floating view; earlier copies
                // still own their VM and timers.
                cx.global::<Mods>()
                    .0
                    .read(cx)
                    .views
                    .iter()
                    .rev()
                    .find_map(|weak| {
                        if *weak == cx.weak_entity() {
                            return Some(true);
                        }
                        weak.upgrade().and_then(|view| {
                            let view = view.read(cx);
                            (view.workspace == self.workspace && view.surface == Surface::Overlay)
                                .then_some(false)
                        })
                    })
                    .unwrap_or(false)
            }
        }
    }

    fn unload(&mut self, cx: &mut Context<Self>) {
        self.runtime_generation += 1;
        self.snapshot_generation += 1;
        self.active_drag = false;
        self.jobs.cancel();
        self.script = None;
        self.tree = None;
        self._project_subscription = None;
        self.error = Some("Mod unloaded: its files or approval are unavailable.".into());
        cx.notify();
    }

    fn authorized(&mut self, cx: &mut Context<Self>) -> bool {
        if self.script.is_none() {
            return false;
        }
        if !self.definition.still_authorized(paths::config_dir()) {
            self.unload(cx);
            return false;
        }
        true
    }

    fn fail(&mut self, error: anyhow::Error, cx: &mut Context<Self>) {
        self.unload(cx);
        self.error = Some(format!("Mod stopped: {error:#}"));
    }

    fn click(
        &mut self,
        index: usize,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.snapshot_generation || !self.authorized(cx) {
            return;
        }
        let Some(script) = &self.script else { return };
        let snapshot = snapshot(
            &self.definition,
            Some(&self.project),
            self.is_visible(window, cx),
            cx,
        );
        match script.click(index, &snapshot) {
            Ok(requests) => {
                self.sync_jobs(cx);
                if !requests.is_empty() {
                    let origin = cx.entity().downgrade();
                    let owner = self.workspace.clone();
                    let definition = self.definition.clone();
                    let generation = self.runtime_generation;
                    // Opening a tab can deactivate the source view. Don't hold a
                    // ModView update across a workspace command.
                    window.defer(cx, move |window, cx| {
                        let Some(workspace) = Workspace::for_window(window, cx) else {
                            return;
                        };
                        if workspace.downgrade() != owner
                            || !origin.upgrade().is_some_and(|view| {
                                let view = view.read(cx);
                                view.runtime_generation == generation
                                    && view.script.is_some()
                                    && view.definition.still_authorized(paths::config_dir())
                            })
                        {
                            return;
                        }
                        workspace.update(cx, |workspace, cx| {
                            for request in requests {
                                if let Err(error) =
                                    dispatch(&definition, request, workspace, window, cx)
                                {
                                    show_error(workspace, error, cx);
                                    break;
                                }
                            }
                        });
                    });
                }
            }
            Err(error) => self.fail(error, cx),
        }
    }

    fn start_drag(
        &mut self,
        callback: Option<usize>,
        generation: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        if generation != self.snapshot_generation || !self.authorized(cx) {
            return false;
        }
        let Some(script) = &self.script else {
            return false;
        };
        match script.start_drag(callback) {
            Ok(()) => {
                self.active_drag = true;
                true
            }
            Err(error) => {
                self.fail(error, cx);
                false
            }
        }
    }

    fn drag(
        &mut self,
        position: Point<Pixels>,
        delta: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.active_drag || !self.authorized(cx) {
            return false;
        }
        let Some(script) = &self.script else {
            return false;
        };
        let snapshot = snapshot(
            &self.definition,
            Some(&self.project),
            self.is_visible(window, cx),
            cx,
        );
        match script.drag(position, delta, &snapshot) {
            Ok(accepted) => {
                self.sync_jobs(cx);
                accepted
            }
            Err(error) => {
                self.fail(error, cx);
                false
            }
        }
    }

    fn element(node: &Node, generation: u64, cx: &Context<Self>) -> AnyElement {
        match node {
            Node::Text(text) => SharedString::from(text.clone()).into_any_element(),
            Node::Element {
                column,
                key,
                spacing,
                padding,
                pointer,
                callback,
                drag_callback,
                children,
            } => {
                let element = gpui::div()
                    .flex()
                    .when(*column, |element| element.flex_col())
                    .gap(gpui::px(spacing.clamp(0., 48.)))
                    .p(gpui::px(padding.clamp(0., 48.)))
                    .when(*pointer, |element| element.cursor_pointer())
                    .children(
                        children
                            .iter()
                            .map(|node| Self::element(node, generation, cx)),
                    );
                let Some(index) = callback.or(*drag_callback) else {
                    return element.into_any_element();
                };
                element
                    .id((SharedString::from(key.clone()), index))
                    .when_some(*callback, |element, index| {
                        element
                            .tab_index(0)
                            .tab_stop(true)
                            .role(gpui::accesskit::Role::Button)
                            .cursor_pointer()
                            .rounded_md()
                            .bg(cx.theme().colors().element_background)
                            .hover(|style| style.bg(cx.theme().colors().element_hover))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.click(index, generation, window, cx);
                            }))
                    })
                    .when_some(*drag_callback, |element, index| {
                        let view = cx.weak_entity();
                        element.cursor_grab().on_drag(
                            ModDrag::new(cx.entity_id()),
                            move |drag, _, window, cx| {
                                drag.start(&view, Some(index), generation, window, cx)
                            },
                        )
                    })
                    .into_any_element()
            }
        }
    }
}

impl Render for ModView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let visible = window.is_visible();
        if self.dirty || self.visible != visible {
            self.visible = visible;
            self.dirty = false;
            self.authorized(cx);
            if let Some(script) = &self.script {
                let snapshot = snapshot(&self.definition, Some(&self.project), visible, cx);
                match script.render(&snapshot) {
                    Ok(tree) => {
                        self.snapshot_generation += 1;
                        self.tree = Some(tree);
                        self.sync_jobs(cx);
                    }
                    Err(error) => self.fail(error, cx),
                }
            }
        }
        v_flex()
            .track_focus(&self.focus)
            .id("jeg-mod-view")
            .overflow_y_scroll()
            .on_drag_move(
                cx.listener(|view, event: &DragMoveEvent<ModDrag>, window, cx| {
                    let drag = event.drag(cx);
                    if drag.owner == cx.entity_id()
                        && let Some(start) = drag.pointer_start.get()
                    {
                        view.drag(
                            event.event.position,
                            event.event.position - start,
                            window,
                            cx,
                        );
                    }
                }),
            )
            .when_some(self.error.clone(), |root, error| {
                root.child(Label::new(error).color(ui::Color::Error))
            })
            .when_some(self.tree.as_ref(), |root, tree| {
                root.child(Self::element(tree, self.snapshot_generation, cx))
            })
    }
}

impl Focusable for ModView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<()> for ModView {}

impl Item for ModView {
    type Event = ();

    fn tab_content_text(&self, _: usize, _: &App) -> SharedString {
        self.definition.manifest.name.clone().into()
    }
}

struct ModModal {
    view: Entity<ModView>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for ModModal {}
impl ModalView for ModModal {}

impl Focusable for ModModal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ModModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(gpui::rems(28.))
            .max_h(window.viewport_size().height * 0.8)
            .occlude()
            .p_3()
            .gap_2()
            .rounded_md()
            .bg(cx.theme().colors().elevated_surface_background)
            .key_context("UiModModal")
            .track_focus(&self.focus)
            .child(self.view.clone())
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            .child(
                Button::new("close-mod-modal", "Close")
                    .tab_index(0isize)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
            )
    }
}

struct FloatingMod {
    view: Entity<ModView>,
    focus: FocusHandle,
    previous_focus: Option<FocusHandle>,
    position: Option<Point<Pixels>>,
    _title: Subscription,
}

impl FloatingMod {
    fn new(
        view: Entity<ModView>,
        previous_focus: Option<FocusHandle>,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = cx.observe(&view, |_, _, cx| cx.notify());
        Self {
            view,
            focus: cx.focus_handle(),
            previous_focus,
            position: None,
            _title: title,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.view.read(cx).workspace.upgrade() else {
            return;
        };
        if self.focus.contains_focused(window, cx)
            && let Some(previous_focus) = &self.previous_focus
        {
            window.focus(previous_focus, cx);
        }
        let id = cx.entity_id();
        owner.update(cx, |workspace, cx| workspace.remove_floating_view(id, cx));
    }
}

impl Focusable for FloatingMod {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FloatingMod {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view.read(cx);
        let title = view.definition.manifest.name.clone();
        let generation = view.snapshot_generation;
        let draggable = view
            .script
            .as_ref()
            .is_some_and(|script| script.titlebar_drag);
        let card = v_flex()
            .id("floating-ui-mod")
            .key_context("UiModOverlay")
            .track_focus(&self.focus)
            .w(gpui::rems(28.))
            .max_w(window.viewport_size().width * 0.9)
            .max_h(window.viewport_size().height * 0.8)
            .overflow_hidden()
            .occlude()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().colors().border)
            .bg(cx.theme().colors().elevated_surface_background)
            .shadow_lg()
            .p_3()
            .gap_2()
            .on_action(cx.listener(|overlay, _: &menu::Cancel, window, cx| {
                overlay.close(window, cx);
            }))
            .when(draggable, |card| {
                card.on_drag_move(cx.listener(
                    |overlay, event: &DragMoveEvent<ModDrag>, window, cx| {
                        let drag = event.drag(cx);
                        if drag.owner != cx.entity_id() {
                            return;
                        }
                        let Some(start) = drag.pointer_start.get() else {
                            return;
                        };
                        let origin = *drag.pane_origin.get_or_init(|| event.bounds.origin);
                        let delta = event.event.position - start;
                        let accepted = overlay.view.update(cx, |view, cx| {
                            view.drag(event.event.position, delta, window, cx)
                        });
                        if accepted {
                            overlay.position = Some(origin + delta);
                            cx.notify();
                        }
                    },
                ))
            })
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .id("floating-ui-mod-titlebar")
                            .flex_1()
                            .min_w_0()
                            .self_stretch()
                            .child(Label::new(title).truncate())
                            .when(draggable, |titlebar| {
                                let view = self.view.downgrade();
                                titlebar.cursor_grab().on_drag(
                                    ModDrag::new(cx.entity_id()),
                                    move |drag, _, window, cx| {
                                        drag.start(&view, None, generation, window, cx)
                                    },
                                )
                            }),
                    )
                    .child(
                        Button::new("close-floating-ui-mod", "Close")
                            .tab_index(0isize)
                            .on_click(cx.listener(|overlay, _, window, cx| {
                                overlay.close(window, cx);
                            })),
                    ),
            )
            .child(self.view.clone());
        match self.position {
            Some(position) => gpui::anchored()
                .position(position)
                .snap_to_window()
                .child(card)
                .into_any_element(),
            None => card.into_any_element(),
        }
    }
}

async fn finish_script(
    script: Script,
    definition: Arc<Definition>,
    executor: gpui::BackgroundExecutor,
) {
    let result = script
        .finish(
            std::time::Instant::now,
            |delay| executor.timer(delay),
            || definition.still_authorized(paths::config_dir()),
        )
        .await;
    if let Err(error) = result {
        log::warn!("UI mod {} close failed: {error:#}", definition.id);
    }
}

fn snapshot(
    definition: &Definition,
    project: Option<&WeakEntity<Project>>,
    visible: bool,
    cx: &App,
) -> String {
    let mut snapshot = json!({ "visible": visible });
    if definition.allows(Permission::ReadDiagnostics) {
        let summary = project
            .and_then(WeakEntity::upgrade)
            .map(|project| project.read(cx).diagnostic_summary(false, cx))
            .unwrap_or_default();
        snapshot["diagnostics"] =
            json!({ "errors": summary.error_count, "warnings": summary.warning_count });
    }
    snapshot.to_string()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenArgs {
    #[serde(rename = "mod")]
    mod_id: Option<String>,
    direction: Option<SplitDirection>,
    #[serde(default)]
    props: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotificationArgs {
    message: String,
}

fn dispatch(
    definition: &Arc<Definition>,
    request: Request,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<()> {
    match request.command.as_str() {
        "diagnostics.open" => {
            ensure!(
                definition.allows(Permission::OpenDiagnostics),
                "diagnostics.open is not granted"
            );
            ensure!(
                request.args.is_null(),
                "diagnostics.open takes no arguments"
            );
            // Dispatch after releasing the workspace entity; the diagnostics action updates it.
            let owner = cx.entity().downgrade();
            let definition = definition.clone();
            window.defer(cx, move |window, cx| {
                if definition.still_authorized(paths::config_dir())
                    && Workspace::for_window(window, cx)
                        .is_some_and(|workspace| workspace.downgrade() == owner)
                {
                    window.dispatch_action(diagnostics::Deploy.boxed_clone(), cx);
                }
            });
        }
        "notification.show" => {
            ensure!(
                definition.allows(Permission::Notify),
                "notifications.show is not granted"
            );
            let args: NotificationArgs = serde_json::from_value(request.args)?;
            ensure!(
                !args.message.trim().is_empty() && args.message.len() <= 512,
                "Invalid notification message"
            );
            workspace.show_toast(
                Toast::new(
                    NotificationId::composite::<ModView>(SharedString::from(definition.id.clone())),
                    format!("{}: {}", definition.manifest.name, args.message),
                )
                .autohide(),
                cx,
            );
        }
        command @ ("pane.split" | "tab.open" | "modal.open" | "overlay.open") => {
            ensure!(
                definition.allows(Permission::OpenView),
                "workspace.open_view is not granted"
            );
            let args: OpenArgs = if request.args.is_null() {
                OpenArgs {
                    mod_id: None,
                    direction: None,
                    props: Value::Null,
                }
            } else {
                serde_json::from_value(request.args)?
            };
            ensure!(
                args.mod_id.as_ref().is_none_or(|id| id == &definition.id),
                "A mod can only open its own view"
            );
            let surface = match command {
                "pane.split" => Surface::Split,
                "tab.open" => Surface::Tab,
                "modal.open" => Surface::Modal,
                _ => Surface::Overlay,
            };
            ensure!(
                surface == Surface::Split || args.direction.is_none(),
                "Only pane.split accepts a direction"
            );
            open_view(
                OpenContribution {
                    id: definition.id.clone(),
                    surface,
                    generation: cx.global::<Mods>().0.read(cx).generation,
                },
                args.props,
                args.direction.unwrap_or(SplitDirection::Right),
                workspace,
                window,
                cx,
            )?;
        }
        command => bail!(
            "Unknown UI mod command: {}",
            command.chars().take(80).collect::<String>()
        ),
    }
    Ok(())
}
