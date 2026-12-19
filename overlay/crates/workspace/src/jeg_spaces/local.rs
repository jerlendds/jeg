//! Explicit local commands. Merely opening a native workspace does not enroll it.
use super::*;
use gpui::{Action as GpuiAction, Global, PromptLevel, Task};
use schemars::JsonSchema;
use serde::Deserialize;
use util::ResultExt as _;

pub struct TerminalInfo(pub fn(&Workspace, &App) -> Option<(std::path::PathBuf, Option<String>)>);
impl Global for TerminalInfo {}

#[derive(Clone, Deserialize, PartialEq, JsonSchema, GpuiAction)]
#[action(namespace = jeg)]
#[serde(deny_unknown_fields)]
pub struct SessionCommand {
    pub command: Command,
    #[serde(default = "default_focus")]
    pub focus: bool,
}
fn default_focus() -> bool {
    true
}

#[derive(Clone, Deserialize, PartialEq, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    NewSpace,
    NewTab,
    NextSpace,
    PreviousSpace,
    NextTab,
    PreviousTab,
    RenameSpace(String),
    RenameTab(String),
    RenameById(String, String),
    MoveById(String, usize),
    Select(String),
    MoveSpace(usize),
    MoveTab(usize),
    CloseTab,
    CloseSpace,
    Settle,
    Unsettle,
    AdoptLabel,
}

struct Local {
    cwd: Option<String>,
}
impl Host for Local {
    fn live_cwd(&self, _: &Tab, _: &str) -> Option<String> {
        self.cwd.clone()
    }
    fn valid_dir(&self, path: &str) -> bool {
        std::path::Path::new(path).is_dir()
    }
    fn home(&self) -> String {
        util::paths::home_dir().to_string_lossy().into_owned()
    }
    fn dirty(&self, _: &str, _: &Tab) -> bool {
        false
    }
    fn commit(&mut self, _: u64, _: &Tree, removed: &BTreeMap<String, bool>) -> Result<(), Error> {
        if removed.is_empty() {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }
}

#[derive(Default)]
struct LocalStore {
    session: Option<Session>,
    writer: Option<Task<()>>,
}
impl Global for LocalStore {}

impl MultiWorkspace {
    pub(crate) fn restore_jeg_window(
        &mut self,
        key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.jeg_window = Some(key.clone());
        let session = match cx.default_global::<LocalStore>().session.clone() {
            Some(s) => s,
            None => match Session::load("local", cx) {
                Ok(s) => s,
                Err(_) => return,
            },
        };
        cx.default_global::<LocalStore>()
            .session
            .get_or_insert_with(|| session.clone());
        let Some((space, _)) = session
            .cursor(&key)
            .and_then(|c| session.tree().lookup(&c.tab))
        else {
            return;
        };
        let ws = self.workspace().read(cx);
        if ws.project().read(cx).is_local() && ws.jeg_space_key().as_ref() == Some(&space.workspace)
        {
            // Native restore wins if the saved panes no longer exist.
            let _ = self.focus_jeg_session(&session, &key, window, cx);
        }
    }

    pub fn jeg_chrome_command(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Error> {
        self.try_jeg_command(
            &SessionCommand {
                command,
                focus: true,
            },
            None,
            window,
            cx,
        )
    }

    pub(crate) fn jeg_command(
        &mut self,
        request: &SessionCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_jeg_command(request, None, window, cx);
    }
    fn run_jeg_command(
        &mut self,
        request: &SessionCommand,
        confirmation: Option<(String, u64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.try_jeg_command(request, confirmation, window, cx);
        if let Err(error) = result {
            let message = match error {
                Error::Dirty => "Save dirty files before closing the session.",
                Error::Missing => "Create or select a space first.",
                Error::Unavailable => "This session or workspace is unavailable.",
                Error::Conflict => "The session changed. Try again.",
                _ => "Invalid session command.",
            };
            drop(window.prompt(PromptLevel::Warning, message, None, &["OK"], cx));
        }
    }

    fn try_jeg_command(
        &mut self,
        request: &SessionCommand,
        confirmation: Option<(String, u64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Error> {
        let mut session = match cx.default_global::<LocalStore>().session.clone() {
            Some(s) => s,
            None => Session::load("local", cx)?,
        };
        let win = self
            .jeg_window
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let ws = self.workspace().read(cx);
        if !ws.project().read(cx).is_local() {
            return Err(Error::Unavailable);
        }
        let key = ws.jeg_space_key().ok_or(Error::Unavailable)?;
        let terminal = cx
            .try_global::<TerminalInfo>()
            .and_then(|info| (info.0)(ws, cx));
        let mut host = Local {
            cwd: terminal
                .as_ref()
                .map(|(cwd, _)| cwd.to_string_lossy().into_owned()),
        };
        let active = ws
            .center_panes()
            .iter()
            .position(|p| *p == ws.active_pane());
        let zoom = ws.is_pane_maximized() || ws.active_pane().read(cx).is_zoomed();
        let remember = |session: &mut Session, host: &mut Local| -> Result<(), Error> {
            if let Some(index) = active
                && let Some(c) = session.cursor(&win)
                && let Some((space, tab)) = session.tree().lookup(&c.tab)
                && space.workspace == key
                && let Some(id) = tab.layout.at_slot(index)
            {
                session.apply(
                    &win,
                    Action::Focus {
                        pane: id.to_owned(),
                        zoom,
                    },
                    host,
                )?;
            }
            Ok(())
        };
        remember(&mut session, &mut host)?;
        let current = session
            .cursor(&win)
            .and_then(|c| session.tree().lookup(&c.tab))
            .filter(|(s, _)| s.workspace == key)
            .or_else(|| {
                session
                    .tree()
                    .spaces
                    .iter()
                    .find(|s| s.workspace == key)
                    .map(|s| (s, &s.tabs[0]))
            });
        let space = || current.map(|(s, _)| s.id.clone()).ok_or(Error::Missing);
        let tab = || current.map(|(_, t)| t.id.clone()).ok_or(Error::Missing);
        let layout = || {
            ws.jeg_session_layout(|slot, _| Layout::pane(slot, Content::Editor))
                .ok_or(Error::Unavailable)
        };
        let mut navigate = false;
        use Command::*;
        let action = match &request.command {
            NewSpace => Action::New {
                workspace: key.clone(),
                cwd: host
                    .cwd
                    .clone()
                    .or_else(|| {
                        ws.project()
                            .read(cx)
                            .visible_worktrees(cx)
                            .next()
                            .map(|w| w.read(cx).abs_path().to_string_lossy().into_owned())
                    })
                    .filter(|p| host.valid_dir(p)),
                layout: layout()?,
                focus: request.focus,
            },
            NewTab => Action::NewTab {
                space: space()?,
                cwd: None,
                layout: layout()?,
                focus: request.focus,
            },
            RenameById(id, name) => Action::Rename(id.clone(), Some(name.clone())),
            MoveById(id, index) => Action::Move(id.clone(), *index),
            RenameSpace(name) => Action::Rename(space()?, Some(name.clone())),
            RenameTab(name) => Action::Rename(tab()?, Some(name.clone())),
            AdoptLabel => Action::Rename(
                tab()?,
                Some(
                    terminal
                        .and_then(|(_, label)| label)
                        .ok_or(Error::Missing)?,
                ),
            ),
            MoveSpace(to) => Action::Move(space()?, *to),
            MoveTab(to) => Action::Move(tab()?, *to),
            CloseSpace | CloseTab => {
                let target = if matches!(request.command, CloseSpace) {
                    space()?
                } else {
                    tab()?
                };
                let expected = (target.clone(), session.tree().revision);
                if confirmation
                    .as_ref()
                    .is_some_and(|value| *value != expected)
                {
                    return Err(Error::Conflict);
                }
                if confirmation.is_none()
                    && (matches!(request.command, CloseSpace) || current.unwrap().0.tabs.len() == 1)
                {
                    let answer = window.prompt(
                        PromptLevel::Warning,
                        "Remove this space and its session tabs?",
                        Some("Editor items will stay open."),
                        &["Remove", "Cancel"],
                        cx,
                    );
                    let request = request.clone();
                    cx.spawn_in(window, async move |this, cx| {
                        if answer.await == Ok(0) {
                            this.update_in(cx, |this, window, cx| {
                                this.run_jeg_command(&request, Some(expected), window, cx)
                            })
                            .log_err();
                        }
                    })
                    .detach();
                    return Ok(());
                }
                Action::Close {
                    id: target,
                    confirmed: confirmation.is_some(),
                }
            }
            Settle | Unsettle => Action::Settle(matches!(request.command, Settle)),
            Select(id) => {
                navigate = true;
                Action::Select(id.clone())
            }
            NextSpace | PreviousSpace | NextTab | PreviousTab => {
                navigate = true;
                let level = if matches!(request.command, NextSpace | PreviousSpace) {
                    Level::Space
                } else {
                    Level::Tab
                };
                if matches!(request.command, NextSpace | NextTab) {
                    Action::Next(level)
                } else {
                    Action::Prev(level)
                }
            }
        };
        if let Some((_, t)) = current
            && session.cursor(&win).is_none_or(|c| c.tab != t.id)
            && !matches!(request.command, NewSpace | Select(_))
        {
            session.apply(&win, Action::Select(t.id.clone()), &mut host)?;
        }
        self.apply_jeg_session(&mut session, &win, action, &mut host, cx)?;
        if request.focus && matches!(request.command, NewSpace | NewTab) {
            remember(&mut session, &mut host)?;
        }
        if navigate {
            self.focus_jeg_session(&session, &win, window, cx)?;
        }
        if self.jeg_window.is_none() {
            self.jeg_window = Some(win);
            self.serialize(cx);
        }
        let save = session.save(cx);
        let previous = cx.default_global::<LocalStore>().writer.take();
        let writer = cx.spawn(async move |_, _| {
            if let Some(previous) = previous {
                previous.await
            }
            save.await.log_err();
        });
        *cx.default_global::<LocalStore>() = LocalStore {
            session: Some(session),
            writer: Some(writer),
        };
        cx.notify();
        Ok(())
    }
}

impl Workspace {
    fn chrome_selection<'a>(
        &self,
        session: &'a Session,
        cx: &App,
    ) -> (Option<&'a Cursor>, Option<(&'a Space, &'a Tab)>) {
        let cursor = self
            .multi_workspace()
            .and_then(|m| m.upgrade())
            .and_then(|m| session.cursor(m.read(cx).jeg_window.as_deref()?));
        let key = self.jeg_space_key();
        let current = cursor
            .and_then(|c| session.tree().lookup(&c.tab))
            .filter(|(s, _)| Some(&s.workspace) == key.as_ref())
            .or_else(|| {
                session
                    .tree()
                    .spaces
                    .iter()
                    .find(|s| Some(&s.workspace) == key.as_ref())
                    .map(|s| (s, &s.tabs[0]))
            });
        (cursor, current)
    }

    pub fn jeg_active_space<'a>(&self, cx: &'a App) -> Option<&'a str> {
        if !self.project().read(cx).is_local() {
            return None;
        }
        let session = cx.try_global::<LocalStore>()?.session.as_ref()?;
        self.chrome_selection(session, cx)
            .1
            .map(|(space, _)| space.id.as_str())
    }

    pub fn jeg_chrome_sessions(&self, cx: &App) -> serde_json::Value {
        use serde_json::json;
        if !self.project().read(cx).is_local() {
            return json!(null);
        }
        let Some(session) = cx
            .try_global::<LocalStore>()
            .and_then(|s| s.session.as_ref())
        else {
            return json!({"spaces":[]});
        };
        let (cursor, current) = self.chrome_selection(session, cx);
        let spaces = session
            .tree()
            .spaces
            .iter()
            .map(|s| {
                let tabs = s
                    .tabs
                    .iter()
                    .map(|t| json!({"id":t.id,"title":t.title()}))
                    .collect::<Vec<_>>();
                json!({"id":s.id,"machine":session.tree().machine,"title":s.title(),"tabs":tabs})
            })
            .collect::<Vec<_>>();
        json!({"spaces":spaces,"active":current.map(|(s,_)| &s.id),"tab":current.map(|(_,t)| &t.id),"recent":cursor.map(|c| &c.recent),
            "recentTabs":cursor.map(|c| &c.recent_tabs)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SplitDirection, item::test::TestItem};
    use gpui::{AppContext as _, TestAppContext};
    use project::Project;

    #[gpui::test]
    async fn session_navigation_preserves_dirty_native_items(cx: &mut TestAppContext) {
        crate::tests::init_test(cx);
        let project = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
        let (multi, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
        let item = cx.new(|cx| TestItem::new(cx).with_dirty(true));
        let (left, right) = workspace.update_in(cx, |ws, window, cx| {
            ws.set_random_database_id();
            ws.add_item_to_active_pane(Box::new(item.clone()), None, true, window, cx);
            let left = ws.active_pane().clone();
            let right = ws.split_pane(left.clone(), SplitDirection::Right, window, cx);
            (left, right)
        });
        let other = cx.new(TestItem::new);
        right.update_in(cx, |pane, window, cx| {
            pane.add_item(Box::new(other.clone()), true, true, None, window, cx);
        });
        cx.run_until_parked();
        multi.update_in(cx, |multi, window, cx| {
            let run = |multi: &mut MultiWorkspace,
                       command,
                       window: &mut Window,
                       cx: &mut Context<MultiWorkspace>| {
                multi.try_jeg_command(
                    &SessionCommand {
                        command,
                        focus: true,
                    },
                    None,
                    window,
                    cx,
                )
            };
            run(multi, Command::NewSpace, window, cx).unwrap();
            run(multi, Command::NewTab, window, cx).unwrap();
            run(multi, Command::PreviousTab, window, cx).unwrap();
            assert_eq!(run(multi, Command::CloseTab, window, cx), Err(Error::Dirty));
            assert_eq!(
                left.read(cx).active_item().unwrap().item_id(),
                item.entity_id()
            );
            assert_eq!(
                right.read(cx).active_item().unwrap().item_id(),
                other.entity_id()
            );
            assert_eq!(workspace.read(cx).center_panes(), vec![&left, &right]);
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let session = Session::load("local", cx).unwrap();
            assert_eq!(session.tree().spaces[0].tabs.len(), 2);
        });
    }
}
