//! Only expose descendants of a service terminal mounted in this workspace.
use super::{CommandError, Providers, Registry, Row};
use gpui::{App, AppContext as _, Entity, Window};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use terminal::{
    jeg_agents::{Attention, Change, Identity, Status},
    jeg_service::{Backend, Client, Info, Reply, Request},
};
use workspace::Workspace;

pub(super) fn observe(
    terminal: &mut terminal::Terminal,
    cx: &mut gpui::Context<terminal::Terminal>,
) {
    let Some(root) = terminal.service_address.clone() else {
        return;
    };
    let key = cx.entity_id();
    let registry = cx.global_mut::<Registry>();
    registry.roots.insert(key, root);
    cx.on_release(move |_, cx| {
        cx.global_mut::<Registry>().roots.remove(&key);
        cx.global_mut::<Registry>().focused.remove(&key);
    })
    .detach();
    if cx.global::<Registry>().polling {
        return;
    }
    cx.global_mut::<Registry>().polling = true;
    cx.spawn(async move |_, cx| {
        loop {
            let (roots, focused) = cx.update(|cx| {
                let registry = cx.global_mut::<Registry>();
                if registry.roots.is_empty() {
                    registry.polling = false;
                    registry.terminals.clear();
                    registry.sessions.disconnect("");
                }
                (
                    registry.roots.values().cloned().collect::<HashSet<_>>(),
                    registry.focused.values().cloned().collect::<HashSet<_>>(),
                )
            });
            if roots.is_empty() {
                break;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut client = Client;
                    let Ok(Reply::List(infos)) = client.call(Request::List) else {
                        return None;
                    };
                    let family = terminal_family(&infos, &roots);
                    let mut infos = infos
                        .into_iter()
                        .filter(|i| i.status.live() && family.contains(&i.address))
                        .collect::<Vec<_>>();
                    for info in &mut infos {
                        if focused.contains(&info.address)
                            && let Some(agent) = &info.agent
                            && agent.report.status == Status::Done
                            && let Ok(Reply::Frame(frame)) =
                                client.call(Request::Viewed(info.address.clone(), agent.revision))
                        {
                            *info = frame.info;
                        }
                    }
                    Some(infos)
                })
                .await;
            cx.update(|cx| {
                let registry = cx.global_mut::<Registry>();
                let sessions = &mut registry.sessions;
                let Some(infos) = result else {
                    registry.terminals.clear();
                    sessions.disconnect("");
                    Providers::changed(cx);
                    return;
                };
                sessions.sync_machine("", &infos);
                let mut changes = vec![];
                for info in &infos {
                    let id = Identity::terminal("", &info.address);
                    if let Some(agent) = &info.agent
                        && let Some(entry) = sessions.entries.get_mut(&id)
                    {
                        let previous = entry.state.status();
                        entry.state.report = Some(agent.report.clone());
                        entry.state.since_ms = agent.since_ms;
                        let current = entry.state.status();
                        if previous != current {
                            changes.push((id, Attention { previous, current }));
                        }
                    }
                }
                registry.terminals = infos;
                for (id, event) in changes {
                    super::emit(cx, id, Some(event), None);
                }
                Providers::changed(cx);
            });
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;
        }
    })
    .detach();
}

pub(super) fn viewed(address: &str, cx: &mut App) {
    let registry = cx.global_mut::<Registry>();
    let Some(info) = registry.terminals.iter().find(|i| i.address == address) else {
        return;
    };
    let Some(agent) = &info.agent else { return };
    if agent.report.status != Status::Done {
        return;
    }
    let request = Request::Viewed(address.to_owned(), agent.revision);
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = Client.call(request) {
                log::warn!("Agent acknowledgement failed: {error}");
            }
        })
        .detach();
}

fn terminal_family(infos: &[Info], roots: &HashSet<String>) -> HashSet<String> {
    let mut family = roots.clone();
    loop {
        let before = family.len();
        for info in infos {
            if info.status.live() && info.parent.as_ref().is_some_and(|p| family.contains(p)) {
                family.insert(info.address.clone());
            }
        }
        if family.len() == before {
            return family;
        }
    }
}

/// The service list spans windows. Only follow descendants of mounted roots,
/// including shells which have never reported an agent status.
pub(in crate::zed::mods) fn append_terminals(rows: &mut Vec<serde_json::Value>, cx: &App) {
    let Some(registry) = cx.try_global::<Registry>() else {
        return;
    };
    merge_terminals(rows, &registry.terminals);
}

fn merge_terminals(rows: &mut Vec<serde_json::Value>, infos: &[Info]) {
    let mut roots = HashSet::new();
    for row in rows.iter_mut() {
        let Some(address) = row["address"]
            .as_str()
            .and_then(|s| s.strip_prefix("local/"))
        else {
            continue;
        };
        roots.insert(address.to_owned());
        // The attached PTY runs the relay. Only the service knows the shell's cwd.
        row["cwd"] = json!(
            infos
                .iter()
                .find(|info| info.address == address)
                .map(|info| &info.cwd)
        );
    }
    let family = terminal_family(infos, &roots);
    let mut children = infos
        .iter()
        .filter(|info| family.contains(&info.address) && !roots.contains(&info.address))
        .collect::<Vec<_>>();
    children.sort_by_key(|info| &info.address);
    rows.extend(children.into_iter().map(|info| {
        json!({
            "address": format!("local/{}",info.address), "cwd":info.cwd,
            "view":null, "focused":false, "block":false, "selection":null
        })
    }));
}

#[test]
fn terminal_snapshots_follow_only_their_window_roots() {
    let info = |address: &str, parent: Option<&str>| Info {
        agent: None,
        address: address.into(),
        cwd: format!("/{address}").into(),
        parent: parent.map(str::to_owned),
        status: terminal::jeg_service::Status::Running,
        pid: None,
        process: String::new(),
        labels: Default::default(),
        outlive_parent: false,
        keep: false,
    };
    let infos = [info("child", Some("a")), info("b", None), info("a", None)];
    let mut a = vec![json!({"address":"local/a","cwd":"/relay","focused":true})];
    let mut b = vec![json!({"address":"local/b"})];
    merge_terminals(&mut a, &infos);
    merge_terminals(&mut b, &infos);
    assert_eq!(a.len(), 2);
    assert_eq!(a[0]["cwd"], "/a");
    assert_eq!(a[1]["address"], "local/child");
    assert_eq!(b, vec![json!({"address":"local/b","cwd":"/b"})]);
}

pub(super) fn append(
    rows: &mut Vec<Row>,
    mounted: &HashMap<String, String>,
    workspace: &Workspace,
    window: &Window,
    cx: &App,
) {
    let sessions = &cx.global::<Registry>().sessions;
    let mut children = vec![];
    for (key, entry) in &sessions.entries {
        let Identity::Terminal { machine, address } = key else {
            continue;
        };
        if !machine.is_empty() || mounted.contains_key(address) {
            continue;
        }
        let mut parent = entry.parent.as_ref();
        let mut seen = HashSet::new();
        while let Some(
            id @ Identity::Terminal {
                machine,
                address: ancestor,
            },
        ) = parent
        {
            if !machine.is_empty() || !seen.insert(id) {
                break;
            }
            if let Some(pane) = mounted.get(ancestor) {
                let state = &entry.state;
                let Some(report) = &state.report else { break };
                let target = format!("local/{address}");
                let focused = workspace.active_modal::<Preview>(cx).is_some_and(|p| {
                    p.read(cx).1 == *key && p.focus_handle(cx).contains_focused(window, cx)
                });
                let data = json!({
                    "kind":"terminal", "address":target, "app":report.program,
                    "program":super::super::programs::reported(&report.program,cx),
                    "paneId":pane, "parent":format!("local/{ancestor}"),
                    "pinned":state.pinned, "label":entry.label,
                    "status":state.status().name(), "since":state.since_ms,
                    "focused":focused, "child":true
                });
                children.push(Row {
                    identity: key.clone(),
                    address: target,
                    status: state.status(),
                    focused,
                    docked: false,
                    data,
                    view: None,
                });
                break;
            }
            parent = sessions.entries.get(id).and_then(|e| e.parent.as_ref());
        }
    }
    children.sort_by(|a, b| a.address.cmp(&b.address));
    rows.extend(children);
}

pub(super) fn change(
    owner: &Entity<Workspace>,
    row: Row,
    action: &str,
    args: &serde_json::Value,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    let address = row
        .address
        .strip_prefix("local/")
        .ok_or_else(CommandError::target)?
        .to_owned();
    let id = Identity::terminal("", &address);
    // The caller has already resolved this address against this workspace's rows.
    if matches!(action, "terminal.kill" | "terminal.park") {
        let request = if action == "terminal.kill" {
            Request::Kill(address)
        } else {
            Request::Park(address)
        };
        let job = cx
            .background_executor()
            .spawn(async move { Client.call(request) });
        cx.spawn(async move |cx| {
            if let Err(error) = job.await {
                log::warn!("Terminal service request failed: {error}");
            }
            cx.update(Providers::changed);
        })
        .detach();
        return Ok(());
    }
    if action == "agent.peek" {
        return peek(owner, id, address, window, cx);
    }
    let pane = row.data["paneId"]
        .as_str()
        .ok_or_else(CommandError::target)?
        .to_string();
    let change = match action {
        "agent.pin" => Change::Pin(
            args["pinned"]
                .as_bool()
                .ok_or_else(CommandError::arguments)?,
        ),
        "agent.label" => Change::Label(
            args["label"]
                .as_str()
                .filter(|s| s.len() <= 128 && !s.chars().any(char::is_control))
                .ok_or_else(CommandError::arguments)?
                .into(),
        ),
        "agent.keep" if row.view.is_none() && !owner.read(cx).project().read(cx).is_remote() => {
            Change::Keep {
                space: owner.entity_id().to_string(),
                tab: pane.clone(),
            }
        }
        _ => return Err(CommandError::target()),
    };
    let token = cx
        .global_mut::<Registry>()
        .sessions
        .begin(&id, change.clone())
        .ok_or_else(CommandError::target)?;
    let keep = matches!(change, Change::Keep { .. });
    let job = cx
        .background_executor()
        .spawn(async move { change.apply(&mut Client, &address) });
    owner.update(cx, |_, cx| {
        cx.spawn_in(window, async move |owner, cx| {
            let result = job.await;
            if !keep || result.is_err() {
                let _ = cx.update(|_, cx| {
                    cx.global_mut::<Registry>()
                        .sessions
                        .finish(&id, token, result.is_ok());
                    Providers::changed(cx);
                });
                return;
            }
            let valid = cx
                .update(|_, cx| cx.global::<Registry>().sessions.pending(&id, token))
                .unwrap_or(false);
            if !valid {
                return;
            }
            let Ok(info) = result else { return };
            let Ok(task) = owner.update(cx, |w, cx| {
                w.project().update(cx, |p, cx| {
                    p.restore_terminal_shell(None, Some(info.address), cx)
                })
            }) else {
                return;
            };
            let terminal = task.await;
            let attached = owner
                .update_in(cx, |w, window, cx| {
                    if !cx.global::<Registry>().sessions.pending(&id, token) {
                        return false;
                    }
                    let Some(pane) = w
                        .center_panes()
                        .into_iter()
                        .find(|p| super::id(p.entity_id()) == pane)
                        .cloned()
                    else {
                        return false;
                    };
                    if let Err(err) = terminal.and_then(|t| {
                        super::super::panes::add_terminal(
                            w,
                            t,
                            pane,
                            Some(workspace::SplitDirection::Right),
                            None,
                            window,
                            cx,
                        )
                    }) {
                        super::super::show_error(w, err, cx);
                        return false;
                    }
                    true
                })
                .unwrap_or(false);
            let _ = cx.update(|_, cx| {
                cx.global_mut::<Registry>()
                    .sessions
                    .finish(&id, token, attached);
                Providers::changed(cx);
            });
        })
        .detach();
    });
    Ok(())
}

use gpui::{Context, DismissEvent, EventEmitter, FocusHandle, Focusable, IntoElement, Render};
use terminal_view::TerminalView;
use ui::{prelude::*, v_flex};
struct Preview(Entity<TerminalView>, Identity);
impl EventEmitter<DismissEvent> for Preview {}
impl workspace::ModalView for Preview {}
impl Focusable for Preview {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.0.focus_handle(cx)
    }
}
impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(window.viewport_size().width * 0.8)
            .h(window.viewport_size().height * 0.7)
            .occlude()
            .bg(cx.theme().colors().elevated_surface_background)
            .child(self.0.clone())
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
    }
}

fn peek(
    owner: &Entity<Workspace>,
    id: Identity,
    address: String,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    if !cx.global_mut::<Registry>().sessions.peek(&id) {
        return Err(CommandError::target());
    }
    let preview_address = address.clone();
    let job = cx.background_executor().spawn(async move {
        let mut bytes = Vec::new();
        let mut cursor = 0;
        for _ in 0..16 {
            let frame = Client
                .call(Request::Read(address.clone(), cursor))?
                .frame()?;
            if !frame.info.status.live() {
                anyhow::bail!("terminal closed")
            }
            if frame.bytes.is_empty() {
                break;
            }
            cursor = frame.next;
            bytes.extend(frame.bytes);
        }
        anyhow::Ok(bytes)
    });
    owner.update(cx, |_, cx| {
        cx.spawn_in(window, async move |owner, cx| {
            let result = job.await;
            let _ = owner.update_in(cx, |w, window, cx| {
                let sessions = &mut cx.global_mut::<Registry>().sessions;
                if sessions.peek.as_ref() != Some(&id) {
                    return;
                }
                sessions.peek = None;
                let Ok(bytes) = result else { return };
                if !sessions.entries.contains_key(&id) {
                    return;
                }
                if w.has_active_modal(window, cx) && w.active_modal::<Preview>(cx).is_none() {
                    return;
                }
                let terminal = cx.new(|cx| {
                    let mut t = terminal::TerminalBuilder::new_display_only(
                        Default::default(),
                        terminal::terminal_settings::AlternateScroll::On,
                        None,
                        window.window_handle().window_id().as_u64(),
                        cx.background_executor(),
                        util::paths::PathStyle::local(),
                    )
                    .subscribe(cx);
                    t.write_output(&bytes, cx);
                    t
                });
                let view = cx.new(|cx| {
                    TerminalView::new(
                        terminal,
                        w.weak_handle(),
                        None,
                        w.project().downgrade(),
                        window,
                        cx,
                    )
                    .with_read_only(true)
                });
                if w.active_modal::<Preview>(cx).is_some() {
                    w.hide_modal(window, cx);
                }
                w.toggle_modal(window, cx, |_, _| Preview(view, id.clone()));
                if w.active_modal::<Preview>(cx)
                    .is_some_and(|p| p.read(cx).1 == id)
                    && let Some(e) = cx.global_mut::<Registry>().sessions.entries.get_mut(&id)
                {
                    let transition = e.state.focus(true);
                    e.state.focus(false);
                    viewed(&preview_address, cx);
                    super::emit(cx, id, transition, None);
                    Providers::changed(cx);
                }
            });
        })
        .detach();
    });
    Ok(())
}
