#[path = "mods/packages/mod.rs"]
mod packages;
#[path = "mods/cli/mod.rs"]
pub(crate) mod cli;
#[path = "mods/alerts/mod.rs"]
mod alerts;
#[path = "mods/files/mod.rs"]
mod files;
#[path = "mods/catalog.rs"]
mod catalog;
#[path = "mods/chrome/mod.rs"]
mod chrome;
#[path = "mods/worktrees/mod.rs"]
mod worktrees;
#[path = "mods/commands/mod.rs"]
mod commands;
#[path = "mods/config.rs"]
mod config;
#[path = "mods/controls/mod.rs"]
mod controls;
#[path = "mods/effects/mod.rs"]
mod effects;
#[path = "mods/element.rs"]
mod element;
#[path = "mods/elements/mod.rs"]
mod elements;
#[path = "mods/errors.rs"]
mod errors;
#[path = "mods/keymap/mod.rs"]
pub(super) mod keymap;
#[path = "mods/layout.rs"]
mod layout;
#[path = "mods/links/mod.rs"]
mod links;
#[path = "mods/motion/mod.rs"]
mod motion;
#[path = "mods/overlays.rs"]
mod overlays;
#[path = "mods/agents/mod.rs"]
mod agents;
#[path = "mods/panes.rs"]
mod panes;
#[path = "mods/programs/mod.rs"]
mod programs;
#[path = "mods/recovery.rs"]
mod recovery;
#[path = "mods/reload.rs"]
mod reload;
#[path = "mods/runtime.rs"]
mod runtime;
#[path = "mods/state/mod.rs"]
mod state;
#[path = "mods/watch.rs"]
mod watch;

use anyhow::{Context as _, Result, bail, ensure};
use catalog::{Definition, Permission, Surface};
use command_palette_hooks::CommandPaletteContributions;
use commands::{Caller, CommandError, Request};
use gpui::{
    Action, AnyElement, AnyWindowHandle, App, AppContext as _, Context, DismissEvent,
    DragMoveEvent, Entity, EntityId, EventEmitter, FocusHandle, Focusable, Global, IntoElement,
    KeyDownEvent, Pixels, Point, SharedString, Subscription, Task, WeakEntity,
};
use project::Project;
use reload::Registry;
use runtime::{Mode, Node, Pending, Queue, Script};
use serde_json::{Value, json};
use state::{LocalKey, Store, Topic, Topics, Transaction};
use std::cell::{Cell, OnceCell};
use std::path::Path;
use std::str::FromStr as _;
use std::sync::Arc;
use ui::{Button, ButtonStyle, IconName, Label, prelude::*, v_flex};
use workspace::{
    ModalView, SplitDirection, Toast, Workspace,
    dock::{DockPosition, Panel, PanelEvent},
    item::Item,
    notifications::NotificationId,
};

const MAX_VIEWS: usize = 12;
const MAX_HEADERS: usize = 48;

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
    cx.set_global(terminal_view::TerminalLinkHandler(links::open));
    layout::init(!fs.is_fake(), cx);
    let state_ready = Store::start(fs.clone(), cx);
    let registry = reload::start(fs, state_ready, cx);
    cx.set_global(Mods(registry.clone()));
    cx.observe(&registry, layout::publish_mods).detach();
    commands::snapshots::Providers::init(cx);
    commands::snapshots::Providers::register(
        "updates",
        |_, _, cx| auto_update::jeg_updates::snapshot(cx),
        cx,
    );
    if let Some(updater) = auto_update::AutoUpdater::get(cx) {
        cx.observe(&updater, |_, cx| commands::snapshots::Providers::changed(cx))
            .detach();
    }
    cx.observe_global::<settings::SettingsStore>(commands::snapshots::Providers::changed)
        .detach();
    chrome::init(cx);
    agents::init(cx);
    programs::init(cx);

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
            .chain(commands::palette())
            .chain(workspace::jeg_layout::commands(cx))
            .collect()
    });
}

pub fn register(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let registry = cx.global::<Mods>().0.clone();
    let weak_workspace = cx.entity().downgrade();
    let panel = cx.new(|cx| ModsPanel::new(weak_workspace, registry, cx));
    workspace.add_panel(panel, window, cx);
    overlays::register(workspace, window, cx);
    workspace::jeg_layout::register(workspace, cx);
    panes::observe(workspace, cx);
    let layouts_registry = cx.global::<Mods>().0.clone();
    cx.observe(&layouts_registry, |_, _, cx| cx.notify())
        .detach();
    alerts::register(workspace, window, cx);
    commands::register(workspace);
    keymap::register(workspace);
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
                None,
                Default::default(),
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
    pane: Option<Entity<workspace::Pane>>,
    options: overlays::Options,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<EntityId> {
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
    let local_key = LocalKey::new(&definition.id, &props)?;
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
        ensure!(
            registry.has_room(action.surface, cx),
            "Close a UI mod view before opening another"
        );
        let view = cx.new(|cx| {
            ModView::new(
                definition,
                props,
                local_key,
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

    let id = view.entity_id();
    let mounted = view.downgrade();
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
        Surface::Tab if pane.is_some() => {
            workspace.add_item(pane.unwrap(), Box::new(view), None, true, true, window, cx);
        }
        Surface::Tab => {
            ensure!(
                workspace.add_item_to_center(Box::new(view), window, cx),
                "No center pane is available"
            );
        }
        Surface::Split => {
            let pane = pane
                .or_else(|| workspace.last_center_pane())
                .context("No center pane is available")?;
            let pane = workspace.split_pane(pane, direction, window, cx);
            workspace.add_item(pane, Box::new(view), None, true, true, window, cx);
        }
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
        Surface::Overlay => overlays::mount(view, options, workspace, window, cx)?,
        Surface::Layout | Surface::Header => {
            bail!("Layout views must be opened by a composition")
        }
    }

    window.defer(cx, move |window, cx| {
        let _ = mounted.update(cx, |view, cx| view.observe_visibility(window, cx));
    });

    Ok(id)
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
    layout_views: layout::Views,
    overlays: Entity<overlays::Layer>,
    headers: panes::Headers,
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
            layout_views: layout::Views::default(),
            overlays: cx.new(|_| overlays::Layer::default()),
            headers: Default::default(),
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
                                            None,
                                            Default::default(),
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
    local_key: LocalKey,
    topics: Topics,
    _state_subscription: Subscription,
    visibility_subscriptions: Vec<Subscription>,
    pane_focus_subscriptions: Vec<Subscription>,
    subscribed_panes: Vec<EntityId>,
    host_snapshots: serde_json::Map<String, Value>,
    surface: Surface,
    window: AnyWindowHandle,
    visible: bool,
    jobs: Queue<Task<()>>,
    runtime_generation: u64,
    elements: elements::Registry,
    active_drag: bool,
    snapshot_generation: u64,
    script: Option<Script>,
    controls: controls::Controls,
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
        local_key: LocalKey,
        workspace: WeakEntity<Workspace>,
        project: WeakEntity<Project>,
        surface: Surface,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut transaction = Store::transaction(cx);
        let result = Self::prepare(
            &definition,
            &props,
            &local_key,
            Some(&project),
            Mode::Live,
            &mut transaction,
            cx,
        );
        let state_subscription = cx.subscribe(&Store::entity(cx), |view, _, change, cx| {
            if view.script.is_some()
                && change.affects(
                    &view.local_key,
                    &view.topics,
                    view.definition.allows(Permission::SharedState),
                )
            {
                view.dirty = true;
                cx.notify();
            }
        });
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
            local_key,
            topics: Topics::default(),
            _state_subscription: state_subscription,
            visibility_subscriptions: Vec::new(),
            pane_focus_subscriptions: Vec::new(),
            subscribed_panes: Vec::new(),
            host_snapshots: Default::default(),
            surface,
            window,
            visible: false,
            jobs: Queue::new(),
            runtime_generation: 0,
            elements: Default::default(),
            active_drag: false,
            snapshot_generation: 0,
            script: None,
            controls: Default::default(),
            tree: None,
            dirty: false,
            error: None,
            _project_subscription: None,
            _release: release,
            _quit: quit,
        };
        match result {
            Ok((script, tree, pending)) => {
                Store::commit(transaction, cx);
                view.install(definition, script, tree, pending, cx);
            }
            Err(error) => view.fail(error, cx),
        }
        view
    }

    fn prepare(
        definition: &Arc<Definition>,
        props: &Value,
        key: &LocalKey,
        project: Option<&WeakEntity<Project>>,
        mode: Mode,
        transaction: &mut Transaction,
        cx: &App,
    ) -> Result<(Script, Node, Pending)> {
        let shared = definition.allows(Permission::SharedState);
        let mut initial = snapshot(definition, project, false, cx);
        transaction.snapshot(key, shared, &mut initial);
        let snapshot = initial.to_string();
        let source = definition.source.clone().context("No source")?;
        let script =
            Script::new(source, props, &snapshot, mode).context("Mod initialization failed")?;
        let tree = script
            .render(&snapshot)
            .context("Initial mod render failed")?;
        let mut pending = script.pending()?;
        transaction.apply(key, shared, std::mem::take(&mut pending.writes))?;
        Ok((script, tree, pending))
    }

    fn install(
        &mut self,
        definition: Arc<Definition>,
        script: Script,
        tree: Node,
        pending: Pending,
        cx: &mut Context<Self>,
    ) {
        if let Some((old, previous)) = self.take_script() {
            let executor = cx.background_executor().clone();
            cx.spawn(async move |_, _| finish_script(old, previous, executor).await)
                .detach();
        }
        self.definition = definition;
        self.elements = Default::default();
        self.controls = Default::default();
        self.script = Some(script);
        self.tree = Some(tree);
        self.error = None;
        self.dirty = true; // The staged render did not have a live window.
        self.runtime_generation += 1;
        self.snapshot_generation += 1;
        self.active_drag = false;
        self._project_subscription = self.project.upgrade().map(|project| {
            cx.subscribe(&project, |view, _, event, cx| {
                if view.definition.allows(Permission::ReadDiagnostics)
                    && matches!(
                        event,
                        project::Event::DiagnosticsUpdated { .. }
                            | project::Event::DiskBasedDiagnosticsFinished { .. }
                            | project::Event::WorktreeRemoved(_)
                            | project::Event::LanguageServerRemoved(..)
                    )
                {
                    view.invalidate(Topic::Diagnostics, cx);
                }
                if view.topics.contains(Topic::Project) && view.authorized(cx) {
                    let current = view.host_data(None, cx, |topic| topic == Topic::Project);
                    if current.get("project") != view.host_snapshots.get("project") {
                        view.invalidate(Topic::Project, cx);
                    }
                }
            })
        });
        self.install_pending(pending, cx);
        cx.notify();
    }

    fn host_data(
        &self,
        window: Option<&Window>,
        cx: &App,
        include: impl FnMut(Topic) -> bool,
    ) -> serde_json::Map<String, Value> {
        let owner = window
            .and_then(|window| Workspace::for_window(window, cx))
            .filter(|owner| owner.downgrade() == self.workspace);
        let live = owner
            .as_ref()
            .zip(window)
            .map(|(owner, window)| (owner.read(cx), window));
        let project = self.project.upgrade();
        commands::snapshots::collect(
            Caller::Mod(&self.definition),
            project.as_ref().map(|project| project.read(cx)),
            live,
            cx,
            include,
        )
    }

    fn snapshot(&self, visible: bool, window: &Window, cx: &App) -> String {
        let mut snapshot = json!({
            "visible": visible,
            "now": now_ms(),
            "host": self.host_data(Some(window), cx, |_| true),
            "commands": commands::describe(Caller::Mod(&self.definition)),
        });
        Store::snapshot(
            cx,
            &self.local_key,
            self.definition.allows(Permission::SharedState),
            &mut snapshot,
        );
        snapshot.to_string()
    }

    fn invalidate(&mut self, topic: Topic, cx: &mut Context<Self>) {
        if self.script.is_some() && self.topics.contains(topic) {
            self.dirty = true;
            cx.notify();
        }
    }

    fn observe_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.workspace.upgrade() else {
            return;
        };
        let dock = owner.read(cx).right_dock().clone();
        self.visibility_subscriptions = vec![
            cx.observe_window_visibility(window, |view, _, window, cx| {
                view.editor_changed(window, cx)
            }),
            cx.observe_in(&owner, window, |view, _, window, cx| {
                view.editor_changed(window, cx)
            }),
            cx.observe_in(&dock, window, |view, _, window, cx| {
                view.editor_changed(window, cx)
            }),
            cx.subscribe_in(
                &owner,
                window,
                |view, _, event: &workspace::Event, window, cx| {
                    if matches!(
                        event,
                        workspace::Event::ActiveItemChanged
                            | workspace::Event::ZoomChanged
                            | workspace::Event::ModalOpened
                            | workspace::Event::Activate
                    ) {
                        view.editor_changed(window, cx);
                    }
                },
            ),
        ];
        if let Some(root) = window.root::<workspace::MultiWorkspace>().flatten() {
            self.visibility_subscriptions.push(cx.subscribe_in(
                &root,
                window,
                |view, _, event, window, cx| {
                    if matches!(
                        event,
                        workspace::MultiWorkspaceEvent::ActiveWorkspaceChanged { .. }
                    ) {
                        view.editor_changed(window, cx);
                    }
                },
            ));
        }
        self.visibility_subscriptions.extend([
            cx.observe_window_bounds(window, |view, window, cx| view.editor_changed(window, cx)),
            cx.observe_window_activation(window, |view, window, cx| {
                view.editor_changed(window, cx)
            }),
            cx.observe_global_in::<settings::SettingsStore>(window, |view, window, cx| {
                view.editor_changed(window, cx)
            }),
            cx.observe_global_in::<theme::GlobalTheme>(window, |view, window, cx| {
                view.editor_changed(window, cx)
            }),
            cx.observe_global_in::<commands::snapshots::Providers>(window, |view, window, cx| {
                view.editor_changed(window, cx)
            }),
        ]);
        self.editor_changed(window, cx);
    }

    fn editor_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.script.is_none() {
            return;
        }
        let visible = self.is_visible(window, cx);
        if self.visible != visible {
            self.visible = visible;
            self.invalidate(Topic::Visibility, cx);
        }
        if self.topics.contains(Topic::Focus) {
            self.observe_pane_focus(window, cx);
        }
        let current = self.host_data(Some(window), cx, |topic| {
            topic != Topic::Diagnostics && self.topics.contains(topic)
        });
        let is_changed = |name: &str, value: &Value| {
            let previous = self.host_snapshots.get(name);
            if name != "panes" || previous == Some(value) {
                return previous != Some(value);
            }
            // Scroll positions change with each row of output.
            let settled = workspace::jeg_panes::settled;
            previous.cloned().map(settled) != Some(settled(value.clone()))
        };
        if current.iter().any(|(name, value)| is_changed(name, value)) && self.authorized(cx) {
            self.dirty = true;
            cx.notify();
        }
    }

    fn observe_pane_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.workspace.upgrade() else {
            return;
        };
        let panes = owner.read(cx).center_panes();
        let ids = panes
            .iter()
            .map(|pane| pane.entity_id())
            .collect::<Vec<_>>();
        if self.subscribed_panes == ids {
            return;
        }
        let handles = panes
            .iter()
            .map(|pane| pane.focus_handle(cx))
            .collect::<Vec<_>>();
        self.subscribed_panes = ids;
        self.pane_focus_subscriptions.clear();
        for handle in handles {
            self.pane_focus_subscriptions.push(cx.on_focus_in(
                &handle,
                window,
                |view, window, cx| {
                    view.editor_changed(window, cx);
                },
            ));
            self.pane_focus_subscriptions.push(cx.on_focus_out(
                &handle,
                window,
                |view, _, window, cx| {
                    view.editor_changed(window, cx);
                },
            ));
        }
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
        self.install_pending(pending, cx);
    }

    fn install_pending(&mut self, pending: Pending, cx: &mut Context<Self>) {
        if !pending.writes.is_empty() {
            let mut transaction = Store::transaction(cx);
            if let Err(error) = transaction.apply(
                &self.local_key,
                self.definition.allows(Permission::SharedState),
                pending.writes,
            ) {
                self.fail(error, cx);
                return;
            }
            Store::commit(transaction, cx);
        }
        self.topics = pending.topics;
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
                let mut result = None;
                if let Some(name) = job.effect {
                    let Ok(Some(definition)) = view.update(cx, |view, cx| {
                        (view.runtime_generation == generation && view.authorized(cx))
                            .then(|| view.definition.clone())
                    }) else {
                        return;
                    };
                    result = Some(if let Some(profile) = effects::lookup(&definition, &name) {
                        let value = gpui_tokio::Tokio::spawn(cx, effects::run(profile.clone()))
                            .await
                            .unwrap_or_else(|_| effects::failure("start"));
                        if effects::lookup(&definition, &name).as_ref() == Some(&profile) {
                            value
                        } else {
                            effects::failure("denied")
                        }
                    } else {
                        effects::failure("denied")
                    });
                }
                window
                    .update(cx, |_, window, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.fire_job(job.id, generation, result, window, cx)
                        });
                    })
                    .ok();
            })
        });
    }

    fn fire_job(
        &mut self,
        id: u32,
        generation: u64,
        result: Option<serde_json::Value>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.runtime_generation || !self.authorized(cx) {
            return;
        }
        let Some(_running) = self.jobs.take(id) else {
            return;
        };
        // Keep the current task alive until this update has finished.
        let visible = self.is_visible(window, cx);
        let snapshot = self.snapshot(visible, window, cx);
        let snapshot = if let Some(result) = result {
            let Ok(mut data) = serde_json::from_str::<serde_json::Value>(&snapshot) else {
                return;
            };
            data["effectResult"] = result;
            data.to_string()
        } else {
            snapshot
        };
        if let Some(script) = &self.script {
            match script.fire(id, &snapshot) {
                Ok(requests) => {
                    self.sync_jobs(cx);
                    self.queue_requests(requests, window, cx);
                }
                Err(error) => self.fail(error, cx),
            }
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
            Surface::Tab | Surface::Split => {
                workspace::jeg_layout::editor_is_visible(workspace, cx)
                    && workspace.panes().iter().any(|pane| {
                        workspace
                            .zoomed_item()
                            .is_none_or(|zoomed| zoomed == &pane.downgrade().into())
                            && pane
                                .read(cx)
                                .active_item()
                                .is_some_and(|item| item.item_id() == cx.entity_id())
                    })
            }
            Surface::Dock => workspace.panel::<ModsPanel>(cx).is_some_and(|panel| {
                if workspace::jeg_layout::is_composed(workspace, cx) {
                    return workspace::jeg_layout::contains_view(workspace, panel.entity_id());
                }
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
            Surface::Layout => workspace::jeg_layout::contains_view(workspace, cx.entity_id()),
            Surface::Header => workspace::jeg_panes::shows_header(workspace, cx.entity_id(), cx),
            Surface::Overlay => overlays::layer(workspace, cx)
                .is_some_and(|layer| layer.read(cx).visible(cx.entity_id())),
        }
    }

    fn unload(&mut self, cx: &mut Context<Self>) {
        self.runtime_generation += 1;
        self.snapshot_generation += 1;
        self.active_drag = false;
        self.jobs.cancel();
        self.script = None;
        self.controls = Default::default();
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

    fn end_drag(&mut self, cancel: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.active_drag) {
            return;
        }
        let p = window.mouse_position();
        self.elements.escape = None;
        if cancel { cx.stop_active_drag(window); }
        let kind = if cancel { "drag_cancel" } else { "drag_end" };
        self.element_event(None, self.snapshot_generation,
            json!({"type":kind,"x":f32::from(p.x),"y":f32::from(p.y)}), window, cx);
    }

    fn element_event(
        &mut self,
        index: impl Into<Option<usize>>,
        generation: u64,
        payload: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.snapshot_generation || !self.authorized(cx) {
            return;
        }
        let Some(script) = &self.script else { return };
        let snapshot = self.snapshot(self.is_visible(window, cx), window, cx);
        let index = index.into();
        if index.is_some() && !self.elements.allow() {
            return;
        }
        match script.event(index, &snapshot, &payload) {
            Ok(requests) => {
                self.sync_jobs(cx);
                self.queue_requests(requests, window, cx);
            }
            Err(error) => self.fail(error, cx),
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.controls.focused(window, cx) {
            return;
        }
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        // Modified keys belong to the keymap; these three operate focused buttons.
        if event.is_held
            || modifiers.control
            || modifiers.alt
            || modifiers.platform
            || modifiers.function
            || matches!(keystroke.key.as_str(), "tab" | "enter" | "space")
            || !self.authorized(cx)
        {
            return;
        }
        let Some(script) = &self.script else { return };
        let snapshot = self.snapshot(self.is_visible(window, cx), window, cx);
        match script.key(&keystroke.key, &snapshot) {
            Ok(Some(requests)) => {
                cx.stop_propagation();
                self.sync_jobs(cx);
                self.queue_requests(requests, window, cx);
            }
            Ok(None) => {}
            Err(error) => self.fail(error, cx),
        }
    }

    fn queue_requests(&self, requests: Vec<Request>, window: &Window, cx: &mut Context<Self>) {
        if requests.is_empty() || self.script.is_none() {
            return;
        }
        let origin = cx.entity().downgrade();
        let owner = self.workspace.clone();
        let generation = self.runtime_generation;
        let surface = self.surface;
        // Release the ModView before dispatching native commands. They may
        // change workspace composition or dismiss the originating view.
        window.defer(cx, move |window, cx| {
            let mut cancelled = false;
            for request in requests {
                let Some(view) = origin.upgrade() else { break };
                let view_state = view.read(cx);
                if view_state.runtime_generation != generation || view_state.script.is_none() {
                    break;
                }
                let definition = view_state.definition.clone();
                let ticket = request.ticket;
                let workspace = Workspace::for_window(window, cx)
                    .filter(|workspace| workspace.downgrade() == owner);
                if !cancelled && workspace.is_some() && request.command.starts_with("files.")
                    && let Some(ticket) = ticket
                {
                    files::dispatch(&view, request, ticket, cx);
                    continue;
                }
                let result = if cancelled {
                    Err(CommandError::cancelled())
                } else {
                    match &workspace {
                        Some(workspace) => commands::execute(
                            Caller::Mod(&definition),
                            request,
                            workspace,
                            window,
                            cx,
                            Some((view.entity_id(), surface)),
                        ),
                        None => Err(CommandError::stale()),
                    }
                };
                if let Some(ticket) = ticket {
                    view.update(cx, |view, cx| {
                        if view.runtime_generation == generation && view.authorized(cx) {
                            let script = view.script.as_ref().unwrap();
                            match script.complete(ticket, &CommandError::response(result)) {
                                Ok(()) => {
                                    view.dirty = true;
                                    view.sync_jobs(cx);
                                    cx.notify();
                                }
                                Err(error) => view.fail(error, cx),
                            }
                        }
                    });
                } else if !cancelled && let Err(error) = result {
                    if let Some(workspace) = workspace {
                        workspace
                            .update(cx, |workspace, cx| show_error(workspace, error.into(), cx));
                    }
                    cancelled = true;
                }
            }
        });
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
                let weak = cx.weak_entity();
                let owner = self.window;
                self.elements.escape = Some(cx.intercept_keystrokes(move |event, window, cx| {
                    if event.keystroke.key == "escape" && window.window_handle() == owner {
                        weak.update(cx, |view, cx| view.end_drag(true, window, cx)).ok();
                    }
                }));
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
        if !self.active_drag || !self.elements.allow() || !self.authorized(cx) {
            return false;
        }
        let Some(script) = &self.script else {
            return false;
        };
        let snapshot = self.snapshot(self.is_visible(window, cx), window, cx);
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

    fn element(
        &self,
        node: &Node,
        next: &mut usize,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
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
                style,
                drawing,
                motion,
                glyph,
                hint,
                control,
                widget,
                checked,
                bindings,
                children,
            } => {
                let generation = self.snapshot_generation;
                let playback = motion::Playback {
                    motion: motion.as_ref(),
                    active: self.visible && !cx.reduce_motion(),
                    generation: self.runtime_generation,
                    index: *next,
                    key,
                };
                *next += 1;
                let element = gpui::div()
                    // Truncation needs the text itself to own the line.
                    .when(!style.truncate, |element| element.flex())
                    .when(*column, |element| element.flex_col())
                    .gap(gpui::px(spacing.clamp(0., 48.)))
                    .p(gpui::px(padding.clamp(0., 48.)))
                    .map(|element| bindings.layout(style.apply(element)))
                    .when(style.mono, |element| element.font_buffer(cx))
                    .when(*pointer, |element| element.cursor_pointer())
                    .children(
                        control
                            .as_ref()
                            .and_then(|spec| self.controls.element(spec, window, cx)),
                    )
                    .children(drawing.as_ref().map(|drawing| drawing.element()))
                    .children(glyph.as_deref().and_then(|glyph| {
                        let icon = Icon::new(IconName::from_str(glyph).ok()?);
                        Some(
                            icon.size(IconSize::Small)
                                .when_some(playback.spin(), |icon, seconds| {
                                    ui::CommonAnimationExt::with_rotate_animation(icon, seconds)
                                })
                                .map(|icon| match style.icon_color() {
                                    Some(color) => icon.color(ui::Color::Custom(color)),
                                    None => icon,
                                }),
                        )
                    }))
                    .children(
                        children
                            .iter()
                            .map(|node| self.element(node, next, window, cx)),
                    );
                if let (
                    Some(kind @ (controls::Widget::Checkbox | controls::Widget::Toggle)),
                    Some(index),
                ) = (*widget, *callback)
                {
                    let state = if *checked {
                        ui::ToggleState::Selected
                    } else {
                        ui::ToggleState::Unselected
                    };
                    let handler = cx.listener(move |view, _: &ui::ToggleState, window, cx| {
                        view.element_event(index, generation, json!({"type":"click"}), window, cx);
                    });
                    let id = SharedString::from(key.clone());
                    let choice = if kind == controls::Widget::Checkbox {
                        ui::Checkbox::new(id, state)
                            .on_click(handler)
                            .into_any_element()
                    } else {
                        ui::Switch::new(id, state)
                            .on_click(handler)
                            .into_any_element()
                    };
                    return playback.wrap(element.child(choice));
                }
                if key.is_empty() {
                    return playback.wrap(element);
                }
                let element = element
                    .id(SharedString::from(key.clone()))
                    .map(|el| bindings.attach(el, key, &self.elements, generation, cx))
                    .when(callback.is_none(), |el| style.hover(el))
                    .when_some(style.active_bg, |el, color| {
                        el.active(|style| style.bg(color))
                    })
                    .when_some(style.focus_bg, |el, color| {
                        el.focus(|style| style.bg(color))
                    })
                    .when_some(hint.clone(), |element, hint| {
                        element.tooltip(ui::Tooltip::text(hint))
                    })
                    .when_some(*callback, |element, index| {
                        element
                            .tab_index(0)
                            .tab_stop(true)
                            .role(gpui::accesskit::Role::Button)
                            .cursor_pointer()
                            .when(widget.is_none() && style.rounded.is_none(), |element| {
                                element.rounded_md()
                            })
                            .map(|element| {
                                if widget.is_some()
                                    || style.bg.is_some()
                                    || style.hover_bg.is_some()
                                {
                                    return style.hover(element);
                                }
                                element
                                    .bg(cx.theme().colors().element_background)
                                    .hover(|style| style.bg(cx.theme().colors().element_hover))
                            })
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.element_event(
                                    index,
                                    generation,
                                    json!({"type":"click"}),
                                    window,
                                    cx,
                                );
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
                    });
                playback.wrap(element)
            }
        }
    }
}

impl Render for ModView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let visible = self.is_visible(window, cx);
        self.dirty |= self.visible != visible && self.topics.contains(Topic::Visibility);
        self.visible = visible;
        if self.dirty {
            self.dirty = false;
            self.authorized(cx);
            if let Some(script) = &self.script {
                let snapshot = self.snapshot(visible, window, cx);
                let metrics = self.elements.metrics();
                let result = script.render_with_metrics(&snapshot, &metrics);
                match result.and_then(|tree| {
                    self.mount_controls(&tree, window, cx)?;
                    Ok(tree)
                }) {
                    Ok(tree) => {
                        self.snapshot_generation += 1;
                        self.elements.reconcile(&tree);
                        if self.elements.has_scroll() {
                            let generation = self.snapshot_generation;
                            cx.on_next_frame(window, move |view, _, cx| {
                                if generation == view.snapshot_generation && metrics != view.elements.metrics() && view.elements.allow() {
                                    view.dirty = true;
                                    cx.notify();
                                }
                            });
                        }
                        self.tree = Some(tree);
                        self.sync_jobs(cx);
                        self.host_snapshots =
                            self.host_data(Some(window), cx, |topic| self.topics.contains(topic));
                        if self.topics.contains(Topic::Focus) {
                            self.observe_pane_focus(window, cx);
                        } else {
                            self.pane_focus_subscriptions.clear();
                            self.subscribed_panes.clear();
                        }
                    }
                    Err(error) => self.fail(error, cx),
                }
            }
        }
        self.elements.activation.get_or_insert_with(|| {
            cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active() {
                    view.end_drag(true, window, cx);
                }
            })
        });
        let weak = cx.weak_entity();
        v_flex()
            .track_focus(&self.focus)
            .id("jeg-mod-view")
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        window.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, window, cx| {
                            if phase == gpui::DispatchPhase::Capture
                                && e.button == gpui::MouseButton::Left
                            {
                                weak.update(cx, |view, cx| view.end_drag(false, window, cx))
                                    .ok();
                            }
                        });
                    },
                )
                .absolute(),
            )
            .key_context(keymap::context("UiMod", &self.definition.id))
            .map(|root| match self.surface {
                // A pane's size is fixed, so a wide view scrolls sideways too.
                Surface::Tab | Surface::Split => root.size_full().overflow_scroll(),
                Surface::Header => root.size_full().overflow_hidden(),
                _ => root.overflow_y_scroll(),
            })
            .on_key_down(cx.listener(|view, event, window, cx| view.key(event, window, cx)))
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
                root.child(self.element(tree, &mut 0, window, cx))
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
            .key_context(keymap::context("UiModModal", &self.view.read(cx).definition.id))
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

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn snapshot(
    definition: &Arc<Definition>,
    project: Option<&WeakEntity<Project>>,
    visible: bool,
    cx: &App,
) -> Value {
    let caller = Caller::Mod(definition);
    let project = project.and_then(WeakEntity::upgrade);
    json!({
        "visible": visible,
        "now": now_ms(),
        "host": commands::snapshots::collect(caller, project.as_ref().map(|p| p.read(cx)), None, cx, |_| true),
        "commands": commands::describe(caller),
    })
}

pub(super) use commands::cli as cli_command;
