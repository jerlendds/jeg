use super::{Caller, CommandError};
use crate::zed::ui_mods::catalog::{Permission, Surface};
use serde::Deserialize;
use serde_json::{Value, json};
use workspace::SplitDirection;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::zed::ui_mods) struct Request {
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
}

pub(super) enum Command {
    List,
    Snapshot(Option<String>),
    Help,
    Palette,
    Settings,
    Minimize,
    Maximize,
    Close,
    Restart,
    SetTitle(String),
    SetVisible(bool),
    FocusPane(Option<String>),
    OpenDiagnostics,
    Notify(String),
    OpenView(Surface, OpenArgs, SplitDirection),
    Layout(&'static str, Value),
}

#[derive(Clone, Copy)]
enum Args {
    None,
    Snapshot,
    Title,
    Visibility,
    Pane,
    Message,
    View(Surface),
    Layout(&'static str),
}

impl Args {
    fn schema(self) -> Value {
        let string = json!({ "type": "string" });
        let mut required = Vec::new();
        let properties = match self {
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
            Self::Pane => json!({ "paneId": string }),
            Self::Message => {
                required.push("message");
                json!({ "message": { "type": "string", "minLength": 1, "maxLength": 512 } })
            }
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
            Self::View(surface) => {
                let mut properties = json!({ "mod": string, "props": {} });
                if matches!(surface, Surface::Split | Surface::Tab) {
                    properties["paneId"] = string;
                }
                if surface == Surface::Split {
                    properties["direction"] = json!({ "enum": ["up", "down", "left", "right"] });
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
    spec("pane.focus", "", Some(P::FocusControl), A::Pane),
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
    mod_only(spec("notification.show", "", Some(P::Notify), A::Message)),
    spec("pane.split", "", Some(P::OpenView), A::View(Surface::Split)),
    spec("tab.open", "", Some(P::OpenView), A::View(Surface::Tab)),
    spec("modal.open", "", Some(P::OpenView), A::View(Surface::Modal)),
    spec(
        "overlay.open",
        "",
        Some(P::OpenView),
        A::View(Surface::Overlay),
    ),
];

impl Spec {
    fn argument_schema(&self, caller: Caller<'_>) -> Value {
        let mut schema = self.args.schema();
        if matches!(caller, Caller::User) && matches!(self.args, Args::View(_)) {
            schema["required"] = json!(["mod"]);
        }
        schema
    }

    fn allowed(&self, caller: Caller<'_>) -> bool {
        match caller {
            Caller::User => !self.mod_only,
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
        .filter(|spec| !spec.label.is_empty())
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
    Args::validate(&spec.argument_schema(caller), &request.args)?;
    let args = if request.args.is_null() {
        json!({})
    } else {
        request.args.clone()
    };
    let string = |name| args[name].as_str().map(str::to_owned);
    let bounded = |name, limit| {
        string(name)
            .filter(|value| {
                !value.trim().is_empty() && value.len() <= limit && !value.contains('\0')
            })
            .ok_or_else(CommandError::arguments)
    };
    Ok(match spec.id {
        "commands.list" => C::List,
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
        "pane.focus" => C::FocusPane(string("paneId")),
        "diagnostics.open" => C::OpenDiagnostics,
        "notification.show" => C::Notify(bounded("message", 512)?),
        _ => match spec.args {
            A::Layout(command) => C::Layout(command, args),
            A::View(Surface::Split) => {
                let split: SplitArgs =
                    serde_json::from_value(args).map_err(|_| CommandError::arguments())?;
                C::OpenView(
                    Surface::Split,
                    OpenArgs {
                        mod_id: split.mod_id,
                        pane_id: split.pane_id,
                        props: split.props,
                    },
                    split.direction.unwrap_or(SplitDirection::Right),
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
