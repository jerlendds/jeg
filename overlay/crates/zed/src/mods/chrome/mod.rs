use super::commands::{CommandError, snapshots::Providers};
use gpui::{App, Entity, Global, Window};
use serde_json::Value;
use std::collections::BTreeSet;
use workspace::{
    Workspace,
    jeg_layout::{Resource, register_slot},
    jeg_spaces::SessionAction,
};

pub(super) const ID: &str = "jeg-chrome";

/// Expose the bundled source without installing a second executable mod or any grants.
pub(super) fn install_template(config: &std::path::Path) -> anyhow::Result<()> {
    use std::{
        fs,
        io::{ErrorKind, Write as _},
    };
    let mut path = config.to_owned();
    for part in ["generated", "jeg-chrome"] {
        path.push(part);
        match fs::create_dir(&path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => anyhow::ensure!(
                path.symlink_metadata()?.is_dir(),
                "Expected a real template directory"
            ),
            result => result?,
        }
    }
    for (name, source) in [
        ("main.js", include_str!("main.js")),
        ("mod.json", include_str!("mod.json")),
    ] {
        match fs::File::create_new(path.join(name)) {
            Ok(mut file) => file.write_all(source.as_bytes())?,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[derive(Default)]
struct Panels(BTreeSet<(String, bool)>);
impl Global for Panels {}

fn panel(ws: &Workspace, files: bool, cx: &App) -> Option<Resource> {
    let key = ws.jeg_active_space(cx)?.to_owned();
    if !cx.global::<Panels>().0.contains(&(key, files)) {
        return None;
    }
    let view = if files {
        ws.panel::<project_panel::ProjectPanel>(cx)?.into()
    } else {
        ws.panel::<git_ui::git_panel::GitPanel>(cx)?.into()
    };
    Some(Resource {
        view,
        exclusive: None,
        focus: None,
    })
}

pub(super) fn init(cx: &mut App) {
    cx.default_global::<Panels>();
    register_slot("space-files", |ws, _, cx| panel(ws, true, cx), cx);
    register_slot("space-changes", |ws, _, cx| panel(ws, false, cx), cx);
    Providers::register("sessions", |ws, _, cx| ws.jeg_chrome_sessions(cx), cx);
}

pub(super) fn change(
    owner: &Entity<Workspace>,
    args: Value,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    let multi = owner
        .read(cx)
        .multi_workspace()
        .and_then(|m| m.upgrade())
        .ok_or_else(CommandError::target)?;
    if multi.read(cx).workspace() != owner {
        return Err(CommandError::target());
    }
    let id = || {
        args["id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .map(str::to_owned)
            .ok_or_else(CommandError::arguments)
    };
    let action = match args["action"].as_str() {
        Some(name) if name.contains('.') => {
            let (namespace, op) = name.split_once('.').unwrap();
            let space = namespace == "space";
            use SessionAction::*;
            match (space, op) {
                (true, "new") => NewSpace,
                (false, "new") => NewTab,
                (true, "next") => NextSpace,
                (false, "next") => NextTab,
                (true, "prev") => PreviousSpace,
                (false, "prev") => PreviousTab,
                _ => {
                    let tree = owner.read(cx).jeg_chrome_sessions(cx);
                    let spaces = tree["spaces"].as_array().ok_or_else(CommandError::target)?;
                    let current = &tree[if space { "active" } else { "tab" }];
                    let rows = if space {
                        spaces
                    } else {
                        spaces
                            .iter()
                            .find(|s| s["id"] == tree["active"])
                            .and_then(|s| s["tabs"].as_array())
                            .ok_or_else(CommandError::target)?
                    };
                    let index = args["index"].as_u64().and_then(|i| usize::try_from(i).ok());
                    let target = if let ("select", Some(index)) = (op, index) {
                        &rows.get(index).ok_or_else(CommandError::target)?["id"]
                    } else {
                        args.get("id").unwrap_or(current)
                    };
                    let position = rows
                        .iter()
                        .position(|r| r["id"] == *target)
                        .ok_or_else(CommandError::target)?;
                    let key = target.as_str().ok_or_else(CommandError::target)?.to_owned();
                    match op {
                        "select" => Select(key),
                        "move" => {
                            let to = if let Some(by) = args["by"].as_i64() {
                                (position as i128 + by as i128).rem_euclid(rows.len() as i128)
                                    as usize
                            } else {
                                index.ok_or_else(CommandError::arguments)?
                            };
                            MoveById(key, to)
                        }
                        "rename" => RenameById(
                            key,
                            args["name"]
                                .as_str()
                                .ok_or_else(CommandError::arguments)?
                                .to_owned(),
                        ),
                        "close" => CloseById {
                            target: key,
                            confirmed: args["confirmed"].as_bool().unwrap_or(false),
                        },
                        _ if target != current => return Err(CommandError::target()),
                        "settle" => Settle,
                        "unsettle" => Unsettle,
                        _ => return Err(CommandError::arguments()),
                    }
                }
            }
        }
        Some("newSpace") => SessionAction::NewSpace,
        Some("newTab") => SessionAction::NewTab,
        Some("select") => SessionAction::Select(id()?),
        Some("rename") => SessionAction::RenameById(
            id()?,
            args["name"]
                .as_str()
                .ok_or_else(CommandError::arguments)?
                .to_owned(),
        ),
        Some("move") => SessionAction::MoveById(
            id()?,
            args["index"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(CommandError::arguments)?,
        ),
        Some(kind @ ("files" | "changes")) => {
            let key = (id()?, kind == "files");
            if owner.read(cx).jeg_active_space(cx) != Some(key.0.as_str()) {
                return Err(CommandError::target());
            }
            let panels = &mut cx.default_global::<Panels>().0;
            if !panels.remove(&key) {
                panels.insert(key);
            }
            cx.refresh_windows();
            return Ok(());
        }
        _ => return Err(CommandError::arguments()),
    };
    multi
        .update(cx, |m, cx| {
            m.jeg_chrome_command_with_focus(
                action,
                args["focus"].as_bool().unwrap_or(true),
                window,
                cx,
            )
        })
        .map_err(|_| CommandError::target())?;
    Providers::changed(cx);
    Ok(())
}
