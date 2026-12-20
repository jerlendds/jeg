pub(super) mod editor_api;
mod schema;
pub(super) mod snapshots;

pub(super) use schema::Request;

use super::{
    Definition, Mods, OpenContribution, Permission, Surface, open_view, panes, show_error,
};
use gpui::{
    Action, App, Context, Entity, EntityId, Focusable as _, SharedString, TaskExt as _, Window,
};
use schema::{Command, PaneCommand};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use workspace::{
    MultiWorkspace, Pane, Workspace,
    jeg_panes::{self, Refusal},
};

#[derive(Clone, Copy)]
pub(super) enum Caller<'a> {
    User,
    Mod(&'a Arc<Definition>),
}

impl Caller<'_> {
    fn allows(self, permission: Permission) -> bool {
        match self {
            Self::User => true,
            Self::Mod(definition) => definition.allows(permission),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct CommandError {
    code: &'static str,
    message: &'static str,
}

impl CommandError {
    pub(super) const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    pub(super) fn denied() -> Self {
        Self::new("permission_denied", "Command is not granted to this caller")
    }

    pub(super) fn arguments() -> Self {
        Self::new(
            "invalid_arguments",
            "Arguments do not match the command schema",
        )
    }

    pub(super) fn stale() -> Self {
        Self::new(
            "stale_context",
            "The originating view or workspace is no longer active in this window",
        )
    }

    pub(super) fn cancelled() -> Self {
        Self::new(
            "batch_cancelled",
            "An earlier command in this callback failed",
        )
    }

    pub(super) fn target() -> Self {
        Self::new("invalid_target", "The requested target is unavailable")
    }

    pub(super) fn response(result: Result<Value, Self>) -> Value {
        match result {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err(error) => json!({ "ok": false, "error": error }),
        }
    }
}

impl From<Refusal> for CommandError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Missing => Self::target(),
            Refusal::Alone => Self::new("unsupported", "This is the only pane"),
        }
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for CommandError {}

#[derive(Action, Clone, Debug, Deserialize, PartialEq)]
#[action(namespace = ui_mods)]
#[serde(deny_unknown_fields)]
/// Run an allowlisted Jeg host command using the current window.
pub(super) struct RunCommand {
    command: String,
    #[serde(default)]
    args: Value,
}

// GPUI derives the binding envelope from this schema. The registry supplies
// the command-specific argument schemas at runtime.
impl gpui::private::schemars::JsonSchema for RunCommand {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "JegHostCommand".into()
    }

    fn json_schema(
        _: &mut gpui::private::schemars::SchemaGenerator,
    ) -> gpui::private::schemars::Schema {
        gpui::private::schemars::json_schema!({
            "type": "object",
            "required": ["command"],
            "additionalProperties": false,
            "properties": { "command": { "type": "string" }, "args": {} }
        })
    }
}

pub(super) fn palette() -> impl Iterator<Item = (SharedString, Box<dyn Action>)> {
    schema::palette().map(|(command, title)| {
        (
            format!("jeg: {}", title.to_lowercase()).into(),
            RunCommand {
                command: command.into(),
                args: Value::Null,
            }
            .boxed_clone(),
        )
    })
}

pub(super) fn register(workspace: &mut Workspace) {
    workspace.register_action(|_, action: &RunCommand, window, cx| {
        let owner = cx.entity().downgrade();
        let request = Request {
            command: action.command.clone(),
            args: action.args.clone(),
            window_id: None,
            ticket: None,
        };
        window.defer(cx, move |window, cx| {
            let Some(workspace) = Workspace::for_window(window, cx) else {
                return;
            };
            if workspace.downgrade() != owner {
                return;
            }
            if let Err(error) = execute(Caller::User, request, &workspace, window, cx, None) {
                workspace.update(cx, |workspace, cx| show_error(workspace, error.into(), cx));
            }
        });
    });
}

pub(super) fn describe(caller: Caller<'_>) -> Value {
    schema::list(caller)
}

pub(super) fn check(caller: Caller<'_>, request: &Request) -> Result<(), CommandError> {
    schema::parse(caller, request).map(drop)
}

pub(super) fn id(entity: EntityId) -> String {
    entity.to_string()
}

fn resolve_pane(
    workspace: &Workspace,
    window: &Window,
    cx: &App,
    explicit: Option<&str>,
    default: Option<Entity<Pane>>,
) -> Result<Entity<Pane>, CommandError> {
    if !workspace::jeg_layout::editor_is_visible(workspace, cx) {
        return Err(CommandError::target());
    }
    match explicit {
        Some(id) => workspace
            .center_panes()
            .into_iter()
            .find(|pane| pane.entity_id().to_string() == id)
            .cloned(),
        None => default.or_else(|| snapshots::focused_center(workspace, window, cx).cloned()),
    }
    .ok_or_else(CommandError::target)
}

/// The pane that a mod's command means when it doesn't name one. None is the
/// focused pane.
fn default_pane(
    workspace: &Workspace,
    origin: Option<(EntityId, Surface)>,
    cx: &App,
) -> Result<Option<Entity<Pane>>, CommandError> {
    let Some((view, surface)) = origin else {
        return Ok(None);
    };
    match surface {
        Surface::Layout => Err(CommandError::target()),
        Surface::Tab | Surface::Split => workspace
            .center_panes()
            .into_iter()
            .find(|pane| pane.read(cx).items().any(|item| item.item_id() == view))
            .cloned()
            .map(Some)
            .ok_or_else(CommandError::stale),
        Surface::Header => jeg_panes::header_pane(workspace, view)
            .map(Some)
            .ok_or_else(CommandError::stale),
        // Never the pane that a focused block's terminal came from.
        Surface::Dock | Surface::Modal | Surface::Overlay
            if jeg_panes::block_is_focused(workspace) =>
        {
            Err(CommandError::target())
        }
        // Preserve the documented dock-to-editor placement.
        Surface::Dock | Surface::Modal | Surface::Overlay => Ok(workspace.last_center_pane()),
    }
}

fn run_on_pane(
    workspace: &mut Workspace,
    pane: Entity<Pane>,
    command: PaneCommand,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), Refusal> {
    match command {
        PaneCommand::Focus => window.focus(&pane.focus_handle(cx), cx),
        PaneCommand::Close => jeg_panes::close(workspace, &pane, window, cx)?,
        PaneCommand::Zoom => jeg_panes::zoom(workspace, &pane, window, cx)?,
        PaneCommand::Swap(direction) => {
            jeg_panes::swap_toward(workspace, &pane, direction, window, cx)?
        }
        PaneCommand::SwapWith(target) => {
            let target = workspace
                .center_panes()
                .into_iter()
                .find(|pane| id(pane.entity_id()) == target)
                .cloned()
                .ok_or(Refusal::Missing)?;
            jeg_panes::swap(workspace, &pane, &target, window, cx)?
        }
        PaneCommand::Rename(name) => jeg_panes::rename(workspace, &pane, &name, window, cx)?,
        PaneCommand::Resize(direction, amount) => {
            jeg_panes::resize(workspace, &pane, direction, gpui::px(amount), window, cx)?
        }
        PaneCommand::Split(..) => unreachable!("terminals are opened outside the workspace"),
    }
    Ok(())
}

pub(super) fn execute(
    caller: Caller<'_>,
    request: Request,
    owner: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut App,
    origin: Option<(EntityId, Surface)>,
) -> Result<Value, CommandError> {
    // Recheck on dequeue, never while gathering the request from the script.
    if let Caller::Mod(definition) = caller
        && !definition.still_authorized(paths::config_dir())
    {
        return Err(CommandError::denied());
    }
    let command = schema::parse(caller, &request)?;
    run(
        caller,
        command,
        request.window_id.as_deref(),
        owner,
        window,
        cx,
        origin,
    )
}

fn run(
    caller: Caller<'_>,
    command: Command,
    window_id: Option<&str>,
    owner: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut App,
    origin: Option<(EntityId, Surface)>,
) -> Result<Value, CommandError> {
    if window_id.is_some_and(|id| id != window.window_handle().window_id().as_u64().to_string()) {
        return Err(CommandError::target());
    }
    let workspace = owner.read(cx);
    match command {
        Command::Editor(action, args) => {
            if !caller.allows(Permission::ReadEditor) {
                return Err(CommandError::denied());
            }
            return editor_api::execute(
                action,
                args,
                origin.ok_or_else(CommandError::target)?.0,
                owner,
                window,
                cx,
            );
        }
        Command::Session(args) => super::chrome::change(owner, args, window, cx)?,
        Command::List => return Ok(describe(caller)),
        Command::CheckPrograms => super::programs::check(&workspace.project().clone(), cx)?,
        Command::Layout(command, args) => {
            return workspace::jeg_layout::execute(command, args, cx).map_err(|error| {
                log::warn!("Layout command failed: {error:#}");
                if error.is::<workspace::jeg_layout::options::Locked>() {
                    CommandError::new(
                        "field_locked",
                        "A selected layout option sets this field; change it in Settings > Look",
                    )
                } else {
                    CommandError::target()
                }
            });
        }
        Command::Snapshot(topic) => {
            let snapshots = snapshots::collect(
                caller,
                Some(workspace.project().read(cx)),
                Some((workspace, window)),
                cx,
                |_| true,
            );
            return snapshots::select(snapshots, topic.as_deref());
        }
        Command::Help => cx.open_url(super::super::DOCS_URL),
        Command::Palette => {
            if window.focused(cx).is_none() {
                return Err(CommandError::target());
            }
            owner.update(cx, |workspace, cx| {
                command_palette::CommandPalette::toggle(workspace, "", window, cx);
            });
        }
        Command::Native(action) => window.dispatch_action(action, cx),
        Command::Settings(path) => {
            let target = window
                .window_handle()
                .downcast::<MultiWorkspace>()
                .ok_or_else(CommandError::target)?;
            settings_ui::open_settings_editor(path, None, Some(target), cx);
        }
        Command::OpenDiagnostics => window.dispatch_action(diagnostics::Deploy.boxed_clone(), cx),
        Command::Minimize | Command::SetVisible(false) => {
            if !window.is_minimizable() {
                return Err(CommandError::new(
                    "unsupported",
                    "This window cannot be minimized",
                ));
            }
            window.minimize_window();
        }
        Command::SetVisible(true) => window.activate_window(),
        Command::Maximize => {
            if !window.is_resizable() || window.is_fullscreen() {
                return Err(CommandError::new(
                    "unsupported",
                    "This window cannot be maximized",
                ));
            }
            if !window.is_maximized() {
                window.zoom_window();
            }
        }
        Command::Close => {
            let root = window
                .root::<MultiWorkspace>()
                .flatten()
                .ok_or_else(CommandError::target)?;
            root.update(cx, |root, cx| {
                root.close_window(&workspace::CloseWindow, window, cx)
            });
        }
        Command::CloseView if matches!(origin, Some((_, Surface::Modal))) => {
            let modal = workspace
                .active_modal::<super::ModModal>(cx)
                .ok_or_else(CommandError::target)?;
            if Some(modal.read(cx).view.entity_id()) != origin.map(|(id, _)| id) {
                return Err(CommandError::target());
            }
            owner.update(cx, |ws, cx| ws.hide_modal(window, cx));
        }
        Command::CloseView => {
            let Some((item, Surface::Tab | Surface::Split)) = origin else {
                return Err(CommandError::new(
                    "unsupported",
                    "Only a modal, tab or split can close itself",
                ));
            };
            let pane = workspace
                .panes()
                .iter()
                .find(|pane| pane.read(cx).items().any(|open| open.item_id() == item))
                .cloned()
                .ok_or_else(CommandError::stale)?;
            pane.update(cx, |pane, cx| {
                pane.close_item_by_id(item, workspace::SaveIntent::Close, window, cx)
                    .detach_and_log_err(cx);
            });
        }
        Command::CloneMod(name, dest) => {
            let task = cx.background_executor().spawn(async move {
                super::packages::clone_mod(paths::config_dir(), &name, &dest)
            });
            owner.update(cx, |_, cx| {
                cx.spawn_in(window, async move |owner, cx| {
                    if let Err(error) = task.await {
                        let _ = owner.update(cx, |workspace, cx| show_error(workspace, error, cx));
                    }
                })
                .detach()
            });
        }
        Command::Mod(id) => {
            if let Caller::Mod(definition) = caller
                && definition.id != id
            {
                return Err(CommandError::denied());
            }
            let registry = cx.global::<Mods>().0.read(cx);
            let definition = registry.mods.get(&id).ok_or_else(CommandError::target)?;
            let surface = definition
                .manifest
                .commands
                .iter()
                .find_map(|entry| match entry.target {
                    super::catalog::Target::Open(surface) => Some(surface),
                    _ => None,
                })
                .unwrap_or(Surface::Overlay);
            let action = OpenContribution {
                id,
                surface,
                generation: registry.generation,
            };
            window.dispatch_action(Box::new(action), cx);
        }
        Command::Theme(name) => {
            let appearance = theme::ThemeRegistry::global(cx)
                .get(&name)
                .map_err(|_| CommandError::target())?
                .appearance;
            let fs = workspace.project().read(cx).fs().clone();
            if !workspace::jeg_layout::appearance::pick_theme(&name, appearance, cx) {
                let system = theme::SystemAppearance::global(cx).0;
                settings::update_settings_file(fs, cx, move |settings, _| {
                    theme_settings::set_theme(settings, name.clone(), appearance, system)
                });
            }
        }
        Command::Download => {
            let updater = auto_update::AutoUpdater::get(cx).ok_or_else(CommandError::target)?;
            let auto_update::AutoUpdateStatus::Available { version } = updater.read(cx).status()
            else {
                return Err(CommandError::target());
            };
            updater.update(cx, |u, cx| u.download_available(version, cx));
        }
        Command::Update => {
            let updater = auto_update::AutoUpdater::get(cx).ok_or_else(CommandError::target)?;
            if !updater.read(cx).status().is_updated() {
                return Err(CommandError::target());
            }
            cx.defer(workspace::reload);
        }
        Command::Reset => cx.defer(super::recovery::reset),
        Command::Restart => {
            // Let this window update finish before native reload visits the windows.
            cx.defer(workspace::reload);
        }
        Command::SetTitle(title) => window.set_window_title(&title),
        Command::Terminal(command, args) => {
            let views = panes::terminal_views(workspace, cx);
            let target = args["terminal"].as_str();
            let matches = |view: &Entity<terminal_view::TerminalView>| {
                target.is_none_or(|id| {
                    view.entity_id().to_string() == id
                        || id.strip_prefix("local/").is_some_and(|key| {
                            view.read(cx).terminal().read(cx).service_address.as_deref()
                                == Some(key)
                        })
                })
            };
            let view = views
                .iter()
                .find(|view| matches(view) && view.focus_handle(cx).is_focused(window))
                .or_else(|| target.and_then(|_| views.iter().find(|view| matches(view))));
            let Some(view) = view else {
                if command == "terminal.rows" {
                    return Ok(Value::Null);
                }
                return Err(CommandError::target());
            };
            return view
                .update(cx, |view, cx| view.jeg_command(command, &args, window, cx))
                .ok_or_else(CommandError::target);
        }
        Command::AgentChange(action, args) => {
            super::agents::change(owner, action, args, window, cx)?
        }
        Command::Agent(action, ids) => super::agents::navigate(owner, action, ids, window, cx)?,
        Command::FocusTerminal(terminal) => panes::focus_terminal(owner, &terminal, window, cx)?,
        Command::Go(direction) => owner.update(cx, |workspace, cx| {
            jeg_panes::go(workspace, direction, window, cx)
        })?,
        Command::Pane(target, command) => {
            let default = match target {
                Some(_) => None,
                None => default_pane(workspace, origin, cx)?,
            };
            let pane = resolve_pane(workspace, window, cx, target.as_deref(), default)?;
            if let PaneCommand::Split(launch) = command {
                panes::open_terminal(owner, pane, launch, window, cx)?;
            } else {
                owner.update(cx, |workspace, cx| {
                    run_on_pane(workspace, pane, command, window, cx)
                })?;
            }
        }
        Command::Privacy => return Ok(super::alerts::privacy()),
        Command::Feedback(message) => super::alerts::compose(owner, message, window, cx)?,
        Command::Notify(alert) => {
            let Caller::Mod(definition) = caller else {
                return Err(CommandError::denied());
            };
            super::alerts::show(alert, definition, owner, window, cx);
        }
        Command::CloseOverlay(id) => {
            let Caller::Mod(definition) = caller else {
                return Err(CommandError::denied());
            };
            let id = id
                .or_else(|| {
                    origin.and_then(|(id, surface)| {
                        (surface == Surface::Overlay).then(|| id.to_string())
                    })
                })
                .ok_or_else(CommandError::target)?;
            let layer = super::overlays::layer(workspace, cx).ok_or_else(CommandError::target)?;
            if !layer.update(cx, |layer, cx| {
                layer.close(&definition.id, &id, origin.map(|o| o.0), window, cx)
            }) {
                return Err(CommandError::target());
            }
        }
        Command::OpenView(surface, mut args, direction) => {
            if surface == Surface::Overlay {
                // User commands name the owner. In a mod the owner is implicit,
                // so an explicit mod and a layout would specify two bodies.
                if args.options.layout.is_some()
                    && (!args.props.is_null()
                        || (matches!(caller, Caller::Mod(_)) && args.mod_id.is_some()))
                {
                    return Err(CommandError::arguments());
                }
                if matches!(caller, Caller::Mod(_)) {
                    args.options.target = args.mod_id.take();
                }
            }
            if !args.options.valid() {
                return Err(CommandError::arguments());
            }
            let mut mod_id = match caller {
                Caller::Mod(definition) => {
                    if args.mod_id.is_some_and(|id| id != definition.id) {
                        return Err(CommandError::denied());
                    }
                    definition.id.clone()
                }
                Caller::User => args.mod_id.ok_or_else(CommandError::arguments)?,
            };
            // Only the bundled shell and explicit user requests can select a
            // different modal provider. Ordinary mods remain self-only.
            if surface == Surface::Modal {
                let requested = if mod_id == super::chrome::ID {
                    super::chrome::SLOTS.iter().find_map(|(name, region)| {
                        (args.props["region"] == *region).then_some(*name)
                    })
                } else if matches!(caller, Caller::User) {
                    Some(mod_id.as_str())
                } else {
                    None
                };
                if let Some(name) = requested
                    && let Some(stock) = super::chrome::stock_props(name, &args.props)
                {
                    if cx.global::<Mods>().0.read(cx).mods.get(name)
                        .is_some_and(|d| d.source.is_some() && d.still_authorized(paths::config_dir()))
                    {
                        mod_id = name.to_owned();
                    } else {
                        mod_id = super::chrome::ID.to_owned();
                        args.props = stock;
                    }
                }
            }
            let pane = if matches!(surface, Surface::Split | Surface::Tab) {
                // A composition copy targets its own center pane, even if focus
                // changed while queued. A detached copy never targets another pane.
                let default = match args.pane_id {
                    Some(_) => None,
                    None => default_pane(workspace, origin, cx)?,
                };
                Some(resolve_pane(
                    workspace,
                    window,
                    cx,
                    args.pane_id.as_deref(),
                    default,
                )?)
            } else {
                None
            };
            let generation = cx.global::<Mods>().0.read(cx).generation;
            let id = owner
                .update(cx, |workspace, cx| {
                    open_view(
                        OpenContribution {
                            id: mod_id,
                            surface,
                            generation,
                        },
                        args.props,
                        direction,
                        pane,
                        args.options,
                        workspace,
                        window,
                        cx,
                    )
                })
                .map_err(|_| {
                    CommandError::new("open_failed", "The requested mod view could not be opened")
                })?;
            if surface == Surface::Overlay {
                return Ok(json!({"accepted":true,"id":id.to_string()}));
            }
        }
    }
    Ok(json!({ "accepted": true }))
}

pub(in crate::zed) fn cli(
    command: String,
    args_json: Option<String>,
    window_id: Option<String>,
    cx: &mut App,
) -> (String, bool) {
    let result = (|| {
        let args = match args_json {
            None => Value::Null,
            Some(args) if args.len() <= 64 * 1024 => {
                serde_json::from_str(&args).map_err(|_| CommandError::arguments())?
            }
            Some(_) => return Err(CommandError::arguments()),
        };
        let request = Request {
            command,
            args,
            window_id,
            ticket: None,
        };
        let command = schema::parse(Caller::User, &request)?;
        if matches!(command, Command::List) && request.window_id.is_none() {
            return Ok(describe(Caller::User));
        }
        let selected = match &request.window_id {
            Some(id) => cx
                .windows()
                .into_iter()
                .find(|window| window.window_id().as_u64().to_string() == *id),
            None => cx.active_window(),
        }
        .ok_or_else(CommandError::target)?;
        selected
            .update(cx, |_, window, cx| {
                let owner = Workspace::for_window(window, cx).ok_or_else(CommandError::target)?;
                run(
                    Caller::User,
                    command,
                    request.window_id.as_deref(),
                    &owner,
                    window,
                    cx,
                    None,
                )
            })
            .map_err(|_| CommandError::target())?
    })();
    let ok = result.is_ok();
    (CommandError::response(result).to_string(), ok)
}

pub(super) fn literal(command: &str, text: &str) -> Result<Value, CommandError> {
    schema::literal(command, text)
}

pub(super) fn binding(request: Request, caller: Caller<'_>) -> anyhow::Result<Box<dyn Action>> {
    // Use menu action identities where the host commands have native equivalents.
    Ok(match schema::parse(caller, &request)? {
        Command::Palette => Box::new(zed_actions::command_palette::Toggle),
        Command::Native(action) => action,
        Command::Settings(None) => Box::new(zed_actions::OpenSettings),
        _ => Box::new(RunCommand {
            command: request.command,
            args: request.args,
        }),
    })
}

#[test]
fn settings_uses_the_native_palette_entry_and_shortcut() {
    assert!(schema::palette().all(|(id, _)| id != "app.settings"));
    let request = Request {
        command: "app.settings".into(),
        args: Value::Null,
        window_id: None,
        ticket: None,
    };
    let action = binding(request, Caller::User).unwrap();
    assert_eq!(action.name(), "zed::OpenSettings");
    assert_eq!(
        command_palette::humanize_action_name(action.name()),
        "jeg: open settings"
    );
}
