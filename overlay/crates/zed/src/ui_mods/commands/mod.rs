mod schema;
pub(super) mod snapshots;

pub(super) use schema::Request;

use super::{
    Definition, ModView, Mods, OpenContribution, Permission, Surface, open_view, show_error,
};
use gpui::{Action, App, Entity, EntityId, Focusable as _, SharedString, Window};
use schema::Command;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use workspace::{MultiWorkspace, Pane, Toast, Workspace, notifications::NotificationId};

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
    const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    fn denied() -> Self {
        Self::new("permission_denied", "Command is not granted to this caller")
    }

    fn arguments() -> Self {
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

    fn target() -> Self {
        Self::new("invalid_target", "The requested target is unavailable")
    }

    pub(super) fn response(result: Result<Value, Self>) -> Value {
        match result {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err(error) => json!({ "ok": false, "error": error }),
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
            format!("Jeg: {title}").into(),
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
        Command::List => return Ok(describe(caller)),
        Command::Layout(command, args) => {
            return workspace::jeg_layout::execute(command, args, cx).map_err(|error| {
                log::warn!("Layout command failed: {error:#}");
                CommandError::target()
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
        Command::Settings => {
            let target = window
                .window_handle()
                .downcast::<MultiWorkspace>()
                .ok_or_else(CommandError::target)?;
            settings_ui::open_settings_editor(None, None, Some(target), cx);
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
        Command::Restart => {
            // Let this window update finish before native reload visits the windows.
            cx.defer(workspace::reload);
        }
        Command::SetTitle(title) => window.set_window_title(&title),
        Command::FocusPane(target) => {
            if target.is_none() && matches!(origin, Some((_, Surface::Layout))) {
                return Err(CommandError::target());
            }
            let pane = resolve_pane(workspace, window, cx, target.as_deref(), None)?;
            window.focus(&pane.focus_handle(cx), cx);
        }
        Command::Notify(message) => {
            let Caller::Mod(definition) = caller else {
                return Err(CommandError::denied());
            };
            owner.update(cx, |workspace, cx| {
                workspace.show_toast(
                    Toast::new(
                        NotificationId::composite::<ModView>(definition.id.clone()),
                        format!("{}: {message}", definition.manifest.name),
                    )
                    .autohide(),
                    cx,
                )
            });
        }
        Command::OpenView(surface, args, direction) => {
            let mod_id = match caller {
                Caller::Mod(definition) => {
                    if args.mod_id.is_some_and(|id| id != definition.id) {
                        return Err(CommandError::denied());
                    }
                    definition.id.clone()
                }
                Caller::User => args.mod_id.ok_or_else(CommandError::arguments)?,
            };
            let pane = if matches!(surface, Surface::Split | Surface::Tab) {
                // A composition copy targets its own center pane, even if focus
                // changed while queued. A detached copy never targets another pane.
                let default = if args.pane_id.is_some() {
                    None
                } else if matches!(origin, Some((_, Surface::Layout))) {
                    return Err(CommandError::target());
                } else if let Some((item, Surface::Tab | Surface::Split)) = origin {
                    Some(
                        workspace
                            .center_panes()
                            .into_iter()
                            .find(|pane| {
                                pane.read(cx)
                                    .items()
                                    .any(|candidate| candidate.item_id() == item)
                            })
                            .cloned()
                            .ok_or_else(CommandError::stale)?,
                    )
                } else if matches!(
                    origin,
                    Some((_, Surface::Dock | Surface::Modal | Surface::Overlay))
                ) {
                    // Preserve the documented dock-to-editor placement.
                    workspace.last_center_pane()
                } else {
                    None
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
            owner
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
                        workspace,
                        window,
                        cx,
                    )
                })
                .map_err(|_| {
                    CommandError::new("open_failed", "The requested mod view could not be opened")
                })?;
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
