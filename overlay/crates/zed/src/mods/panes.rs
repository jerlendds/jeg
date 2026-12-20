//! Connects the workspace's panes to the terminals and mods inside them.
use super::{
    ModView, Mods, ModsPanel, Permission,
    catalog::Surface,
    commands::{CommandError, id, snapshots::Providers},
    layout::mount_slot,
    show_error,
};
use anyhow::{Context as _, Result, anyhow};
use gpui::{
    AnyView, App, AppContext as _, Context, Entity, EntityId, Focusable as _, Hsla, Window,
};
use project::git_store::{GitStoreEvent, RepositoryEvent};
use serde_json::{Map, Value};
use std::{collections::HashMap, path::PathBuf};
use task::{HideStrategy, SpawnInTerminal, TaskId};
use terminal::{Color, Modes, Terminal};
use terminal_view::{TerminalView, terminal_element::convert_color, terminal_panel::TerminalPanel};
use theme::ActiveTheme as _;
use workspace::{
    ItemHandle, Pane, SplitDirection, Workspace,
    jeg_layout::{self, ModSlot},
    jeg_panes::{HeaderSlot, Host, Item, Scroll},
};

/// The mod drawn as a pane's header.
pub(super) struct Header {
    slot: ModSlot,
    terminal: Option<String>,
    view: Entity<ModView>,
}

pub(super) type Headers = HashMap<EntityId, Header>;

pub(super) fn init(cx: &mut App) {
    cx.set_global(Host {
        describe,
        program_background,
        headers,
        is_watched,
        changed: Providers::changed,
    });
}

/// Redraw a workspace when a pane's branch may have changed.
pub(super) fn observe(workspace: &Workspace, cx: &mut Context<Workspace>) {
    let git = workspace.project().read(cx).git_store().clone();
    cx.subscribe(&git, |_, _, event, cx| {
        if matches!(
            event,
            GitStoreEvent::RepositoryAdded
                | GitStoreEvent::RepositoryRemoved(_)
                | GitStoreEvent::RepositoryUpdated(
                    _,
                    RepositoryEvent::HeadChanged | RepositoryEvent::BranchListChanged,
                    _
                )
        ) {
            cx.notify();
        }
    })
    .detach();
}

fn describe(item: &dyn ItemHandle, cx: &App) -> Item {
    if let Some(view) = item.downcast::<ModView>() {
        return Item {
            mod_id: Some(view.read(cx).definition.id.clone()),
            ..Item::default()
        };
    }
    let Some(view) = item.downcast::<TerminalView>() else {
        return Item::default();
    };
    let terminal = view.read(cx).terminal().read(cx);
    Item {
        terminal: Some(id(view.entity_id())),
        folder: terminal.working_directory(),
        scroll: scroll(terminal),
        program: super::programs::identity(terminal, cx),
        agent: super::agents::state(terminal, cx)
            .report
            .as_ref()
            .map(|report| workspace::jeg_panes::Agent {
                app: report.program.clone(),
                status: report.status.name().into(),
            }),
        ..Item::default()
    }
}

fn scroll(terminal: &Terminal) -> Option<Scroll> {
    let content = terminal.last_content();
    let (total, len) = (content.total_lines, content.screen_lines);
    let from_bottom = content.display_offset;
    (!content.mode.contains(Modes::ALT_SCREEN)).then(|| Scroll {
        total,
        offset: total.saturating_sub(len + from_bottom),
        len,
        from_bottom,
    })
}

fn program_background(item: &dyn ItemHandle, cx: &App) -> Option<Hsla> {
    let view = item.downcast::<TerminalView>()?;
    let content = view.read(cx).terminal().read(cx).last_content();
    if !content.mode.contains(Modes::ALT_SCREEN) {
        return None;
    }
    let cells = content
        .cells
        .iter()
        .map(|cell| (!cell.is_inverse()).then(|| cell.background()));
    let color = covering(cells, content.columns * content.screen_lines)?;
    Some(convert_color(&color, cx.theme()))
}

/// The color that a program painted on more than half of the screen.
fn covering(cells: impl Iterator<Item = Option<Color>> + Clone, screen: usize) -> Option<Color> {
    let is_painted = |color: &Color| !terminal::is_default_background_color(*color);
    // Only a majority can be left over after pairing off different colors.
    let (candidate, _) = cells
        .clone()
        .fold((None, 0_usize), |(candidate, count), color| {
            if count == 0 {
                (color, 1)
            } else if candidate == color {
                (candidate, count + 1)
            } else {
                (candidate, count - 1)
            }
        });
    let candidate = candidate.filter(is_painted)?;
    let count = cells.filter(|color| *color == Some(candidate)).count();
    (count * 2 > screen).then_some(candidate)
}

fn is_watched(workspace: &Workspace, cx: &App) -> bool {
    let owner = workspace.weak_handle();
    cx.global::<Mods>().0.read(cx).views.iter().any(|view| {
        view.upgrade().is_some_and(|view| {
            let view = view.read(cx);
            // The first worker turn needs pane data before it can subscribe.
            view.workspace == owner && view.definition.allows(Permission::ReadPanes)
        })
    })
}

fn headers(
    workspace: &Workspace,
    slot: Option<&ModSlot>,
    panes: &[HeaderSlot],
    window: &mut Window,
    cx: &mut App,
) -> Vec<Option<AnyView>> {
    let Some(panel) = workspace.panel::<ModsPanel>(cx) else {
        return panes.iter().map(|_| None).collect();
    };
    let is_current = |pane: EntityId, header: &Header| {
        slot == Some(&header.slot)
            && panes
                .iter()
                .any(|slot| slot.pane == pane && slot.terminal == header.terminal)
    };
    // Don't lease the panel on ordinary frames.
    let mut mounted = panel.read(cx).headers.iter();
    if mounted.any(|(pane, header)| !is_current(*pane, header)) {
        panel.update(cx, |panel, _| {
            panel
                .headers
                .retain(|pane, header| is_current(*pane, header))
        });
    }
    panes
        .iter()
        .map(|pane| Some(header(workspace, &panel, slot?, pane, window, cx)?.into()))
        .collect()
}

fn header(
    workspace: &Workspace,
    panel: &Entity<ModsPanel>,
    slot: &ModSlot,
    pane: &HeaderSlot,
    window: &Window,
    cx: &mut App,
) -> Option<Entity<ModView>> {
    let cached = panel
        .read(cx)
        .headers
        .get(&pane.pane)
        .map(|h| h.view.clone());
    // Pane and terminal IDs last for one session. Keep them out of saved state.
    let view = mount_slot(
        workspace,
        slot,
        cached.as_ref(),
        Surface::Header,
        |props| header_props(&props, pane.pane, pane.terminal.clone()),
        window,
        cx,
    )?;
    if cached.as_ref() == Some(&view) {
        return Some(view);
    }
    panel.update(cx, |panel, _| {
        let header = Header {
            slot: slot.clone(),
            terminal: pane.terminal.clone(),
            view: view.clone(),
        };
        panel.headers.insert(pane.pane, header)
    });
    Some(view)
}

fn header_props(authored: &Value, pane: EntityId, terminal: Option<String>) -> Value {
    let mut props = authored.as_object().cloned().unwrap_or_else(Map::new);
    props.insert("pane".into(), id(pane).into());
    props.insert("terminal".into(), terminal.into());
    Value::Object(props)
}

pub(super) fn terminal_views(workspace: &Workspace, cx: &App) -> Vec<Entity<TerminalView>> {
    let panel = workspace.panel::<TerminalPanel>(cx);
    let dock = panel
        .as_ref()
        .map(|panel| panel.read(cx).panes())
        .unwrap_or_default();
    let mut views = workspace
        .center_panes()
        .into_iter()
        .chain(dock)
        .flat_map(|pane| pane.read(cx).items_of_type::<TerminalView>())
        .collect::<Vec<_>>();
    if let Some(panel) = workspace.panel::<agent_ui::AgentPanel>(cx)
        && let Some(view) = panel.read(cx).visible_terminal_view()
        && !views.contains(view)
    {
        views.push(view.clone());
    }
    views
}

pub(super) fn terminals(workspace: &Workspace, window: &Window, cx: &App) -> Value {
    let mut rows = terminal_views(workspace, cx)
        .into_iter()
        .map(|view| {
            let terminal = view.read(cx).terminal().read(cx);
            let view_id = id(view.entity_id());
            let address = terminal
                .service_address
                .as_ref()
                .map(|key| format!("local/{key}"))
                .unwrap_or_else(|| view_id.clone());
            let content = terminal.last_content();
            let selection = content.selection.map(|range| {
                let history = content.total_lines.saturating_sub(content.screen_lines);
                let point = |p: terminal::Point| {
                    serde_json::json!({
                        "row":history.saturating_add_signed(p.line as isize), "col":p.column
                    })
                };
                serde_json::json!({"start":point(range.start),"end":point(range.end)})
            });
            serde_json::json!({
                "selection":selection,
                "address":address, "view":view_id, "cwd":terminal.working_directory(),
                "focused":view.focus_handle(cx).contains_focused(window,cx),
                "block":jeg_layout::contains_view(workspace,view.entity_id()),
            })
        })
        .collect::<Vec<_>>();
    #[cfg(target_os = "linux")]
    super::agents::service::append_terminals(&mut rows, cx);
    Value::Array(rows)
}

/// Focus a terminal where a layout shows it, or else in its pane.
pub(super) fn terminal_target(
    owner: &Entity<Workspace>,
    terminal: &str,
    cx: &App,
) -> Result<(Entity<Pane>, Entity<TerminalView>, bool), CommandError> {
    let workspace = owner.read(cx);
    let find = |pane: &Entity<Pane>| {
        let mut views = pane.read(cx).items_of_type::<TerminalView>();
        let view = views.find(|view| {
            id(view.entity_id()) == terminal
                || terminal.strip_prefix("local/").is_some_and(|key| {
                    view.read(cx).terminal().read(cx).service_address.as_deref() == Some(key)
                })
        })?;
        Some((pane.clone(), view))
    };
    let center = workspace.center_panes().into_iter().find_map(find);
    let docked = || {
        let panel = workspace.panel::<TerminalPanel>(cx)?;
        panel.read(cx).panes().into_iter().find_map(find)
    };
    let is_in_center = center.is_some();
    let (pane, view) = center.or_else(docked).ok_or_else(CommandError::target)?;
    Ok((pane, view, is_in_center))
}

pub(super) fn focus_terminal(
    owner: &Entity<Workspace>,
    terminal: &str,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    let workspace = owner.read(cx);
    let (pane, view, is_in_center) = terminal_target(owner, terminal, cx)?;
    if jeg_layout::contains_view(workspace, view.entity_id()) {
        window.focus(&view.focus_handle(cx), cx);
        return Ok(());
    }
    if (is_in_center && !jeg_layout::editor_is_visible(workspace, cx))
        || (!is_in_center
            && !workspace
                .panel::<TerminalPanel>(cx)
                .is_some_and(|p| p.focus_handle(cx).contains_focused(window, cx)))
    {
        return Err(CommandError::target());
    }
    pane.update(cx, |pane, cx| {
        let index = pane
            .index_for_item(&view)
            .ok_or_else(CommandError::target)?;
        pane.activate_item(index, true, true, window, cx);
        Ok(())
    })
}

/// Open a terminal beside a pane. `argv` runs as given, without a shell in
/// between; when empty, the terminal starts the usual shell.
pub(super) struct TerminalLaunch {
    pub direction: Option<SplitDirection>,
    pub argv: Vec<String>,
    pub launcher: Option<String>,
    pub folder: Option<PathBuf>,
    pub name: Option<String>,
}

pub(super) fn open_terminal(
    owner: &Entity<Workspace>,
    pane: Entity<Pane>,
    launch: TerminalLaunch,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    let workspace = owner.read(cx);
    let project = workspace.project().clone();
    if !project.read(cx).supports_terminal(cx) {
        return Err(CommandError::new(
            "unsupported",
            "This project cannot open terminals",
        ));
    }
    let TerminalLaunch {
        direction,
        argv,
        launcher,
        folder,
        name,
    } = launch;
    let folder = folder
        .or_else(|| {
            pane.read(cx)
                .active_item()
                .and_then(|item| describe(item.as_ref(), cx).folder)
        })
        .or_else(|| terminal_view::default_working_directory(workspace, cx));
    let task = if let Some(id) = launcher.clone() {
        let argv = super::programs::launch(project.read(cx), &id, cx)?;
        let mut task = spawn(argv, project.read(cx).first_project_directory(cx))
            .ok_or_else(CommandError::arguments)?;
        task.id = TaskId(format!("jeg-launcher:{id}"));
        task.label = id.clone();
        task.command_label = id.clone();
        task.full_label = id;
        Some(task)
    } else {
        spawn(argv, folder.clone())
    };
    let terminal = project.update(cx, |project, cx| match task {
        Some(task) => project.create_terminal_task(task, cx),
        None => project.create_terminal_shell(folder, cx),
    });
    owner.update(cx, |_, cx| {
        cx.spawn_in(window, async move |workspace, cx| {
            let terminal = terminal.await;
            workspace
                .update_in(cx, |workspace, window, cx| {
                    let opened = terminal.and_then(|terminal| {
                        add_terminal(workspace, terminal, pane, direction, name, window, cx)
                    });
                    if opened.is_ok()
                        && let Some(id) = launcher
                    {
                        super::programs::picked(&project, id, cx);
                    }
                    if let Err(error) = opened.context("Couldn't open a terminal") {
                        show_error(workspace, error, cx);
                    }
                })
                .ok();
        })
        .detach();
    });
    Ok(())
}

fn spawn(argv: Vec<String>, cwd: Option<PathBuf>) -> Option<SpawnInTerminal> {
    let label = argv.join(" ");
    let mut argv = argv.into_iter();
    Some(SpawnInTerminal {
        command: Some(argv.next()?),
        args: argv.collect(),
        id: TaskId(format!("jeg:{label}")),
        full_label: label.clone(),
        command_label: label.clone(),
        label,
        cwd,
        use_new_terminal: true,
        allow_concurrent_runs: true,
        hide: HideStrategy::Always,
        ..SpawnInTerminal::default()
    })
}

pub(super) fn add_terminal(
    workspace: &mut Workspace,
    terminal: Entity<Terminal>,
    pane: Entity<Pane>,
    direction: Option<SplitDirection>,
    name: Option<String>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<()> {
    // It may have closed while the program started.
    if !workspace.center_panes().contains(&&pane) {
        return Err(anyhow!("the pane to split has closed"));
    }
    let (owner, database) = (workspace.weak_handle(), workspace.database_id());
    let project = workspace.project().downgrade();
    let view = cx.new(|cx| TerminalView::new(terminal, owner, database, project, window, cx));
    // Focusing it would close a modal opened in the meantime.
    let focus = !workspace.has_active_modal(window, cx);
    if name.is_some() {
        view.update(cx, |view, cx| view.set_custom_title(name, cx));
    }
    let pane = if let Some(direction) = direction {
        workspace.split_pane(pane, direction, window, cx)
    } else {
        pane
    };
    workspace.add_item(pane, Box::new(view), None, focus, focus, window, cx);
    Ok(())
}

#[cfg(test)]
#[path = "panes/tests.rs"]
mod tests;
