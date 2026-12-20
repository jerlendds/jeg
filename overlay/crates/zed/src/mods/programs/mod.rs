mod catalog;
mod launcher;

use super::commands::{CommandError, snapshots::Providers};
use catalog::Catalog;
use futures::AsyncReadExt as _;
use gpui::{App, BorrowAppContext as _, Entity, Global};
use launcher::{Inventory, Shell};
use project::Project;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    process::Stdio,
    sync::{Arc, Weak},
    time::Duration,
};

type Machine = Option<remote::RemoteConnectionIdentity<'static>>;
fn machine(project: &Project, cx: &App) -> Machine {
    project
        .remote_connection_identity(cx)
        .map(|id| id.into_owned())
}

struct Programs {
    catalog: Catalog,
    inventories: HashMap<Machine, Check>,
    picks: HashMap<Machine, HashMap<String, u64>>,
}
impl Global for Programs {}

struct Check {
    shell: Shell,
    remote: Option<Weak<dyn remote::RemoteConnection>>,
    result: Inventory,
    ticket: Arc<()>,
}

impl Check {
    fn environment(project: &Project, cx: &App) -> Result<Self, CommandError> {
        if project.path_style(cx).is_windows() || !project.supports_terminal(cx) {
            return Err(CommandError::new(
                "unsupported",
                "Agent launchers require a Unix terminal",
            ));
        }
        let (program, remote) = if let Some(client) = project.remote_client() {
            let client = client.read(cx);
            let connection = client.connection().ok_or_else(CommandError::target)?;
            (
                client.shell().unwrap_or_else(|| "/bin/sh".into()),
                Some(Arc::downgrade(&connection)),
            )
        } else if project.is_remote() {
            return Err(CommandError::target());
        } else {
            (util::get_system_shell(), None)
        };
        Ok(Self {
            shell: Shell::new(program, remote.is_some()),
            remote,
            result: Inventory::Pending,
            ticket: Arc::new(()),
        })
    }

    fn matches(&self, other: &Self) -> bool {
        self.shell == other.shell
            && match (&self.remote, &other.remote) {
                (Some(a), Some(b)) => a.ptr_eq(b),
                (None, None) => true,
                _ => false,
            }
    }
}

pub(super) fn apply(value: Option<&Value>, cx: &mut App) -> anyhow::Result<()> {
    let mut catalog = Catalog::load(value)?;
    catalog.load_images(|path| super::files::program_icon(path, cx))?;
    for icon in catalog.icons() {
        if icon.is_ascii() {
            anyhow::ensure!(
                icon.parse::<ui::IconName>().is_ok(),
                "Unknown program icon {icon:?}"
            );
        }
    }
    let picks = if cx.has_global::<Programs>() {
        std::mem::take(&mut cx.global_mut::<Programs>().picks)
    } else {
        HashMap::new()
    };
    cx.set_global(Programs {
        picks,
        catalog,
        inventories: HashMap::new(),
    });
    Providers::changed(cx);
    cx.refresh_windows();
    Ok(())
}

pub(super) fn init(cx: &mut App) {
    apply(None, cx).expect("valid built-in programs");
    Providers::register(
        "programs",
        |workspace, _, cx| {
            let project = workspace.project();
            let programs = cx.global::<Programs>();
            let env = Check::environment(project.read(cx), cx).ok();
            let machine = machine(project.read(cx), cx);
            let inventory = programs
                .inventories
                .get(&machine)
                .filter(|check| env.as_ref().is_some_and(|e| check.matches(e)))
                .map(|c| &c.result);
            let installed = inventory.and_then(Inventory::current);
            let status = match inventory {
                _ if env.is_none() => "unavailable",
                Some(Inventory::Pending) => "checking",
                Some(Inventory::Failed) => "failed",
                _ if installed.is_some() => "ready",
                _ => "unknown",
            };
            let agents = programs
                .catalog
                .known_agents(installed, programs.picks.get(&machine));
            json!({"status":status,"knownAgents":agents})
        },
        cx,
    );
}

pub(super) fn identity(terminal: &terminal::Terminal, cx: &App) -> Option<Value> {
    let catalog = &cx.try_global::<Programs>()?.catalog;
    let report = super::agents::state(terminal, cx)
        .report
        .as_ref()
        .map(|r| r.program.as_str());
    if let Some(app) = report.filter(|app| !app.is_empty()) {
        return Some(reported(app, cx));
    }
    let process = terminal
        .with_foreground_argv(|args| catalog.process(args))
        .flatten();
    let startup = terminal.task().and_then(|task| {
        let task = &task.spawned_task;
        if let Some(id) = task.id.0.strip_prefix("jeg-launcher:") {
            return Some(id.to_owned());
        }
        let mut argv = vec![task.command.clone()?];
        argv.extend(task.args.iter().cloned());
        catalog.process(&argv)
    });
    Some(catalog.identity(None, process.as_deref(), startup.as_deref()))
}

pub(super) fn launch(project: &Project, id: &str, cx: &App) -> Result<Vec<String>, CommandError> {
    let check = Check::environment(project, cx)?;
    let (_, run) = cx
        .global::<Programs>()
        .catalog
        .launchers()
        .find(|(key, _)| *key == id)
        .ok_or_else(CommandError::arguments)?;
    Ok(check.shell.launch(run))
}

pub(super) fn check(project: &Entity<Project>, cx: &mut App) -> Result<(), CommandError> {
    probe(project, true, cx)
}

pub(super) fn picked(project: &Entity<Project>, id: String, cx: &mut App) {
    let key = machine(project.read(cx), cx);
    let count = cx
        .global_mut::<Programs>()
        .picks
        .entry(key)
        .or_default()
        .entry(id)
        .or_default();
    *count = count.saturating_add(1);
    Providers::changed(cx);
}

fn probe(project: &Entity<Project>, retry: bool, cx: &mut App) -> Result<(), CommandError> {
    let check = Check::environment(project.read(cx), cx)?;
    let id = machine(project.read(cx), cx);
    let programs = cx.global::<Programs>();
    if programs
        .inventories
        .get(&id)
        .is_some_and(|c| c.matches(&check) && !c.result.needs_probe())
    {
        return Ok(());
    }
    let script = check.shell.probe(&programs.catalog);
    let count = programs.catalog.launchers().count();
    let ticket = check.ticket.clone();
    cx.update_global::<Programs, _>(|p, _| {
        p.inventories.insert(id.clone(), check);
    });
    Providers::changed(cx);
    let command = project.update(cx, |project, cx| project.exec_in_shell(script, cx));
    let project = project.downgrade();
    cx.spawn(async move |cx| {
        let result = smol::future::race(
            async {
                let mut command = command.await.ok()?;
                // Shell profiles and remote startup messages can produce arbitrary output.
                let mut child = command
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .kill_on_drop(true)
                    .spawn()
                    .ok()?;
                let mut output = Vec::new();
                child
                    .stdout
                    .take()?
                    .take(65537)
                    .read_to_end(&mut output)
                    .await
                    .ok()?;
                if output.len() > 65536 || !child.status().await.ok()?.success() {
                    return None;
                }
                Some(output)
            },
            async {
                smol::Timer::after(Duration::from_secs(15)).await;
                None
            },
        )
        .await;
        let failed = cx.update(|cx| {
            cx.update_global::<Programs, _>(|p, cx| {
                if let Some(check) = p.inventories.get_mut(&id)
                    && Arc::ptr_eq(&ticket, &check.ticket)
                {
                    check.result = Inventory::parse(result.as_deref(), count);
                    Providers::changed(cx);
                    return matches!(check.result, Inventory::Failed);
                }
                false
            })
        });
        if retry && failed {
            smol::Timer::after(Duration::from_secs(1)).await;
            cx.update(|cx| {
                if let Some(project) = project.upgrade()
                    && machine(project.read(cx), cx) == id
                    && cx
                        .global::<Programs>()
                        .inventories
                        .get(&id)
                        .is_some_and(|c| Arc::ptr_eq(&ticket, &c.ticket))
                {
                    let _ = probe(&project, false, cx);
                }
            });
        }
    })
    .detach();
    Ok(())
}

pub(super) fn reported(app: &str, cx: &App) -> Value {
    cx.global::<Programs>()
        .catalog
        .identity(Some(app), None, None)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[gpui::test]
fn reload_is_atomic(cx: &mut gpui::TestAppContext) {
    use super::config;
    let dir = tempfile::tempdir().unwrap();
    let file = std::path::Path::new("programs.json");
    cx.update(|cx| {
        let reload = |source: &str, cx: &mut App| {
            std::fs::write(dir.path().join(file), source).unwrap();
            config::apply(file, config::read(dir.path(), file), cx);
            reported("codex", cx)["name"].clone()
        };
        assert_eq!(
            reload(r#"{"programs":{"codex":{"name":"工具"}}}"#, cx),
            "工具"
        );
        assert_eq!(reload("{", cx), "工具");
        assert_eq!(reload(r#"{"programs":{"codex":{"run":[]}}}"#, cx), "工具");
        assert_eq!(
            reload(r#"{"programs":{"codex":{"name":"New"}}}"#, cx),
            "New"
        );
        config::apply(file, Ok(None), cx);
        assert_eq!(reported("codex", cx)["name"], "Codex");
    });
}

#[cfg(test)]
#[test]
fn program_tile_in_quickjs() -> anyhow::Result<()> {
    use super::runtime::{Mode, Node, Script, Sources};
    let source = Sources::single(
        r#"
        import { div, programIcon } from "gpui-kit";
        import { knownAgents } from "jeg";
        export default class {
            render() {
                const { program } = knownAgents()[0];
                return div().child(programIcon(program)).child(program.name);
            }
        }"#,
    );
    let snapshot = |name: &str, icon: &str| {
        let program = json!({"id":"review","name":name,"icon":icon,"color":"#ffffff","tile":"#334155","tint":true});
        json!({"host":{"features":{"programs":{"knownAgents":[{"program":program}]}}}}).to_string()
    };
    let first = snapshot("工具", "🪶");
    let script = Script::new(Arc::new(source), &Value::Null, &first, Mode::Live)?;
    for (label, data) in [("工具", first), ("Review", snapshot("Review", "terminal"))] {
        let Node::Element { children, .. } = script.render(&data)? else {
            anyhow::bail!("Expected a program row");
        };
        assert!(matches!(&children[1], Node::Text(text) if text == label));
    }
    Ok(())
}
