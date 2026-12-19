use super::{Caller, CommandError};
use crate::zed::mods::catalog::{Permission, Surface};
use serde::Deserialize;
use serde_json::{Value, json};
use workspace::SplitDirection;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::zed::mods) struct Request {
    pub command: String,
    #[serde(default)]
    pub args: Value,
    #[serde(default, rename = "windowId")]
    pub window_id: Option<String>,
    // Only the JS bridge uses a ticket to resolve an asynchronous result.
    #[serde(default)]
    pub ticket: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OpenArgs {
    #[serde(default)]
    pub options: super::super::overlays::Options,
    #[serde(rename = "mod")]
    pub mod_id: Option<String>,
    #[serde(rename = "paneId")]
    pub pane_id: Option<String>,
    #[serde(default)]
    pub props: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SplitArgs {
    #[serde(rename = "mod")]
    mod_id: Option<String>,
    #[serde(rename = "paneId")]
    pane_id: Option<String>,
    #[serde(default)]
    props: Value,
    direction: Option<SplitDirection>,
    argv: Option<Vec<String>>,
    launcher: Option<String>,
}

pub(super) enum Command {
    List,
    CheckPrograms,
    Snapshot(Option<String>),
    Help,
    Palette,
    Settings,
    Minimize,
    Maximize,
    Close,
    Restart,
    CloseView,
    CloseOverlay(String),
    SetTitle(String),
    SetVisible(bool),
    Pane(Option<String>, PaneCommand),
    Session(Value),
    AgentChange(&'static str, Value),
    Agent(Option<terminal::jeg_agents::Navigation>, Vec<String>),
    FocusTerminal(String),
    Terminal(&'static str, Value),
    Go(SplitDirection),
    OpenDiagnostics,
    Notify(super::super::alerts::Alert),
    Privacy,
    Feedback,
    OpenView(Surface, OpenArgs, SplitDirection),
    Layout(&'static str, Value),
}

/// What to do with one pane.
pub(super) enum PaneCommand {
    Focus,
    Close,
    Zoom,
    Swap(SplitDirection),
    SwapWith(String),
    Rename(String),
    Resize(SplitDirection, f32),
    Split(SplitDirection, Vec<String>, Option<String>),
}

#[derive(Clone, Copy)]
enum Args {
    Session,
    None,
    Agent(&'static str),
    Snapshot,
    Title,
    Visibility,
    Pane,
    Focus,
    Terminal(&'static str),
    Go,
    Swap,
    Rename,
    Resize,
    Message,
    View(Surface),
    OverlayId,
    Layout(&'static str),
}

impl Args {
    fn schema(self) -> Value {
        let string = json!({ "type": "string" });
        let direction = json!({ "enum": ["up", "down", "left", "right"] });
        let mut required = Vec::new();
        let properties = match self {
            Self::Session => {
                required.push("action");
                json!({"action":{"enum":["newSpace","newTab","select","rename","move","files","changes"]},"id":string,"name":string,"index":{"type":"number"}})
            }
            Self::Agent(field) => {
                required.push(field);
                match field {
                    "pinned" => {
                        required.push("address");
                        json!({"address":string,"pinned":{"type":"boolean"}})
                    }
                    "label" => {
                        required.push("address");
                        json!({"address":string,"label":{"type":"string","maxLength":128}})
                    }
                    "addresses" => {
                        json!({"addresses":{"type":"array","items":string,"maxItems":4096}})
                    }
                    "index" => json!({"index":{"type":"number","minimum":1}}),
                    _ => json!({"address":string}),
                }
            }
            Self::None => json!({}),
            Self::Snapshot => json!({ "topic": string }),
            Self::Title => {
                required.push("title");
                json!({ "title": { "type": "string", "minLength": 1, "maxLength": 256 } })
            }
            Self::Visibility => {
                required.push("visible");
                json!({ "visible": { "type": "boolean" } })
            }
            Self::Pane => json!({ "pane": string, "paneId": string }),
            Self::Focus => json!({ "pane": string, "paneId": string, "terminal": string }),
            Self::Terminal(action) => {
                required.push("terminal");
                let mut fields = json!({"terminal":string});
                match action {
                    "scroll" => {
                        required.push("lines");
                        fields["lines"] = json!({"type":"number"});
                    }
                    "select" => {
                        required.extend(["anchor", "head"]);
                        fields["anchor"] = json!({"type":"array"});
                        fields["head"] = json!({"type":"array"});
                        fields["unit"] = json!({"enum":["cell","word","line"]});
                    }
                    "search" => {
                        fields["query"] = string;
                        fields["reverse"] = json!({"type":"boolean"});
                    }
                    "paste" => {
                        required.push("text");
                        fields["text"] = string;
                    }
                    "key" | "motion" => {
                        required.push("key");
                        fields["key"] = string;
                    }
                    "style" => {
                        required.push("style");
                        fields["style"] = json!({"type":"object"});
                    }
                    _ => {}
                }
                fields
            }
            Self::Go => {
                required.push("direction");
                json!({ "direction": direction })
            }
            Self::Swap => json!({
                "pane": string, "paneId": string, "direction": direction, "target": string
            }),
            Self::Rename => {
                required.push("name");
                json!({ "pane": string, "paneId": string,
                    "name": { "type": "string", "maxLength": 80 } })
            }
            Self::Resize => {
                required.push("direction");
                json!({ "pane": string, "paneId": string, "direction": direction,
                    "px": { "type": "number", "exclusiveMinimum": 0, "maximum": 10_000 } })
            }
            Self::Message => super::super::alerts::schema(),
            Self::Layout(command) => match command {
                "layout.list" => json!({}),
                "layout.set" => {
                    required.push("layout");
                    json!({"name": string, "layout": {"type": "object"}})
                }
                "layout.show" | "layout.hide" | "layout.toggle" => {
                    required.push("id");
                    json!({"id": string})
                }
                "layout.resize" => {
                    required.push("id");
                    json!({"id": string, "px": {"type": "number"}, "weight": {"type": "number"}})
                }
                "layout.select" => {
                    required.extend(["stack", "child"]);
                    json!({"stack": string, "child": string})
                }
                "layout.clone" => json!({"name": string, "as": string}),
                _ => json!({"name": string}),
            },
            Self::OverlayId => {
                required.push("id");
                json!({"id":string})
            }
            Self::View(surface) => {
                let mut properties = json!({ "mod": string, "props": {} });
                if surface == Surface::Overlay {
                    properties["options"] = json!({"type":"object","additionalProperties":false,"properties":{
                        "kind":{"enum":["overlay","popup","dialog","window"]},"anchor":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2},
                        "key":{"type":"string","maxLength":96},"frameless":{"type":"boolean"},"reopen":{"type":"boolean"}
                    }});
                }
                if matches!(surface, Surface::Split | Surface::Tab) {
                    properties["pane"] = string.clone();
                    properties["paneId"] = string.clone();
                }
                if surface == Surface::Split {
                    properties["direction"] = direction;
                    properties["launcher"] = string.clone();
                    properties["argv"] =
                        json!({ "type": "array", "items": string, "maxItems": 256 });
                }
                properties
            }
        };
        json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
    }

    fn validate(schema: &Value, args: &Value) -> Result<(), CommandError> {
        if args.is_null() && schema["required"].as_array().is_some_and(Vec::is_empty) {
            return Ok(());
        }
        let fields = args.as_object().ok_or_else(CommandError::arguments)?;
        let required = schema["required"].as_array().unwrap();
        if !required
            .iter()
            .all(|name| fields.contains_key(name.as_str().unwrap()))
        {
            return Err(CommandError::arguments());
        }
        for (name, value) in fields {
            let Some(property) = schema["properties"].get(name) else {
                return Err(CommandError::arguments());
            };
            if property["enum"]
                .as_array()
                .is_some_and(|choices| !choices.contains(value))
            {
                return Err(CommandError::arguments());
            }
            match property["type"].as_str() {
                Some("string") if !value.is_string() => return Err(CommandError::arguments()),
                Some("boolean") if !value.is_boolean() => return Err(CommandError::arguments()),
                Some("object") if !value.is_object() => return Err(CommandError::arguments()),
                Some("array") if !value.is_array() => return Err(CommandError::arguments()),
                Some("number") if !value.is_number() => return Err(CommandError::arguments()),
                _ => {}
            }
        }
        Ok(())
    }
}

struct Spec {
    id: &'static str,
    label: &'static str,
    permission: Option<Permission>,
    mod_only: bool,
    args: Args,
    result: &'static str,
}

const fn spec(
    id: &'static str,
    label: &'static str,
    permission: Option<Permission>,
    args: Args,
) -> Spec {
    Spec {
        id,
        label,
        permission,
        mod_only: false,
        args,
        result: "accepted",
    }
}

const fn mod_only(mut command: Spec) -> Spec {
    command.mod_only = true;
    command
}

use Args as A;
use Permission as P;

const SPECS: &[Spec] = &[
    Spec {
        result: "schemas",
        ..spec("commands.list", "", None, A::None)
    },
    Spec {
        result: "snapshot",
        ..spec("host.snapshot", "", None, A::Snapshot)
    },
    spec("app.help", "Open Help", Some(P::AppControl), A::None),
    spec("app.palette", "", Some(P::AppControl), A::None),
    spec(
        "app.settings",
        "Open Settings",
        Some(P::AppControl),
        A::None,
    ),
    spec(
        "window.minimize",
        "Minimize Window",
        Some(P::WindowControl),
        A::None,
    ),
    spec(
        "window.maximize",
        "Maximize Window",
        Some(P::WindowControl),
        A::None,
    ),
    spec(
        "window.close",
        "Close Window",
        Some(P::WindowControl),
        A::None,
    ),
    spec(
        "window.restart",
        "Restart Jeg",
        Some(P::WindowControl),
        A::None,
    ),
    spec("window.set_title", "", Some(P::WindowControl), A::Title),
    spec(
        "window.set_visible",
        "",
        Some(P::WindowControl),
        A::Visibility,
    ),
    Spec {
        result: "snapshot",
        ..spec(
            "terminal.snapshot",
            "",
            Some(P::ReadTerminal),
            A::Terminal("snapshot"),
        )
    },
    spec(
        "terminal.scroll",
        "",
        Some(P::ControlTerminal),
        A::Terminal("scroll"),
    ),
    spec(
        "terminal.select",
        "",
        Some(P::ControlTerminal),
        A::Terminal("select"),
    ),
    spec(
        "terminal.search",
        "",
        Some(P::ControlTerminal),
        A::Terminal("search"),
    ),
    spec(
        "terminal.motion",
        "",
        Some(P::ControlTerminal),
        A::Terminal("motion"),
    ),
    spec(
        "terminal.menu",
        "",
        Some(P::ControlTerminal),
        A::Terminal("menu"),
    ),
    spec(
        "terminal.style",
        "",
        Some(P::ControlTerminal),
        A::Terminal("style"),
    ),
    spec(
        "terminal.paste",
        "",
        Some(P::TerminalInput),
        A::Terminal("paste"),
    ),
    spec(
        "terminal.key",
        "",
        Some(P::TerminalInput),
        A::Terminal("key"),
    ),
    spec(
        "terminal.copy",
        "",
        Some(P::TerminalCopy),
        A::Terminal("copy"),
    ),
    spec(
        "agent.pin",
        "",
        Some(P::ControlTerminal),
        A::Agent("pinned"),
    ),
    spec(
        "agent.label",
        "",
        Some(P::ControlTerminal),
        A::Agent("label"),
    ),
    spec("session.change", "", Some(P::ControlSessions), A::Session),
    spec("agent.keep", "", Some(P::OpenTerminal), A::Agent("address")),
    spec("agent.peek", "", Some(P::FocusControl), A::Agent("address")),
    spec(
        "agent.focus",
        "",
        Some(P::FocusControl),
        A::Agent("address"),
    ),
    spec("agent.next", "", Some(P::FocusControl), A::None),
    spec("agent.prev", "", Some(P::FocusControl), A::None),
    spec("agent.select", "", Some(P::FocusControl), A::Agent("index")),
    spec(
        "agent.order",
        "",
        Some(P::FocusControl),
        A::Agent("addresses"),
    ),
    spec("pane.focus", "", Some(P::FocusControl), A::Focus),
    spec("pane.go", "", Some(P::FocusControl), A::Go),
    spec("pane.close", "Close Pane", Some(P::ControlPanes), A::Pane),
    spec("pane.zoom", "Zoom Pane", Some(P::ControlPanes), A::Pane),
    spec("pane.swap", "", Some(P::ControlPanes), A::Swap),
    spec("pane.rename", "", Some(P::ControlPanes), A::Rename),
    spec("pane.resize", "", Some(P::ControlPanes), A::Resize),
    spec(
        "diagnostics.open",
        "Open Diagnostics",
        Some(P::OpenDiagnostics),
        A::None,
    ),
    Spec {
        result: "layout_catalog",
        ..spec(
            "layout.list",
            "",
            Some(P::ReadLayout),
            A::Layout("layout.list"),
        )
    },
    spec(
        "layout.switch",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.switch"),
    ),
    spec(
        "layout.set",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.set"),
    ),
    spec(
        "layout.select",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.select"),
    ),
    spec(
        "layout.show",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.show"),
    ),
    spec(
        "layout.hide",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.hide"),
    ),
    spec(
        "layout.toggle",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.toggle"),
    ),
    spec(
        "layout.resize",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.resize"),
    ),
    spec(
        "layout.clone",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.clone"),
    ),
    spec(
        "layout.reset",
        "",
        Some(P::WriteLayout),
        A::Layout("layout.reset"),
    ),
    mod_only(spec("view.close", "", None, A::None)),
    mod_only(Spec {
        result: "snapshot",
        ..spec("privacy.status", "", None, A::None)
    }),
    mod_only(spec("feedback.open", "", Some(P::Feedback), A::None)),
    mod_only(spec("notification.show", "", Some(P::Notify), A::Message)),
    spec("programs.check", "", Some(P::OpenTerminal), A::None),
    spec("pane.split", "", Some(P::OpenView), A::View(Surface::Split)),
    spec("tab.open", "", Some(P::OpenView), A::View(Surface::Tab)),
    spec("modal.open", "", Some(P::OpenView), A::View(Surface::Modal)),
    mod_only(spec("overlay.close", "", Some(P::OpenView), A::OverlayId)),
    Spec {
        result: "overlay",
        ..spec(
            "overlay.open",
            "",
            Some(P::OpenView),
            A::View(Surface::Overlay),
        )
    },
];

impl Spec {
    fn argument_schema(&self, caller: Caller<'_>) -> Value {
        let mut schema = self.args.schema();
        if matches!(self.args, Args::Message) && !caller.allows(P::OpenDiagnostics) {
            schema["properties"].as_object_mut().unwrap().remove("action");
        }
        let needs_mod = matches!(self.args, Args::View(surface) if surface != Surface::Split);
        if matches!(caller, Caller::User) && needs_mod {
            schema["required"] = json!(["mod"]);
        }
        schema
    }

    fn allowed(&self, caller: Caller<'_>) -> bool {
        match caller {
            Caller::User => !self.mod_only,
            // A split opens a terminal or a mod, which `parse` tells apart.
            Caller::Mod(definition) if self.id == "pane.split" => {
                definition.allows(P::OpenView) || definition.allows(P::OpenTerminal)
            }
            Caller::Mod(definition) => self.permission.is_none_or(|grant| definition.allows(grant)),
        }
    }
}

pub(super) fn list(caller: Caller<'_>) -> Value {
    Value::Array(SPECS.iter().filter(|spec| spec.allowed(caller)).map(|spec| {
        json!({ "id": spec.id, "title": spec.label, "args": spec.argument_schema(caller), "result": spec.result })
    }).collect())
}

pub(super) fn palette() -> impl Iterator<Item = (&'static str, &'static str)> {
    SPECS
        .iter()
        // The native OpenSettings entry already carries the user's shortcut.
        // Keep the host command available to mods, bindings and the CLI.
        .filter(|spec| !spec.label.is_empty() && spec.id != "app.settings")
        .map(|spec| (spec.id, spec.label))
}

pub(super) fn parse(caller: Caller<'_>, request: &Request) -> Result<Command, CommandError> {
    use Command as C;
    let spec = SPECS
        .iter()
        .find(|spec| spec.id == request.command)
        .ok_or(CommandError::new("unknown_command", "Unknown host command"))?;
    if !spec.allowed(caller) {
        return Err(CommandError::denied());
    }
    let schema = spec.argument_schema(caller);
    let mut args = request.args.clone();
    if let Some(fields) = args.as_object_mut() {
        // For targets, null means omitted.
        for target in ["pane", "paneId", "target", "terminal"] {
            if schema["properties"].get(target).is_some()
                && fields.get(target) == Some(&Value::Null)
            {
                fields.remove(target);
            }
        }
    }
    Args::validate(&schema, &args)?;
    if args.is_null() {
        args = json!({});
    }
    // `pane` is the shorter spelling of `paneId`.
    if schema["properties"].get("pane").is_some()
        && let Some(pane) = args.as_object_mut().and_then(|args| args.remove("pane"))
    {
        if args.get("paneId").is_some_and(|id| *id != pane) {
            return Err(CommandError::arguments());
        }
        args["paneId"] = pane;
    }
    let string = |name| args[name].as_str().map(str::to_owned);
    let bounded = |name, limit| {
        string(name)
            .filter(|value| {
                !value.trim().is_empty() && value.len() <= limit && !value.contains('\0')
            })
            .ok_or_else(CommandError::arguments)
    };
    let direction = || {
        args.get("direction")
            .map(|value| {
                serde_json::from_value::<SplitDirection>(value.clone())
                    .map_err(|_| CommandError::arguments())
            })
            .transpose()
    };
    let required_direction = || direction()?.ok_or_else(CommandError::arguments);
    let pane = |command| C::Pane(string("paneId"), command);
    use terminal::jeg_agents::Navigation;
    Ok(match spec.id {
        "session.change" => C::Session(args),
        "agent.pin" | "agent.label" | "agent.peek" | "agent.keep" => {
            bounded("address", 256)?;
            C::AgentChange(spec.id, args.clone())
        }
        "agent.focus" => C::Agent(Some(Navigation::Focus(bounded("address", 256)?)), vec![]),
        "agent.next" => C::Agent(Some(Navigation::Next), vec![]),
        "agent.prev" => C::Agent(Some(Navigation::Prev), vec![]),
        "agent.select" => {
            let index = args["index"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(CommandError::arguments)?;
            C::Agent(Some(Navigation::Select(index)), vec![])
        }
        "agent.order" => {
            let ids = args["addresses"]
                .as_array()
                .filter(|ids| ids.len() <= 4096)
                .ok_or_else(CommandError::arguments)?;
            let ids = ids
                .iter()
                .map(|v| {
                    v.as_str()
                        .filter(|s| !s.is_empty() && s.len() <= 256)
                        .map(str::to_owned)
                        .ok_or_else(CommandError::arguments)
                })
                .collect::<Result<_, _>>()?;
            C::Agent(None, ids)
        }
        "commands.list" => C::List,
        "programs.check" => C::CheckPrograms,
        "host.snapshot" => C::Snapshot(string("topic")),
        "app.help" => C::Help,
        "app.palette" => C::Palette,
        "app.settings" => C::Settings,
        "window.minimize" => C::Minimize,
        "window.maximize" => C::Maximize,
        "window.close" => C::Close,
        "window.restart" => C::Restart,
        "window.set_title" => C::SetTitle(bounded("title", 256)?),
        "window.set_visible" => C::SetVisible(args["visible"].as_bool().unwrap()),
        id if matches!(spec.args, Args::Terminal(_)) => C::Terminal(id, args),
        "pane.focus" => match (string("terminal"), string("paneId")) {
            (Some(_), Some(_)) => return Err(CommandError::arguments()),
            (Some(terminal), None) => C::FocusTerminal(terminal),
            (None, _) => pane(PaneCommand::Focus),
        },
        "pane.go" => C::Go(required_direction()?),
        "pane.close" => pane(PaneCommand::Close),
        "pane.zoom" => pane(PaneCommand::Zoom),
        "pane.swap" => match (direction()?, string("target")) {
            (Some(direction), None) => pane(PaneCommand::Swap(direction)),
            (None, Some(target)) => pane(PaneCommand::SwapWith(target)),
            _ => return Err(CommandError::arguments()),
        },
        "pane.rename" => {
            let name = string("name").unwrap_or_default();
            if name.chars().count() > 80 || name.chars().any(char::is_control) {
                return Err(CommandError::arguments());
            }
            pane(PaneCommand::Rename(name))
        }
        "pane.resize" => {
            let amount = args.get("px").map_or(Some(40.), Value::as_f64);
            let amount = amount
                .filter(|amount| *amount > 0. && *amount <= 10_000.)
                .ok_or_else(CommandError::arguments)?;
            pane(PaneCommand::Resize(required_direction()?, amount as f32))
        }
        "view.close" => C::CloseView,
        "overlay.close" => C::CloseOverlay(bounded("id", 64)?),
        "diagnostics.open" => C::OpenDiagnostics,
        "notification.show" => C::Notify(super::super::alerts::Alert::parse(args, caller)?),
        "privacy.status" => C::Privacy,
        "feedback.open" => C::Feedback,
        _ => match spec.args {
            A::Layout(command) => C::Layout(command, args),
            A::View(Surface::Split) => {
                let split: SplitArgs =
                    serde_json::from_value(args).map_err(|_| CommandError::arguments())?;
                let direction = split.direction.unwrap_or(SplitDirection::Right);
                // Props alone are for another copy of the calling mod.
                let is_mod = split.mod_id.is_some() || !split.props.is_null();
                let grant = if is_mod { P::OpenView } else { P::OpenTerminal };
                if !caller.allows(grant) {
                    return Err(CommandError::denied());
                }
                if split.launcher.is_some() && (is_mod || split.argv.is_some()) {
                    return Err(CommandError::arguments());
                }
                if !is_mod {
                    let argv = split.argv.unwrap_or_default();
                    let is_valid = argv.len() <= 256
                        && argv.first().is_none_or(|program| !program.is_empty())
                        && !argv.iter().any(|argument| argument.contains('\0'));
                    if !is_valid {
                        return Err(CommandError::arguments());
                    }
                    return Ok(C::Pane(
                        split.pane_id,
                        PaneCommand::Split(direction, argv, split.launcher),
                    ));
                }
                if split.argv.is_some() {
                    return Err(CommandError::arguments());
                }
                C::OpenView(
                    Surface::Split,
                    OpenArgs {
                        options: Default::default(),
                        mod_id: split.mod_id,
                        pane_id: split.pane_id,
                        props: split.props,
                    },
                    direction,
                )
            }
            A::View(surface) => C::OpenView(
                surface,
                serde_json::from_value(args).map_err(|_| CommandError::arguments())?,
                SplitDirection::Right,
            ),
            _ => unreachable!("registry entry without a dispatcher"),
        },
    })
}

pub(super) fn literal(command: &str, text: &str) -> Result<Value, CommandError> {
    let spec = SPECS
        .iter()
        .find(|s| s.id == command)
        .ok_or_else(CommandError::arguments)?;
    let schema = spec.argument_schema(Caller::User);
    let properties = &schema["properties"];
    let field = schema["required"][0]
        .as_str()
        .or_else(|| {
            ["name", "pane", "mod", "topic"]
                .into_iter()
                .find(|name| properties.get(name).is_some())
        })
        .ok_or_else(CommandError::arguments)?;
    Ok(json!({(field): text}))
}
