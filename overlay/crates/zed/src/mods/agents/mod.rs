#[cfg(target_os = "linux")]
pub(super) mod service;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

use super::commands::{CommandError, id, snapshots::Providers};
use acp_thread::{AcpThread, ThreadStatus};
use agent_ui::AgentPanel;
use gpui::{App, AppContext as _, Entity, EntityId, Focusable as _, Global, Window};
use serde_json::{Value, json};
use std::collections::HashMap;
use terminal::jeg_agents::{Attention, Identity, Navigation, Order, Report, State, Status};
use terminal_view::{TerminalView, terminal_panel::TerminalPanel};
use workspace::Workspace;

/// Alerts subscribe to this entity. No terminal text or agent messages are forwarded.
pub(super) struct AttentionEvents(pub Entity<AttentionSource>);
impl Global for AttentionEvents {}
pub(super) struct AttentionSource;
impl gpui::EventEmitter<(Identity, Attention, Value)> for AttentionSource {}

fn emit(cx: &mut App, id: Identity, transition: Option<Attention>, app: Option<&str>) {
    if let Some(transition) = transition {
        let source = cx.global::<AttentionEvents>().0.clone();
        let app = app.or_else(|| {
            cx.global::<Registry>()
                .sessions
                .entries
                .get(&id)?
                .state
                .report
                .as_ref()
                .map(|report| report.program.as_str())
        });
        let program = super::programs::reported(app.unwrap_or("agent"), cx);
        source.update(cx, |_, cx| cx.emit((id, transition, program)));
    }
}

#[derive(Default)]
struct Registry {
    sessions: terminal::jeg_agents::Sessions,
    #[cfg(target_os = "linux")]
    roots: HashMap<EntityId, String>,
    #[cfg(target_os = "linux")]
    focused: HashMap<EntityId, String>,
    #[cfg(target_os = "linux")]
    polling: bool,
    #[cfg(target_os = "linux")]
    terminals: Vec<terminal::jeg_service::Info>,
    orders: HashMap<EntityId, Order>,
    native: HashMap<EntityId, State>,
}
impl Global for Registry {}

fn status(thread: &AcpThread) -> Status {
    Status::native(
        thread.is_waiting_for_confirmation(),
        matches!(thread.status(), ThreadStatus::Generating),
    )
}

pub(super) fn init(cx: &mut App) {
    cx.default_global::<Registry>();
    let source = cx.new(|_| AttentionSource);
    cx.set_global(AttentionEvents(source));
    Providers::register("agentStatus", aggregate, cx);
    Providers::register("agents", snapshot, cx);
    cx.observe_new::<terminal::Terminal>(|terminal, _, cx| {
        #[cfg(target_os = "linux")]
        service::observe(terminal, cx);
        cx.subscribe_self(|terminal, event: &terminal::AgentChanged, cx| {
            #[cfg(target_os = "linux")]
            if let Some(address) = &terminal.service_address {
                let key = cx.entity_id();
                if terminal.agent().focused {
                    cx.global_mut::<Registry>()
                        .focused
                        .insert(key, address.clone());
                    service::viewed(address, cx);
                } else {
                    cx.global_mut::<Registry>().focused.remove(&key);
                }
                return;
            }
            let key = terminal
                .service_address
                .clone()
                .unwrap_or_else(|| format!("view-{}", cx.entity_id()));
            emit(
                cx,
                Identity::terminal("", &key),
                event.0,
                terminal.agent().report.as_ref().map(|r| r.program.as_str()),
            );
            Providers::changed(cx);
        })
        .detach();
    })
    .detach();
    cx.observe_new::<Workspace>(|_, _, cx| {
        let key = cx.entity_id();
        cx.on_release(move |_, cx| {
            cx.global_mut::<Registry>().orders.remove(&key);
        })
        .detach();
    })
    .detach();
    cx.observe_new::<AcpThread>(|thread, _, cx| {
        let key = cx.entity_id();
        let update = move |thread: &mut AcpThread, cx: &mut gpui::Context<AcpThread>| {
            let report = Report {
                program: "native".into(),
                status: status(thread),
            };
            let state = cx.global_mut::<Registry>().native.entry(key).or_default();
            if state.report.as_ref() != Some(&report) {
                let change = state.update(report, now());
                emit(
                    cx,
                    Identity::Native(key.to_string()),
                    change,
                    Some("native"),
                );
                Providers::changed(cx);
            }
        };
        update(thread, cx);
        cx.observe_self(update).detach();
        cx.on_release(move |_, cx| {
            cx.global_mut::<Registry>().native.remove(&key);
            Providers::changed(cx);
        })
        .detach();
    })
    .detach();
}

struct Row {
    identity: Identity,
    view: Option<String>,
    address: String,
    focused: bool,
    docked: bool,
    data: Value,
    status: Status,
}

pub(super) fn state<'a>(terminal: &'a terminal::Terminal, cx: &'a App) -> &'a State {
    terminal
        .service_address
        .as_ref()
        .and_then(|address| {
            cx.try_global::<Registry>()?
                .sessions
                .entries
                .get(&Identity::terminal("", address))
        })
        .map(|entry| &entry.state)
        .unwrap_or_else(|| terminal.agent())
}

fn rows(workspace: &Workspace, window: &Window, cx: &App) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut mounted = HashMap::new();
    let panel = workspace.panel::<TerminalPanel>(cx);
    let docked = panel
        .as_ref()
        .map(|p| p.read(cx).panes())
        .unwrap_or_default();
    for (pane, docked) in workspace
        .center_panes()
        .into_iter()
        .map(|p| (p, false))
        .chain(docked.into_iter().map(|p| (p, true)))
    {
        for view in pane.read(cx).items_of_type::<TerminalView>() {
            let terminal = view.read(cx).terminal().read(cx);
            let state = terminal.agent();
            let service = terminal.service_address.as_ref();
            if let Some(key) = service {
                mounted.insert(key.clone(), id(pane.entity_id()));
            }
            let entry = service.and_then(|key| {
                cx.global::<Registry>()
                    .sessions
                    .entries
                    .get(&terminal::jeg_agents::Identity::terminal("", key))
            });
            let state = entry.map(|entry| &entry.state).unwrap_or(state);
            let Some(report) = &state.report else {
                continue;
            };
            let address = service
                .map(|key| format!("local/{key}"))
                .unwrap_or_else(|| id(view.entity_id()));
            let focused = view.focus_handle(cx).contains_focused(window, cx);
            let data = json!({
                "address": address, "kind": "terminal", "app": report.program,
                "program": super::programs::reported(&report.program,cx),
                "status": report.status.name(), "since": state.since_ms,
                "pinned": entry.map_or(state.pinned,|e|e.state.pinned),
                "label": entry.and_then(|e|e.label.as_ref()),
                "focused": focused, "paneId": id(pane.entity_id())
            });
            let identity = service
                .map(|address| Identity::terminal("", address))
                .unwrap_or_else(|| {
                    Identity::terminal(
                        "",
                        &format!("view-{}", view.read(cx).terminal().entity_id()),
                    )
                });
            rows.push(Row {
                identity,
                address,
                focused,
                docked,
                data,
                status: report.status,
                view: Some(id(view.entity_id())),
            });
        }
    }
    if let Some(panel) = workspace.panel::<AgentPanel>(cx)
        && let Some(thread) = panel.read(cx).active_agent_thread(cx)
    {
        let address = format!("native/{}", thread.entity_id());
        let focused = panel.focus_handle(cx).contains_focused(window, cx);
        let state = cx.global::<Registry>().native.get(&thread.entity_id());
        let status = status(thread.read(cx));
        let data = json!({
            "address":address, "kind":"native", "app":"native",
            "program":super::programs::reported("native",cx),
            "status":status.name(), "since":state.map(|s|s.since_ms),
            "pinned":false, "focused":focused, "paneId":null
        });
        rows.push(Row {
            identity: Identity::Native(thread.entity_id().to_string()),
            address,
            focused,
            docked: false,
            data,
            status,
            view: None,
        });
    }
    #[cfg(target_os = "linux")]
    service::append(&mut rows, &mounted, workspace, window, cx);
    rows
}

pub(super) fn contains(
    workspace: &Workspace,
    window: &Window,
    cx: &App,
    identity: &Identity,
) -> bool {
    rows(workspace, window, cx)
        .iter()
        .any(|row| &row.identity == identity)
}

fn aggregate(workspace: &Workspace, window: &Window, cx: &App) -> Value {
    let mut panes = HashMap::<String, Status>::new();
    let mut overall = Status::Idle;
    for row in rows(workspace, window, cx) {
        overall = overall.max(row.status);
        if let Some(id) = row.data["paneId"].as_str() {
            let status = panes.entry(id.to_owned()).or_default();
            *status = (*status).max(row.status);
        }
    }
    json!({"status":overall.name(),"panes":panes.into_iter().map(|(k,v)|(k,v.name())).collect::<HashMap<_,_>>()})
}

fn snapshot(workspace: &Workspace, window: &Window, cx: &App) -> Value {
    Value::Array(
        rows(workspace, window, cx)
            .into_iter()
            .map(|r| r.data)
            .collect(),
    )
}

pub(super) fn navigate(
    owner: &Entity<Workspace>,
    action: Option<Navigation>,
    published: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    let rows = rows(owner.read(cx), window, cx);
    let live = rows.iter().map(|r| r.address.clone()).collect::<Vec<_>>();
    let order = cx
        .global_mut::<Registry>()
        .orders
        .entry(owner.entity_id())
        .or_default();
    if action.is_none() {
        order.publish(published);
    }
    let ids = order.resolve(&live);
    let Some(action) = action else { return Ok(()) };
    let focused = rows.iter().find(|r| r.focused).map(|r| r.address.as_str());
    let target = action
        .target(&ids, focused)
        .ok_or_else(CommandError::target)?;
    if target.starts_with("native/") {
        owner
            .update(cx, |w, cx| w.focus_panel::<AgentPanel>(window, cx))
            .ok_or_else(CommandError::target)?;
        return Ok(());
    }
    if rows.iter().any(|r| r.address == target && r.docked) {
        owner
            .update(cx, |w, cx| w.focus_panel::<TerminalPanel>(window, cx))
            .ok_or_else(CommandError::target)?;
    }
    let row = rows
        .into_iter()
        .find(|r| r.address == target)
        .ok_or_else(CommandError::target)?;
    if let Some(view) = row.view.as_ref() {
        return super::panes::focus_terminal(owner, view, window, cx);
    }
    #[cfg(target_os = "linux")]
    return service::change(owner, row, "agent.peek", &Value::Null, window, cx);
    #[cfg(not(target_os = "linux"))]
    Err(CommandError::target())
}

pub(super) fn change(
    owner: &Entity<Workspace>,
    action: &str,
    args: Value,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    let row = rows(owner.read(cx), window, cx)
        .into_iter()
        .find(|r| args["address"] == r.address)
        .ok_or_else(CommandError::target)?;
    #[cfg(target_os = "linux")]
    return service::change(owner, row, action, &args, window, cx);
    #[cfg(not(target_os = "linux"))]
    Err(CommandError::new("unsupported", "No terminal service"))
}
