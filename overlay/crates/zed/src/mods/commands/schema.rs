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
    Editor(&'static str, Value),
    List,
    CheckPrograms,
    Snapshot(Option<String>),
    Help,
    Palette,
    Settings(Option<&'static str>),
    Native(Box<dyn gpui::Action>),
    Minimize,
    Maximize,
    Close,
    Restart,
    Reset,
    Download,
    Update,
    Theme(String),
    Mod(String),
    CloneMod(String, String),
    CloseView,
    CloseOverlay(Option<String>),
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
    Feedback(String),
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
    Split(super::panes::TerminalLaunch),
}

#[derive(Clone, Copy)]
enum Args {
    Editor(bool),
    Name,
    Settings,
    Launch,
    NamedSession(&'static str),
    Feedback,
    AgentTarget(bool),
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
            Self::Editor(write) => {
                required.extend(["editor", "version"]);
                let mut fields = json!({"editor":string,"version":{"type":"integer"}});
                if write {
                    required.extend(["start", "end", "text"]);
                    fields["start"] = json!({"type":"integer"});
                    fields["end"] = json!({"type":"integer"});
                    fields["text"] = string;
                } else {
                    required.push("swatches");
                    fields["swatches"] = json!({"type":"array","maxItems":512});
                }
                fields
            }
            Self::Launch => {
                json!({"argv":{"type":"array","items":string,"maxItems":256},"name":string,"folder":string,"place":{"enum":["tab","right","down"]}})
            }
            Self::Name => {
                required.push("name");
                json!({"name":string})
            }
            Self::Settings => {
                let mut sections = vec!["look", "machines", "alerts", "updates", "privacy"];
                if cfg!(target_os = "macos") {
                    sections.push("keyboard");
                }
                json!({"section":{"enum":sections}})
            }
            Self::Feedback => json!({"message":string,"from":{"enum":["person","agent"]}}),
            Self::AgentTarget(pin) => {
                required.push("terminal");
                if pin {
                    required.push("pinned");
                    json!({"terminal":string,"pinned":{"type":"boolean"}})
                } else {
                    json!({"terminal":string})
                }
            }
            Self::NamedSession(op) => match op {
                "new" => json!({"focus":{"type":"boolean"}}),
                "rename" => {
                    required.push("name");
                    json!({"id":string,"name":string})
                }
                "move" => {
                    required.push("index");
                    json!({"id":string,"index":{"type":"integer","minimum":0}})
                }
                "select" => json!({"id":string,"index":{"type":"integer","minimum":0}}),
                "close" => json!({"id":string,"confirmed":{"type":"boolean"}}),
                "settle" | "unsettle" => json!({"id":string}),
                _ => json!({}),
            },
            Self::Session => {
                required.push("action");
                json!({"action":{"enum":["newSpace","newTab","select","rename","move","files","changes"]},"id":string,"name":string,"index":{"type":"number"}})
            }
            Self::Agent("focus") => json!({"address":string,"terminal":string}),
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
                if !matches!(
                    action,
                    "clear_selection"
                        | "adjust_selection"
                        | "right_click"
                        | "send_key"
                        | "select_all"
                        | "copy"
                        | "scroll"
                        | "select"
                        | "search"
                        | "key"
                ) {
                    required.push("terminal");
                }
                let mut fields = json!({"terminal":string});
                match action {
                    "rows" => {
                        required.extend(["from", "count"]);
                        for key in ["from", "count"] {
                            fields[key] = json!({"type":"integer","minimum":0});
                        }
                    }
                    "right_click" => {
                        required.push("to");
                        fields["to"] = json!({"enum":["menu","program"]});
                    }
                    "adjust_selection" => {
                        required.push("direction");
                        fields["direction"] = json!({"enum":["left","right","up","down","page_up","page_down","home","end","line_start","line_end"]});
                    }
                    "scroll" => {
                        fields["pages"] = json!({"type":"number"});
                        fields["to"] = json!({"enum":["top","bottom"]});
                        fields["lines"] = json!({"type":"number"});
                    }
                    "select" => {
                        let point = json!({"type":"object","properties":{"row":{"type":"integer","minimum":0},"col":{"type":"integer","minimum":0}},"required":["row","col"],"additionalProperties":false});
                        fields["at"] = json!({"oneOf":[point,{"const":"cursor"}]});
                        fields["to"] = point;
                        fields["mode"] = json!({"enum":["cell","word","line"]});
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
                    "send_key" => {
                        required.push("keys");
                        fields["keys"] = string;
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
                json!({"id":string})
            }
            Self::View(surface) => {
                let mut properties = json!({ "mod": string, "props": {} });
                if surface == Surface::Overlay {
                    properties["options"] = json!({"type":"object","additionalProperties":false,"properties":{
                        "kind":{"enum":["overlay","popup","dialog","window"]},"anchor":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2},
                        "at":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2},
                        "width":{"type":"number","minimum":1,"maximum":16384},
                        "height":{"type":"number","minimum":1,"maximum":16384},
                        "layout":{"type":"object"},"frame":{"enum":["default","none"]},"keep":{"type":"boolean"},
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
                Some("integer")
                    if (name == "by" && value.as_i64().is_none())
                        || (name != "by" && value.as_u64().is_none()) =>
                {
                    return Err(CommandError::arguments());
                }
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
    #[cfg(target_os = "linux")]
    spec("terminal.kill", "", None, A::AgentTarget(false)),
    #[cfg(target_os = "linux")]
    spec("terminal.park", "", None, A::AgentTarget(false)),
    Spec {
        result: "snapshot",
        ..spec(
            "terminal.rows",
            "",
            Some(P::ReadTerminal),
            A::Terminal("rows"),
        )
    },
    spec(
        "terminal.right_click",
        "",
        Some(P::ControlTerminal),
        A::Terminal("right_click"),
    ),
    spec("terminal.paste_image", "", None, A::Terminal("paste_image")),
    spec("terminal.open", "", Some(P::OpenTerminal), A::Launch),
    spec(
        "terminal.show",
        "",
        Some(P::FocusControl),
        A::AgentTarget(false),
    ),
    spec(
        "terminal.clear_selection",
        "",
        Some(P::ControlTerminal),
        A::Terminal("clear_selection"),
    ),
    spec(
        "terminal.adjust_selection",
        "",
        Some(P::ControlTerminal),
        A::Terminal("adjust_selection"),
    ),
    spec(
        "app.download_update",
        "Download Update",
        Some(P::AppControl),
        A::None,
    ),
    spec(
        "app.update",
        "Restart to Update",
        Some(P::WindowControl),
        A::None,
    ),
    spec("app.theme", "", Some(P::AppControl), A::Name),
    spec("app.reset", "Reset Keys and Active Layout", None, A::None),
    spec("mod.clone", "", None, A::Name),
    spec("mod.open", "", Some(P::OpenView), A::Name),
    spec(
        "space.new",
        "New Space",
        Some(P::ControlSessions),
        A::NamedSession("new"),
    ),
    spec(
        "space.close",
        "Close Space",
        Some(P::ControlSessions),
        A::NamedSession("close"),
    ),
    spec(
        "space.rename",
        "",
        Some(P::ControlSessions),
        A::NamedSession("rename"),
    ),
    spec(
        "space.move",
        "",
        Some(P::ControlSessions),
        A::NamedSession("move"),
    ),
    spec(
        "space.select",
        "",
        Some(P::ControlSessions),
        A::NamedSession("select"),
    ),
    spec(
        "space.next",
        "Next Space",
        Some(P::ControlSessions),
        A::NamedSession("next"),
    ),
    spec(
        "space.prev",
        "Prev Space",
        Some(P::ControlSessions),
        A::NamedSession("prev"),
    ),
    spec(
        "tab.new",
        "New Tab",
        Some(P::ControlSessions),
        A::NamedSession("new"),
    ),
    spec(
        "tab.close",
        "Close Tab",
        Some(P::ControlSessions),
        A::NamedSession("close"),
    ),
    spec(
        "tab.rename",
        "",
        Some(P::ControlSessions),
        A::NamedSession("rename"),
    ),
    spec(
        "tab.move",
        "",
        Some(P::ControlSessions),
        A::NamedSession("move"),
    ),
    spec(
        "tab.select",
        "",
        Some(P::ControlSessions),
        A::NamedSession("select"),
    ),
    spec(
        "tab.next",
        "Next Tab",
        Some(P::ControlSessions),
        A::NamedSession("next"),
    ),
    spec(
        "tab.prev",
        "Prev Tab",
        Some(P::ControlSessions),
        A::NamedSession("prev"),
    ),
    spec(
        "tab.settle",
        "Settle Tab",
        Some(P::ControlSessions),
        A::NamedSession("settle"),
    ),
    spec(
        "tab.unsettle",
        "Unsettle Tab",
        Some(P::ControlSessions),
        A::NamedSession("unsettle"),
    ),
    spec("app.restart", "", Some(P::WindowControl), A::None),
    spec("app.feedback", "", Some(P::Feedback), A::Feedback),
    spec(
        "terminal.send_key",
        "",
        Some(P::TerminalInput),
        A::Terminal("send_key"),
    ),
    spec(
        "terminal.select_all",
        "",
        Some(P::ControlTerminal),
        A::Terminal("select_all"),
    ),
    spec(
        "terminal.pin",
        "",
        Some(P::ControlTerminal),
        A::AgentTarget(true),
    ),
    spec(
        "terminal.keep",
        "",
        Some(P::OpenTerminal),
        A::AgentTarget(false),
    ),
    spec(
        "terminal.peek",
        "",
        Some(P::FocusControl),
        A::AgentTarget(false),
    ),
    spec("app.check_updates", "", Some(P::AppControl), A::None),
    spec("app.welcome", "", Some(P::AppControl), A::None),
    spec("app.whats_new", "", Some(P::AppControl), A::None),
    spec("app.zoom_in", "", Some(P::AppControl), A::None),
    spec("app.zoom_out", "", Some(P::AppControl), A::None),
    spec("app.zoom_reset", "", Some(P::AppControl), A::None),
    #[cfg(target_os = "macos")]
    spec("app.quit", "", Some(P::AppControl), A::None),
    #[cfg(target_os = "macos")]
    spec("app.hide", "", Some(P::AppControl), A::None),
    #[cfg(target_os = "macos")]
    spec("app.hide_others", "", Some(P::AppControl), A::None),
    #[cfg(target_os = "macos")]
    spec("app.show_all", "", Some(P::AppControl), A::None),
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
        A::Settings,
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
    spec("agent.focus", "", Some(P::FocusControl), A::Agent("focus")),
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
    mod_only(Spec { result: "snapshot", ..spec("editor.visible", "", Some(P::ReadEditor), A::None) }),
    mod_only(spec(
        "editor.replace",
        "",
        Some(P::WriteEditor),
        A::Editor(true),
    )),
    mod_only(spec(
        "editor.decorate",
        "",
        Some(P::DecorateEditor),
        A::Editor(false),
    )),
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
        match self.id {
            "terminal.scroll" => {
                schema["oneOf"] =
                    json!([{"required":["lines"]},{"required":["pages"]},{"required":["to"]}])
            }
            "mod.clone" => schema["properties"]["as"] = json!({"type":"string"}),
            "tab.move" => {
                schema["properties"]["by"] = json!({"type":"integer"});
                schema["required"] = json!([]);
                schema["oneOf"] = json!([{"required":["index"]},{"required":["by"]}]);
            }
            "space.select" | "tab.select" => {
                schema["oneOf"] = json!([{"required":["id"]},{"required":["index"]}])
            }
            "agent.focus" => {
                schema["oneOf"] = json!([{"required":["terminal"]},{"required":["address"]}])
            }
            "tab.new" if caller.allows(P::OpenView) => {
                schema["properties"]["mod"] = json!({"type":"string"});
                schema["properties"]["props"] = json!({});
            }
            _ => {}
        }
        if self.id == "terminal.paste_image"
            || (self.id == "terminal.paste" && matches!(caller, Caller::User))
        {
            schema["required"] = json!([]);
        }
        if matches!(self.args, Args::Message) && !caller.allows(P::OpenDiagnostics) {
            schema["properties"]
                .as_object_mut()
                .unwrap()
                .remove("action");
        }
        let needs_mod = matches!(self.args, Args::View(surface) if surface != Surface::Split);
        if matches!(caller, Caller::User) && needs_mod {
            schema["required"] = json!(["mod"]);
        }
        schema
    }

    fn allowed(&self, caller: Caller<'_>) -> bool {
        if !cfg!(target_os = "linux")
            && matches!(self.id, "terminal.pin" | "terminal.keep" | "terminal.peek")
        {
            return false;
        }
        match caller {
            Caller::User => !self.mod_only,
            Caller::Mod(_)
                if matches!(
                    self.id,
                    "app.reset"
                        | "mod.clone"
                        | "terminal.kill"
                        | "terminal.park"
                        | "terminal.paste_image"
                ) =>
            {
                false
            }
            // A split opens a terminal or a mod, which `parse` tells apart.
            Caller::Mod(definition) if self.id == "pane.split" => {
                definition.allows(P::OpenView) || definition.allows(P::OpenTerminal)
            }
            Caller::Mod(definition)
                if self.id.starts_with("editor.") && !definition.allows(P::ReadEditor) =>
            {
                false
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

fn valid_argv(argv: &[String]) -> bool {
    argv.len() <= 256
        && argv.first().is_none_or(|s| !s.is_empty())
        && !argv.iter().any(|s| s.contains('\0'))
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
        for target in ["id", "pane", "paneId", "target", "terminal"] {
            if schema["properties"].get(target).is_some()
                && fields.get(target) == Some(&Value::Null)
            {
                fields.remove(target);
            } else if fields.get(target).and_then(Value::as_str).is_some_and(|s| {
                s.trim().is_empty() || s.len() > 256 || s.contains(char::is_control)
            }) {
                return Err(CommandError::arguments());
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
    if matches!(spec.args, A::NamedSession(_) | A::Session)
        && (args["id"].as_str().is_some_and(|id| id.len() > 128)
            || args["name"]
                .as_str()
                .is_some_and(|n| n.len() > 256 || n.contains(char::is_control)))
    {
        return Err(CommandError::arguments());
    }
    let required_direction = || direction()?.ok_or_else(CommandError::arguments);
    let pane = |command| C::Pane(string("paneId"), command);
    use terminal::jeg_agents::Navigation;
    Ok(match spec.id {
        "terminal.open" if args == json!({}) => {
            C::Native(Box::new(workspace::NewCenterTerminal::default()))
        }
        "terminal.open" => {
            let argv: Vec<String> =
                serde_json::from_value(args.get("argv").cloned().unwrap_or(json!([])))
                    .map_err(|_| CommandError::arguments())?;
            if !valid_argv(&argv) {
                return Err(CommandError::arguments());
            }
            let direction = match args["place"].as_str() {
                Some("right") => Some(SplitDirection::Right),
                Some("down") => Some(SplitDirection::Down),
                _ => None,
            };
            C::Pane(
                None,
                PaneCommand::Split(super::panes::TerminalLaunch {
                    direction,
                    argv,
                    launcher: None,
                    folder: string("folder")
                        .map(|_| bounded("folder", 4096).map(Into::into))
                        .transpose()?,
                    name: string("name").map(|_| bounded("name", 128)).transpose()?,
                }),
            )
        }
        "terminal.show" => C::FocusTerminal(bounded("terminal", 256)?),
        "mod.clone" => {
            let name = bounded("name", 64)?;
            let dest = string("as").unwrap_or_else(|| format!("{name}-copy"));
            if !super::super::catalog::valid_id(&name)
                || !super::super::catalog::valid_id(&dest)
                || dest == name
            {
                return Err(CommandError::arguments());
            }
            C::CloneMod(name, dest)
        }
        "mod.open" => C::Mod(bounded("name", 128)?),
        "app.theme" => C::Theme(bounded("name", 256)?),
        "app.download_update" => C::Download,
        "app.reset" => C::Reset,
        "app.update" => C::Update,
        "app.check_updates" => C::Native(Box::new(auto_update::Check)),
        "app.welcome" => C::Native(Box::new(onboarding::ShowWelcome)),
        "app.whats_new" => C::Native(Box::new(auto_update_ui::ViewReleaseNotesLocally)),
        "app.zoom_in" => C::Native(Box::new(zed_actions::IncreaseUiFontSize::default())),
        "app.zoom_out" => C::Native(Box::new(zed_actions::DecreaseUiFontSize::default())),
        "app.zoom_reset" => C::Native(Box::new(zed_actions::ResetUiFontSize::default())),
        #[cfg(target_os = "macos")]
        "app.quit" => C::Native(Box::new(zed_actions::Quit)),
        #[cfg(target_os = "macos")]
        "app.hide" => C::Native(Box::new(crate::zed::Hide)),
        #[cfg(target_os = "macos")]
        "app.hide_others" => C::Native(Box::new(crate::zed::HideOthers)),
        #[cfg(target_os = "macos")]
        "app.show_all" => C::Native(Box::new(crate::zed::ShowAll)),

        _ if matches!(spec.args, A::NamedSession(_)) => {
            let A::NamedSession(op) = spec.args else {
                unreachable!()
            };
            if spec.id == "tab.new" {
                if args.get("mod").is_some() {
                    bounded("mod", 128)?;
                    if args.get("focus").is_some() {
                        return Err(CommandError::arguments());
                    }
                    return Ok(C::OpenView(
                        Surface::Tab,
                        serde_json::from_value(args).map_err(|_| CommandError::arguments())?,
                        SplitDirection::Right,
                    ));
                }
                if args.get("props").is_some() {
                    return Err(CommandError::arguments());
                }
            }
            if spec.id == "tab.move" && args.get("by").is_some() == args.get("index").is_some() {
                return Err(CommandError::arguments());
            }
            if op == "select" && args.get("id").is_some() == args.get("index").is_some() {
                return Err(CommandError::arguments());
            }
            args["action"] = json!(spec.id);
            C::Session(args)
        }
        "session.change" => {
            let fields: &[&str] = match args["action"].as_str() {
                Some("newSpace" | "newTab") => &[],
                Some("rename") => &["id", "name"],
                Some("move") => &["id", "index"],
                _ => &["id"],
            };
            if args.as_object().unwrap().len() != fields.len() + 1
                || fields.iter().any(|k| args.get(*k).is_none())
                || args.get("index").is_some_and(|v| v.as_u64().is_none())
            {
                return Err(CommandError::arguments());
            }
            C::Session(args)
        }
        "terminal.kill" | "terminal.park" | "terminal.pin" | "terminal.keep" | "terminal.peek" => {
            let action = match spec.id {
                "terminal.kill" | "terminal.park" => spec.id,
                "terminal.pin" => "agent.pin",
                "terminal.keep" => "agent.keep",
                _ => "agent.peek",
            };
            args["address"] = args["terminal"].take();
            C::AgentChange(action, args)
        }
        "terminal.send_key" => {
            let key = bounded("keys", 256)?;
            super::super::keymap::stroke(&key).map_err(|_| CommandError::arguments())?;
            args["key"] = json!(key);
            C::Terminal("terminal.key", args)
        }
        "app.feedback" => C::Feedback(string("message").unwrap_or_default()),
        "agent.pin" | "agent.label" | "agent.peek" | "agent.keep" => {
            bounded("address", 256)?;
            C::AgentChange(spec.id, args.clone())
        }
        "agent.focus" => {
            if args.get("address").is_some() == args.get("terminal").is_some() {
                return Err(CommandError::arguments());
            }
            C::Agent(
                Some(Navigation::Focus(bounded(
                    if args.get("terminal").is_some() {
                        "terminal"
                    } else {
                        "address"
                    },
                    256,
                )?)),
                vec![],
            )
        }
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
        "app.settings" => match args["section"].as_str() {
            Some("machines") => C::Native(Box::new(zed_actions::OpenRemote::default())),
            section => C::Settings(match section {
                Some("look") => Some("theme"),
                Some("alerts") => Some("terminal.bell"),
                Some("updates") => Some("auto_update"),
                Some("privacy") => Some("telemetry.diagnostics"),
                Some("keyboard") => Some("base_keymap"),
                _ => None,
            }),
        },
        "window.minimize" => C::Minimize,
        "window.maximize" => C::Maximize,
        "window.close" => C::Close,
        "app.restart" | "window.restart" => C::Restart,
        "window.set_title" => C::SetTitle(bounded("title", 256)?),
        "window.set_visible" => C::SetVisible(args["visible"].as_bool().unwrap()),
        id if matches!(spec.args, Args::Terminal(_)) => {
            match id {
                "terminal.rows" if !args["from"].is_u64() || !args["count"].is_u64() => {
                    return Err(CommandError::arguments());
                }
                "terminal.key" | "terminal.motion" => {
                    super::super::keymap::stroke(&bounded("key", 256)?)
                        .map_err(|_| CommandError::arguments())?;
                }
                "terminal.scroll" => {
                    if ["pages", "lines", "to"]
                        .iter()
                        .filter(|k| args.get(**k).is_some())
                        .count()
                        != 1
                        || args.get("lines").is_some_and(|v| {
                            !v.as_i64().is_some_and(|n| n.unsigned_abs() <= 1_000_000)
                        })
                        || args["pages"].as_f64().is_some_and(|n| n.abs() > 1_000_000.)
                    {
                        return Err(CommandError::arguments());
                    }
                }
                "terminal.select" => {
                    if ["anchor", "head", "unit"]
                        .iter()
                        .any(|k| args.get(*k).is_some())
                    {
                        if ["at", "to", "mode"].iter().any(|k| args.get(*k).is_some()) {
                            return Err(CommandError::arguments());
                        }
                        for field in ["anchor", "head"] {
                            serde_json::from_value::<[usize; 2]>(args[field].clone())
                                .map_err(|_| CommandError::arguments())?;
                        }
                    } else {
                        for field in ["at", "to"] {
                            if let Some(v) = args.get(field)
                                && !(field == "at" && v == "cursor")
                                && !(v.as_object().is_some_and(|m| m.len() == 2)
                                    && v["row"].is_u64()
                                    && v["col"].is_u64())
                            {
                                return Err(CommandError::arguments());
                            }
                        }
                    }
                }
                "terminal.paste"
                    if args["text"]
                        .as_str()
                        .is_some_and(|s| s.len() > 65536 || s.contains(['\0', '\x1b'])) =>
                {
                    return Err(CommandError::arguments());
                }
                _ => {}
            }
            C::Terminal(id, args)
        }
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
        "editor.visible" | "editor.replace" | "editor.decorate" => C::Editor(spec.id, args.clone()),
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
        "overlay.close" => C::CloseOverlay(string("id").map(|_| bounded("id", 64)).transpose()?),
        "diagnostics.open" => C::OpenDiagnostics,
        "notification.show" => C::Notify(super::super::alerts::Alert::parse(args, caller)?),
        "privacy.status" => C::Privacy,
        "feedback.open" => C::Feedback(String::new()),
        _ => match spec.args {
            A::Layout(command) => {
                if command == "layout.resize"
                    && args.get("px").is_some() == args.get("weight").is_some()
                {
                    return Err(CommandError::arguments());
                }
                C::Layout(command, args)
            }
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
                    if !valid_argv(&argv) {
                        return Err(CommandError::arguments());
                    }
                    return Ok(C::Pane(
                        split.pane_id,
                        PaneCommand::Split(super::panes::TerminalLaunch {
                            direction: Some(direction),
                            argv,
                            launcher: split.launcher,
                            folder: None,
                            name: None,
                        }),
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
            ["section", "name", "pane", "mod", "topic"]
                .into_iter()
                .find(|name| properties.get(name).is_some())
        })
        .ok_or_else(CommandError::arguments)?;
    Ok(json!({(field): text}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str, args: Value) -> Request {
        Request {
            command: id.into(),
            args,
            window_id: None,
            ticket: None,
        }
    }

    #[test]
    fn guide_inventory() {
        let public = list(Caller::User);
        let mut seen = std::collections::BTreeSet::new();
        for (namespace, names, eligible) in [
            ("space", "new close rename move select next prev", true),
            (
                "tab",
                "new close move next prev rename select settle unsettle",
                true,
            ),
            ("pane", "split close zoom focus go swap rename resize", true),
            (
                "terminal",
                "open show search select_all copy paste send_key scroll select adjust_selection clear_selection",
                true,
            ),
            (
                "terminal",
                "keep peek pin kill park",
                cfg!(target_os = "linux"),
            ),
            ("terminal", "paste_image", true),
            ("terminal", "right_click", true),
            ("agent", "next prev select focus", true),
            (
                "layout",
                "switch toggle show hide resize select set reset clone",
                true,
            ),
            ("mod", "open", true),
            ("mod", "clone", true),
            ("overlay", "close", false),
            (
                "app",
                "help palette settings check_updates download_update welcome whats_new feedback theme zoom_in zoom_out zoom_reset update restart",
                true,
            ),
            ("app", "reset", true),
            ("app", "update_core", false),
            (
                "app",
                "quit hide hide_others show_all",
                cfg!(target_os = "macos"),
            ),
            ("window", "close minimize maximize", true),
        ] {
            for name in names.split_whitespace() {
                let id = format!("{namespace}.{name}");
                assert!(seen.insert(id.clone()));
                let count = public
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|s| s["id"] == id)
                    .count();
                assert_eq!(count, usize::from(eligible), "{id}");
                let bad = request(&id, json!({"unknown":true}));
                assert!(parse(Caller::User, &bad).is_err(), "{id}");
                if !eligible {
                    assert!(
                        parse(Caller::User, &request(&id, json!({}))).is_err(),
                        "{id}"
                    );
                    continue;
                }
                let args = match id.as_str() {
                    "terminal.kill" | "terminal.park" | "agent.focus" | "terminal.keep"
                    | "terminal.peek" | "terminal.show" => {
                        json!({"terminal":"t"})
                    }
                    "terminal.pin" => json!({"terminal":"t","pinned":true}),
                    "terminal.right_click" => json!({"to":"program"}),
                    "terminal.send_key" => json!({"keys":"enter"}),
                    "terminal.scroll" => json!({"lines":1}),
                    "terminal.paste" => json!({"terminal":"t","text":"hello"}),
                    "terminal.select" => json!({"anchor":[0,0],"head":[0,1]}),
                    "terminal.adjust_selection" | "pane.go" | "pane.swap" | "pane.resize" => {
                        json!({"direction":"right"})
                    }
                    "agent.select" | "space.move" | "tab.move" | "space.select" | "tab.select" => {
                        json!({"index":1})
                    }
                    "layout.select" => json!({"stack":"a","child":"b"}),
                    "layout.resize" => json!({"id":"a","weight":1}),
                    "layout.toggle" | "layout.show" | "layout.hide" => json!({"id":"a"}),
                    "layout.set" => json!({"layout":{}}),
                    "space.rename" | "tab.rename" | "pane.rename" | "app.theme" | "mod.clone"
                    | "mod.open" | "layout.clone" => json!({"name":"test"}),
                    _ => json!({}),
                };
                assert!(
                    super::super::binding(request(&id, args), Caller::User).is_ok(),
                    "{id}"
                );
            }
        }
        assert_eq!(seen.len(), 81);
        assert!(SPECS.iter().any(|s| s.id == "overlay.close" && s.mod_only));
    }

    #[test]
    fn arguments_before_dispatch() {
        for (name, args) in [
            ("app.settings", json!({"section":"other"})),
            ("app.feedback", json!({"from":"bot"})),
            ("space.close", json!({"id":42})),
            ("tab.new", json!({"focus":0})),
            ("tab.move", json!({"by":1,"index":0})),
            ("tab.move", json!({"by":1.5})),
            ("tab.close", json!({"confirmed":"true"})),
            ("tab.select", json!({"id":"t","index":0})),
            ("space.move", json!({"index":-1})),
            ("session.change", json!({"action":"move","id":"t"})),
            ("session.change", json!({"action":"newTab","id":"t"})),
            ("agent.focus", json!({"address":"a","terminal":"b"})),
            ("terminal.send_key", json!({"keys":"a b"})),
            ("terminal.scroll", json!({"lines":0.5})),
            ("terminal.select", json!({"anchor":[0],"head":[0,1]})),
            ("layout.resize", json!({"id":"a","weight":1,"px":1})),
        ] {
            assert_eq!(
                parse(Caller::User, &request(name, args)).err(),
                Some(CommandError::arguments()),
                "{name}"
            );
        }
        for section in [
            "look", "machines", "alerts", "updates", "privacy", "keyboard",
        ] {
            let parsed = parse(
                Caller::User,
                &request("app.settings", json!({"section":section})),
            );
            assert_eq!(
                parsed.is_ok(),
                section != "keyboard" || cfg!(target_os = "macos")
            );
        }
    }
}
