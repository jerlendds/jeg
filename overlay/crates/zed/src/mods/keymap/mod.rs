use super::{Caller, Mods, Request, commands};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::{Action, App, Global, KeyBinding, KeyBindingContextPredicate, KeyContext};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use workspace::Workspace;

pub(super) fn stroke(key: &str) -> Result<gpui::Keystroke> {
    let os = if cfg!(target_os = "macos") {
        gpui::OperatingSystem::Mac
    } else if cfg!(windows) {
        gpui::OperatingSystem::Windows
    } else {
        gpui::OperatingSystem::Linux
    };
    ensure!(
        key.split_whitespace().count() == 1 && key.trim() == key,
        "expected one keystroke"
    );
    gpui::Keystroke::parse_with_os(key, os).map_err(|_| anyhow::anyhow!("invalid key {key}"))
}

#[derive(Default)]
struct Maps {
    native: Option<Vec<KeyBinding>>,
    custom: Vec<KeyBinding>,
    rejected: Vec<KeyBinding>,
}
impl Global for Maps {}

// Keep native reloads and keys.json edits on the same menu/snapshot refresh path.
pub(in crate::zed) fn merge(native: &mut Vec<KeyBinding>, cx: &mut App) {
    let maps = cx.default_global::<Maps>();
    maps.native = Some(native.clone());
    // Last-good bindings win ties. An otherwise unbound invalid shortcut
    // must report the error instead of typing a key into the shell.
    let rejected = maps
        .rejected
        .iter()
        .filter(|bad| {
            !maps
                .custom
                .iter()
                .chain(native.iter())
                .any(|good| good.keystrokes() == bad.keystrokes())
        })
        .cloned()
        .collect::<Vec<_>>();
    native.splice(..0, rejected);
    native.extend_from_slice(&maps.custom);
}

pub(super) fn apply(value: Option<&Value>, cx: &mut App) -> Result<()> {
    let (custom, rejected) = compile(value, cx)?;
    let maps = cx.default_global::<Maps>();
    let error = rejected
        .first()
        .and_then(|binding| binding.action().as_any().downcast_ref::<Invalid>().cloned());
    if rejected.is_empty() {
        maps.custom = custom;
    }
    maps.rejected = rejected;
    if let Some(native) = maps.native.clone() {
        super::super::reload_keymaps(cx, native);
    }
    if let Some(error) = error {
        bail!("{}", error.message);
    }
    Ok(())
}

#[derive(Action, Clone, Debug, PartialEq)]
#[action(namespace = ui_mods, no_json, no_register)]
struct Invalid {
    message: String,
}

type Layer = BTreeMap<String, Value>;

#[derive(Default)]
struct File {
    global: Layer,
    layouts: BTreeMap<String, Layer>,
    terminal: Layer,
    mods: BTreeMap<String, Layer>,
}

impl File {
    fn parse(value: &Value) -> Result<Self> {
        let mut file = Self::default();
        let sections = value.as_object().context("keys.json: expected an object")?;
        // Load nested sections first, independent of JSON member order.
        for (name, layers) in [("layouts", &mut file.layouts), ("mods", &mut file.mods)] {
            if let Some(nested) = sections.get(name) {
                for (id, layer) in nested
                    .as_object()
                    .with_context(|| format!("{name}: expected an object"))?
                {
                    layers.insert(
                        id.clone(),
                        serde_json::from_value(layer.clone())
                            .with_context(|| format!("{name}.{id}"))?,
                    );
                }
            }
        }
        for (name, value) in sections {
            let layer = match name.as_str() {
                "defaults" => {
                    serde_json::from_value::<Option<u32>>(value.clone()).context("defaults")?;
                    continue;
                }
                "layouts" | "mods" => continue,
                "global" => &mut file.global,
                "terminal" => &mut file.terminal,
                _ => match name.split_once(':') {
                    Some(("layout", id)) => file.layouts.entry(id.into()).or_default(),
                    Some(("mod", id)) => file.mods.entry(id.into()).or_default(),
                    _ => bail!("Unknown keys.json section {name}"),
                },
            };
            layer.extend(
                serde_json::from_value::<Layer>(value.clone()).with_context(|| name.clone())?,
            );
        }
        Ok(file)
    }
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Target {
    Literal(String),
    Host {
        command: String,
        #[serde(default)]
        args: Value,
    },
    Send {
        #[serde(rename = "sendText")]
        text: String,
    },
    Pass {
        passthrough: bool,
    },
    Deliver {
        #[serde(rename = "mod")]
        id: String,
        command: String,
        #[serde(default)]
        args: Value,
    },
}

#[derive(Action, Clone, Debug, PartialEq)]
#[action(namespace = ui_mods, no_json, no_register)]
struct Deliver {
    id: String,
    command: String,
    args: Value,
}

impl Deliver {
    fn payload_for(&self, target: u64, current: u64, visible: bool) -> Option<String> {
        (visible && target == current)
            .then(|| json!({"command": self.command, "args": self.args}).to_string())
    }
}

pub(super) fn delivery(id: String, command: String) -> Box<dyn Action> {
    Box::new(Deliver {
        id,
        command,
        args: Value::Null,
    })
}

pub(super) fn register(workspace: &mut Workspace) {
    workspace.register_action(|workspace, action: &Invalid, _, cx| {
        super::show_error(workspace, anyhow::anyhow!("{}", action.message), cx);
    });
    workspace.register_action(|_, action: &Deliver, window, cx| {
        let action = action.clone();
        let owner = cx.entity().downgrade();
        // Visibility checks read the workspace, so release its action handler first.
        // A deferred key must never reach a newly installed runtime.
        let views: Vec<_> = cx
            .global::<Mods>()
            .0
            .read(cx)
            .views
            .iter()
            .filter_map(|weak| {
                let view = weak.upgrade()?;
                let copy = view.read(cx);
                (copy.workspace == owner
                    && copy.definition.id == action.id
                    && copy.window == window.window_handle())
                .then(|| (weak.clone(), copy.runtime_generation))
            })
            .collect();
        window.defer(cx, move |window, cx| {
            for (weak, generation) in views {
                let Some(view) = weak.upgrade() else { continue };
                view.update(cx, |view, cx| {
                    if let Some(payload) = action.payload_for(
                        generation,
                        view.runtime_generation,
                        view.is_visible(window, cx),
                    ) && view.authorized(cx)
                    {
                        view.submit(super::Turn::Enqueue(payload), cx);
                    }
                });
            }
        });
    });
}

pub(super) fn context(surface: &'static str, id: &str) -> KeyContext {
    let mut context = KeyContext::default();
    context.add(surface);
    context.set("jeg_mod", id.to_owned());
    context
}

fn compile(value: Option<&Value>, cx: &App) -> Result<(Vec<KeyBinding>, Vec<KeyBinding>)> {
    let preset = uses_defaults(value);
    let file = if preset {
        File::parse(&json!({"global":{"secondary-shift-f12":"app.palette"}}))?
    } else {
        File::parse(value.context("Missing keys.json")?)?
    };
    let mut bindings = Vec::new();
    let mut rejected = Vec::new();
    let mut add = |section: &str, predicate: String, layer: Layer| -> Result<()> {
        let context = std::rc::Rc::new(KeyBindingContextPredicate::parse(&predicate)?);
        for (key, target) in layer {
            ensure!(
                bindings.len() + rejected.len() < 2048,
                "{section}.{key}: too many key bindings"
            );
            ensure!(
                key.split_whitespace().count() == 1,
                "{section}.{key}: expected one keystroke"
            );
            let (action, destination) = match serde_json::from_value::<Target>(target)
                .context("invalid binding")
                .and_then(|target| target.action(section, cx))
            {
                Ok(action) => (action, &mut bindings),
                Err(error) => {
                    let invalid = Invalid {
                        message: format!("keys.json {section}.{key}: {error:#}"),
                    };
                    (invalid.boxed_clone(), &mut rejected)
                }
            };
            // Leave plain Escape to native dismissal while a modal or
            // floating card owns focus, including focus on its child controls.
            let scope = if key.trim().eq_ignore_ascii_case("escape") {
                KeyBindingContextPredicate::parse(&format!(
                    "({predicate}) && !UiModModal && !UiModOverlay"
                ))?
                .into()
            } else {
                context.clone()
            };
            let binding = KeyBinding::load(&key, action, Some(scope), true, None, cx)
                .map_err(|error| anyhow::anyhow!("{section}.{key}: {error}"))?;
            destination.push(binding);
        }
        Ok(())
    };
    // GPUI resolves deeper contexts first, then later bindings at equal depth.
    let global = if preset {
        "Workspace && !Terminal"
    } else {
        "Workspace"
    };
    add("global", global.into(), file.global)?;
    for (name, layer) in file.layouts {
        ensure!(!name.trim().is_empty(), "layout: missing layout name");
        add(
            &format!("layout:{name}"),
            workspace::jeg_layout::key_context_id(&name),
            layer,
        )?;
    }
    add("terminal", "Terminal".into(), file.terminal)?;
    for (id, layer) in file.mods {
        validate_id(&id).with_context(|| format!("mod:{id}"))?;
        add(&format!("mod:{id}"), format!("jeg_mod == {id}"), layer)?;
    }
    Ok((bindings, rejected))
}

fn validate_id(id: &str) -> Result<()> {
    ensure!(super::catalog::valid_id(id), "Invalid mod id {id}");
    Ok(())
}

// Migrate in memory. A version marker alone is insufficient evidence that
// the user left the bindings untouched.
fn uses_defaults(value: Option<&Value>) -> bool {
    value.is_none_or(|v| v == &json!({"defaults":1}) || v == &json!({"defaults":1,"global":{}}))
}

impl Target {
    fn action(self, section: &str, cx: &App) -> Result<Box<dyn Action>> {
        let terminal = section == "terminal";
        let (command, args) = match self {
            Self::Literal(raw) if raw == "terminal" => {
                return Self::Pass { passthrough: true }.action(section, cx);
            }
            Self::Literal(raw) if raw.starts_with("send:") => {
                return Self::Send {
                    text: raw[5..].into(),
                }
                .action(section, cx);
            }
            Self::Literal(ref raw)
                if let Some(id) = section.strip_prefix("mod:")
                    && let Some(command) =
                        raw.strip_prefix(id).and_then(|s| s.strip_prefix('.'))
                    && !command.contains([' ', ':']) =>
            {
                return Self::Deliver {
                    id: id.into(),
                    command: command.into(),
                    args: Value::Null,
                }
                .action(section, cx);
            }
            Self::Literal(raw) => match raw.split_once([' ', ':']) {
                Some((command, literal)) => {
                    let args = match command {
                        "pane.split" => json!({"direction": literal}),
                        "space.select" | "tab.select" | "agent.select" => {
                            json!({"index": literal.parse::<u64>().context("expected a numeric index")?})
                        }
                        _ => commands::literal(command, literal)?,
                    };
                    (command.to_owned(), args)
                }
                None => (raw, Value::Null),
            },
            Self::Host { command, args } => (command, args),
            Self::Send { text } if terminal => {
                return Ok(cx.build_action("terminal::SendText", Some(json!(text)))?);
            }
            // NoAction suppresses competing shortcuts while retaining the
            // original event for TerminalView::key_down and its negotiated modes.
            Self::Pass { passthrough: true } if terminal => return Ok(Box::new(gpui::NoAction)),
            Self::Deliver { id, command, args } => {
                validate_id(&id)?;
                ensure!(
                    !command.trim().is_empty()
                        && command.len() <= 256
                        && args.to_string().len() <= 16384,
                    "Invalid mod command"
                );
                return Ok(Box::new(Deliver { id, command, args }));
            }
            _ => bail!("sendText and passthrough: true require terminal scope"),
        };
        commands::binding(
            Request {
                command,
                args,
                ticket: None,
                window_id: None,
            },
            Caller::User,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Keymap, Keystroke, TestAppContext};

    #[test]
    fn deferred_commands_skip_hidden_and_replaced_copies() {
        let action = Deliver {
            id: "notes".into(),
            command: "jump".into(),
            args: json!({"line": 7}),
        };
        assert!(action.payload_for(4, 4, false).is_none());
        assert!(action.payload_for(4, 5, true).is_none());
        let payload = action.payload_for(4, 4, true).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&payload).unwrap(),
            json!({"command": "jump", "args": {"line": 7}})
        );
    }

    #[test]
    fn preserve_personal_maps() {
        assert!(uses_defaults(None));
        assert!(uses_defaults(Some(&json!({"defaults":1,"global":{}}))));
        assert!(!uses_defaults(Some(&json!({}))));
        assert!(!uses_defaults(Some(
            &json!({"defaults":1,"global":{"f8":"app.help"}})
        )));
    }

    #[gpui::test]
    fn resolves_each_focus_path(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let config = json!({
                "global": {"f8": "app.palette"},
                "layouts": {"code + test": {"f8": "app.settings"}},
                "terminal": {"f8": {"passthrough":true}, "f9":{"sendText":"hello\r"}},
                "mods": {"notes": {"f8": {"mod":"notes","command":"jump","args":[3,false]}}}
            });
            let map = Keymap::new(compile(Some(&config), cx).unwrap().0);
            let resolve = |path: &[KeyContext]| {
                map.bindings_for_input(&[Keystroke::parse("f8").unwrap()], path)
                    .0
                    .first()
                    .map(|binding| binding.action().boxed_clone())
            };
            let mut root = KeyContext::parse("Workspace").unwrap();
            assert!(
                resolve(&[root.clone()])
                    .unwrap()
                    .partial_eq(&zed_actions::command_palette::Toggle)
            );
            root.add(workspace::jeg_layout::key_context_id("code + test"));
            assert!(
                resolve(&[root.clone(), context("UiMod", "other")])
                    .unwrap()
                    .partial_eq(&zed_actions::OpenSettings)
            );
            assert!(resolve(&[root.clone(), KeyContext::parse("Terminal").unwrap()]).is_none());
            assert!(
                resolve(&[root.clone(), context("UiMod", "notes")])
                    .unwrap()
                    .partial_eq(&Deliver {
                        id: "notes".into(),
                        command: "jump".into(),
                        args: json!([3, false])
                    })
            );
            assert!(
                resolve(&[root])
                    .unwrap()
                    .partial_eq(&zed_actions::OpenSettings)
            );
        });
    }

    #[gpui::test]
    fn guide_and_nested_sections_share_one_binding(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let config = json!({
                "layout:review": {"f8":"app.settings"},
                "layouts": {"review":{"f8":"app.palette","f9":"space.select:1"}},
                "mod:notes": {"f8":"notes.jump"},
                "mods": {"notes":{"f8":"app.palette"}},
                "terminal": {"f8":"terminal","f9":"send:hello world"},
                "global": {"f10":"pane.split:right","f11":"window.set_title:{work}"}
            });
            let (bindings, rejected) = compile(Some(&config), cx).unwrap();
            assert!(rejected.is_empty(), "{rejected:?}");
            assert_eq!(bindings.len(), 7);
            apply(Some(&config), cx).unwrap();
            let mut native = compile(Some(&json!({"global":{"f8":"app.palette"}})), cx)
                .unwrap()
                .0;
            merge(&mut native, cx);
            let map = Keymap::new(native);
            let mut root = KeyContext::parse("Workspace").unwrap();
            root.add(workspace::jeg_layout::key_context_id("review"));
            let key = Keystroke::parse("f8").unwrap();
            let (hits, _) = map.bindings_for_input(&[key.clone()], &[root.clone()]);
            assert!(hits[0].action().partial_eq(&zed_actions::OpenSettings));
            let (hits, _) = map.bindings_for_input(&[key], &[root, context("UiMod", "notes")]);
            assert!(hits[0].action().partial_eq(&Deliver {
                id: "notes".into(),
                command: "jump".into(),
                args: Value::Null
            }));
            assert_eq!(
                hits.iter()
                    .filter(|b| b.action().as_any().is::<Deliver>())
                    .count(),
                1
            );
        });
    }

    #[gpui::test]
    fn defaults_leave_text_and_terminal_keys_alone(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let map = Keymap::new(compile(None, cx).unwrap().0);
            let workspace = KeyContext::parse("Workspace").unwrap();
            for key in ["ctrl-c", "ctrl-z", "ctrl-alt-q", "alt-e", "alt-;", "escape"] {
                assert!(
                    map.bindings_for_input(
                        &[Keystroke::parse(key).unwrap()],
                        std::slice::from_ref(&workspace)
                    )
                    .0
                    .is_empty()
                );
            }
            let shortcut =
                Keystroke::parse_with_os("secondary-shift-f12", cx.platform_info().os).unwrap();
            assert!(
                map.bindings_for_input(
                    &[shortcut],
                    &[workspace, KeyContext::parse("Terminal DECCKM").unwrap()]
                )
                .0
                .is_empty()
            );
        });
    }

    #[gpui::test]
    fn escape_dismisses_before_mod_shortcuts(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let file = json!({"mods":{"notes":{"escape":"app.help"}}});
            let map = Keymap::new(compile(Some(&file), cx).unwrap().0);
            let key = [Keystroke::parse("escape").unwrap()];
            let focus = context("UiMod", "notes");
            assert_eq!(
                map.bindings_for_input(&key, std::slice::from_ref(&focus))
                    .0
                    .len(),
                1
            );
            for surface in ["UiModModal", "UiModOverlay"] {
                assert!(
                    map.bindings_for_input(&key, &[context(surface, "notes"), focus.clone()])
                        .0
                        .is_empty()
                );
            }
        });
    }

    #[gpui::test]
    fn invalid_edits_are_atomic(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let good =
                json!({"global":{"f8":{"command":"window.set_visible","args":{"visible":false}}}});
            apply(Some(&good), cx).unwrap();
            for bad in [
                json!({"global":{"f8":"window.set_visible false"}}),
                json!({"global":{"f8":{"passthrough":true}}}),
                json!({"global":{"f8":"app.palette","f9":"unknown"}}),
                json!({"mods":{"a || Terminal":{"f8":"app.help"}}}),
            ] {
                assert!(apply(Some(&bad), cx).is_err());
                let maps = cx.global::<Maps>();
                assert_eq!(maps.custom.len(), 1);
                assert!(
                    maps.custom[0]
                        .action()
                        .partial_eq(compile(Some(&good), cx).unwrap().0[0].action())
                );
            }
            let bad = json!({"terminal":{"f8":{"command":42},"f9":"window.set_visible false"}});
            let error = apply(Some(&bad), cx).unwrap_err();
            assert!(error.to_string().contains("terminal.f8"));
            let mut merged = Vec::new();
            merge(&mut merged, cx);
            assert_eq!(merged.len(), 2);
            assert!(
                merged[1]
                    .action()
                    .partial_eq(cx.global::<Maps>().custom[0].action())
            );
            let map = Keymap::new(merged);
            let (actions, _) = map.bindings_for_input(
                &[Keystroke::parse("f9").unwrap()],
                &[
                    KeyContext::parse("Workspace").unwrap(),
                    KeyContext::parse("Terminal").unwrap(),
                ],
            );
            assert!(actions[0].action().as_any().is::<Invalid>());
            assert_eq!(
                commands::literal("window.set_title", "false  42").unwrap(),
                json!({"title":"false  42"})
            );
        });
    }
}
