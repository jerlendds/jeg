//! Native controls for the local terminal service. Session discovery stays
//! outside mod snapshots, which only expose terminals in the caller's workspace.
use super::{panes, show_error};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::{DismissEvent, Focusable, Global, PromptLevel, Task, WeakEntity};
use picker::{Picker, PickerDelegate};
use std::{collections::HashSet, sync::Arc};
use terminal::jeg_service::{
    Client, Info, Reply, Request, Status,
    linux::{
        self,
        service::{self, Change, Report},
    },
};
use terminal_view::terminal_panel::TerminalPanel;
use ui::{ListItem, Toggleable, prelude::*};
use workspace::{Toast, Workspace, notifications::NotificationId};

gpui::actions!(
    jeg,
    [
        /// Find and open a live terminal on this computer.
        TerminalSessions,
        /// Start a fresh shell in the focused local terminal.
        RestartShell,
        /// Restart the local Jeg daemon and recover kept terminals as new shells.
        RestartDaemon,
    ]
);

#[derive(Default)]
struct Startup(Option<Task<Result<Option<Report>>>>);
impl Global for Startup {}

pub(super) fn init(cx: &mut App) {
    if !service::enabled() {
        return;
    }
    let task = cx.background_executor().spawn(async {
        match service::desktop_start() {
            Ok(report) => Ok(Some(report)),
            Err(error) => {
                log::warn!("Could not set up the jegd user service: {error:#}");
                linux::ready().with_context(|| format!("Could not start jegd. {error:#}"))?;
                Ok(None)
            }
        }
    });
    cx.set_global(Startup(Some(task)));
}

pub(super) fn register(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
    // The first workspace consumes the result, even if startup finished before
    // the first window opened. Later windows do not repeat the notification.
    if let Some(task) = cx.default_global::<Startup>().0.take() {
        cx.spawn(async move |owner, cx| {
            let result = task.await;
            let _ = owner.update(cx, |workspace, cx| match result {
                Ok(Some(report)) => notify_change(workspace, report, cx),
                Ok(None) => {}
                Err(error) => show_error(workspace, error, cx),
            });
        })
        .detach();
    }
    workspace.register_action(|_, _: &TerminalSessions, window, cx| {
        load(Action::Open, window, cx);
    });
    workspace.register_action(|_, _: &RestartDaemon, window, cx| {
        load(Action::Daemon, window, cx);
    });
    workspace.register_action(|workspace, _: &RestartShell, window, cx| {
        let focused = panes::terminal_views(workspace, cx)
            .into_iter()
            .find(|view| view.focus_handle(cx).contains_focused(window, cx))
            .and_then(|view| view.read(cx).terminal().read(cx).service_address.clone());
        load(Action::Shell(focused), window, cx);
    });
}

fn notify_change(workspace: &mut Workspace, report: Report, cx: &mut Context<Workspace>) {
    let Some(change) = report.change else { return };
    let summary = match change {
        Change::Installed => "Installed and enabled jegd.",
        Change::Updated => "Updated jegd.",
        Change::Enabled => "Enabled jegd at sign-in.",
        Change::Started => "Started the jegd user service.",
        Change::Repaired => "Restored the jegd command.",
    };
    let pending = if report.pending {
        " Restart to use the new build immediately."
    } else {
        ""
    };
    let toast = Toast::new(
        NotificationId::unique::<Startup>(),
        format!(
            "{summary}{pending} Press Ctrl+Shift+P and choose “jeg: restart daemon” for all terminals or “jeg: restart shell” for one."
        ),
    );
    let toast = if report.pending {
        toast.on_click("Restart daemon…", |window, cx| {
            window.dispatch_action(Box::new(RestartDaemon), cx)
        })
    } else {
        toast.on_click("Terminal sessions", |window, cx| {
            window.dispatch_action(Box::new(TerminalSessions), cx)
        })
    };
    workspace.show_toast(toast, cx);
}

enum Action {
    Open,
    Shell(Option<String>),
    Daemon,
}

fn live_sessions() -> Result<(i32, Vec<Info>)> {
    let (pid, Reply::List(mut sessions)) = Client.call_with_pid(Request::List)? else {
        bail!("Unexpected jegd session list");
    };
    sessions.retain(|info| info.status.live());
    sessions.sort_by_cached_key(|info| {
        std::cmp::Reverse(
            info.address
                .trim_start_matches('t')
                .parse::<u64>()
                .unwrap_or_default(),
        )
    });
    Ok((pid, sessions))
}

fn load(action: Action, window: &mut Window, cx: &mut Context<Workspace>) {
    let task = cx.background_executor().spawn(async {
        linux::ready().context("Cannot start the local terminal service")?;
        live_sessions().context("Cannot list local terminals")
    });
    cx.spawn_in(window, async move |owner, cx| {
        let result = task.await;
        let _ = owner.update_in(cx, |workspace, window, cx| {
            let (pid, mut sessions) = match result {
                Ok(list) => list,
                Err(error) => return show_error(workspace, error, cx),
            };
            if workspace.has_active_modal(window, cx) {
                return;
            }
            if matches!(action, Action::Daemon) {
                let kept = sessions.iter().filter(|s| s.keep).count();
                let detail = match sessions.len() {
                    0 => "No local terminals are running.".to_owned(),
                    1 if kept == 1 => "This ends the program in your only local terminal and starts a fresh shell in its last folder.".to_owned(),
                    1 => "This ends your only local terminal. It is not marked for recovery.".to_owned(),
                    total => format!("This ends programs in all {total} local terminals, including any open on your phone. Jeg will reopen {kept} of them with fresh shells."),
                };
                confirm_restart("Restart the local Jeg daemon?", detail, "Restart daemon", window, cx, move || {
                    let new_pid = service::restart(pid as u32)?;
                    Ok(format!("Restarted jegd (PID {new_pid})."))
                });
                return;
            }
            if let Action::Shell(Some(address)) = &action
                && let Some(index) = sessions.iter().position(|s| s.address == *address)
            {
                return restart_shell(pid, sessions.swap_remove(index), window, cx);
            }
            let open = panes::terminal_views(workspace, cx).into_iter()
                .filter_map(|view| view.read(cx).terminal().read(cx).service_address.clone())
                .collect();
            let delegate = Sessions {
                owner: owner.clone(), pid, sessions, open,
                restart: matches!(action, Action::Shell(_)),
                matches: Vec::new(), selected: 0,
            };
            workspace.toggle_modal(window, cx, move |window, cx| Picker::uniform_list(delegate, window, cx));
        });
    }).detach();
}

fn confirm_restart(
    title: &str,
    detail: String,
    label: &str,
    window: &mut Window,
    cx: &mut Context<Workspace>,
    run: impl FnOnce() -> Result<String> + Send + 'static,
) {
    let answer = window.prompt(
        PromptLevel::Warning,
        title,
        Some(&detail),
        &["Cancel", label],
        cx,
    );
    cx.spawn(async move |owner, cx| {
        if answer.await != Ok(1) {
            return;
        }
        let result = cx.background_executor().spawn(async move { run() }).await;
        let _ = owner.update(cx, |workspace, cx| match result {
            Ok(message) => workspace.show_toast(
                Toast::new(NotificationId::unique::<Startup>(), message).autohide(),
                cx,
            ),
            Err(error) => show_error(workspace, error.context("Restart failed"), cx),
        });
    })
    .detach();
}

fn restart_shell(pid: i32, info: Info, window: &mut Window, cx: &mut Context<Workspace>) {
    let detail = format!(
        "End {} in {} and start a fresh shell in {}? Dependent sessions also end. Other terminals stay open.",
        info.process,
        info.address,
        info.cwd.display()
    );
    confirm_restart(
        "Restart this shell?",
        detail,
        "Restart shell",
        window,
        cx,
        move || {
            Client
                .call_for_pid(pid, Request::Restart(info.address.clone()))?
                .frame()?;
            Ok(format!("Restarted shell {}.", info.address))
        },
    );
}

struct Sessions {
    owner: WeakEntity<Workspace>,
    pid: i32,
    sessions: Vec<Info>,
    open: HashSet<String>,
    restart: bool,
    matches: Vec<usize>,
    selected: usize,
}

impl PickerDelegate for Sessions {
    type ListItem = ListItem;
    fn name() -> &'static str {
        "Jeg terminal sessions"
    }
    fn placeholder_text(&self, _: &mut Window, _: &mut App) -> Arc<str> {
        if self.restart {
            "Select a shell to restart…"
        } else {
            "Find a local terminal by ID, process or folder…"
        }
        .into()
    }
    fn no_matches_text(&self, _: &mut Window, _: &mut App) -> Option<SharedString> {
        Some(
            if self.sessions.is_empty() {
                "No running local terminals"
            } else {
                "No matching terminals"
            }
            .into(),
        )
    }
    fn match_count(&self) -> usize {
        self.matches.len()
    }
    fn selected_index(&self) -> usize {
        self.selected
    }
    fn set_selected_index(&mut self, index: usize, _: &mut Window, _: &mut Context<Picker<Self>>) {
        self.selected = index;
    }
    fn update_matches(
        &mut self,
        query: String,
        _: &mut Window,
        _: &mut Context<Picker<Self>>,
    ) -> Task<()> {
        let query = query.trim().to_lowercase();
        self.matches = self
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(i, info)| {
                let text = format!("{} {} {}", info.address, info.process, info.cwd.display())
                    .to_lowercase();
                query
                    .split_whitespace()
                    .all(|word| text.contains(word))
                    .then_some(i)
            })
            .collect();
        self.selected = 0;
        Task::ready(())
    }
    fn render_match(
        &self,
        index: usize,
        selected: bool,
        _: &mut Window,
        _: &mut Context<Picker<Self>>,
    ) -> Option<ListItem> {
        let info = &self.sessions[*self.matches.get(index)?];
        let state = if self.open.contains(&info.address) {
            "Open here"
        } else if !info.keep {
            "Parked · resume"
        } else if info.status == Status::Recovered {
            "Recovered"
        } else {
            "Running"
        };
        Some(
            ListItem::new(index)
                .inset(true)
                .toggle_state(selected)
                .child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(Icon::new(IconName::Terminal))
                                .child(Label::new(info.address.clone()).color(Color::Accent))
                                .child(Label::new(info.process.clone()).truncate())
                                .child(div().flex_1())
                                .child(
                                    Label::new(state).size(LabelSize::Small).color(Color::Muted),
                                ),
                        )
                        .child(
                            Label::new(info.cwd.to_string_lossy().into_owned())
                                .size(LabelSize::Small)
                                .color(Color::Muted)
                                .truncate(),
                        ),
                ),
        )
    }
    fn dismissed(&mut self, _: &mut Window, _: &mut Context<Picker<Self>>) {}
    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<Picker<Self>>) {
        let Some(index) = self.matches.get(self.selected) else {
            return;
        };
        let info = self.sessions[*index].clone();
        let owner = self.owner.clone();
        let pid = self.pid;
        let restart = self.restart;
        cx.emit(DismissEvent);
        window.defer(cx, move |window, cx| {
            let _ = owner.update(cx, |workspace, cx| {
                if restart {
                    restart_shell(pid, info, window, cx);
                } else {
                    open_session(workspace, pid, info, window, cx);
                }
            });
        });
    }
}

fn open_session(
    workspace: &mut Workspace,
    pid: i32,
    info: Info,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let address = info.address;
    let target = format!("local/{address}");
    if let Ok((pane, view, center)) = panes::terminal_target(workspace, &target, cx) {
        if !center {
            workspace.focus_panel::<TerminalPanel>(window, cx);
        }
        pane.update(cx, |pane, cx| {
            if let Some(index) = pane.index_for_item(&view) {
                pane.activate_item(index, true, true, window, cx);
            }
        });
        return;
    }

    let project = workspace.project().clone();
    if !project.read(cx).is_local()
        || project.read(cx).is_via_remote_server()
        || !service::enabled()
    {
        return show_error(
            workspace,
            anyhow::anyhow!(
                "Open {target} in a local workspace with the terminal service enabled."
            ),
            cx,
        );
    }
    let task = cx.background_executor().spawn(async move {
        let frame = Client
            .call_for_pid(pid, Request::Read(address.clone(), u64::MAX))?
            .frame()?;
        ensure!(frame.info.status.live(), "The terminal has closed");
        if !frame.info.keep {
            Client.call_for_pid(pid, Request::Keep(address.clone()))?;
        }
        Ok::<_, anyhow::Error>(address)
    });
    cx.spawn_in(window, async move |owner, cx| {
        let result = async {
            let address = task.await?;
            let terminal = project
                .update(cx, |p, cx| {
                    p.restore_terminal_shell(None, Some(address.clone()), cx)
                })
                .await?;
            ensure!(
                terminal.read_with(cx, |terminal, _| terminal.service_address.as_ref()
                    == Some(&address)),
                "Could not reconnect to {address}"
            );
            Ok::<_, anyhow::Error>(terminal)
        }
        .await;
        let _ = owner.update_in(cx, |workspace, window, cx| {
            let pane = workspace.active_pane().clone();
            if let Err(error) =
                result.and_then(|t| panes::add_terminal(workspace, t, pane, None, None, window, cx))
            {
                show_error(workspace, error, cx);
            }
        });
    })
    .detach();
}
