//! Explicit local commands. Merely opening a native workspace does not enroll it.
use super::*;
use gpui::{Action as GpuiAction, Global, PromptLevel, Task, TaskExt};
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
    #[serde(skip)]
    CloseById {
        target: String,
        confirmed: bool,
    },
    Settle,
    Unsettle,
    AdoptLabel,
}

struct Local {
    document: Document,
    cwd: Option<String>,
    removed: BTreeMap<String, bool>,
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
    fn commit(
        &mut self,
        expected: u64,
        next: &Tree,
        removed: &BTreeMap<String, bool>,
    ) -> Result<(), Error> {
        self.document.commit(expected, next)?;
        self.removed.clone_from(removed);
        Ok(())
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
        let mut session = match cx.default_global::<LocalStore>().session.clone() {
            Some(s) => s,
            None => match Session::load("local", cx) {
                Ok(s) => s,
                Err(_) => return,
            },
        };
        if session.restore_cursor(&key, cx).is_err() {
            return;
        }
        cx.default_global::<LocalStore>().session = Some(session.clone());
        let Some((space, _)) = session
            .cursor(&key)
            .and_then(|c| session.tree().lookup(&c.tab))
        else {
            return;
        };
        let ws = self.workspace().read(cx);
        if ws.project().read(cx).is_local() && ws.jeg_space_key().as_ref() == Some(&space.workspace)
        {
            self.watch_session(window, cx);
            let _ = self.focus_jeg_session(&session, &key, window, cx);
        }
    }

    pub fn jeg_chrome_command(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Error> {
        self.jeg_chrome_command_with_focus(command, true, window, cx)
    }

    pub fn jeg_chrome_command_with_focus(
        &mut self,
        command: Command,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Error> {
        self.try_jeg_command(&SessionCommand { command, focus }, None, window, cx)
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
        if self.jeg_binding.tab.is_some() {
            let revision = cx
                .default_global::<LocalStore>()
                .session
                .as_ref()
                .map(|s| s.tree().revision);
            if revision != Some(Document::local(cx).read()?.revision) {
                return Err(Error::Conflict);
            }
            self.sync_session(window, cx)?;
        }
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
            document: Document::local(cx),
            removed: BTreeMap::new(),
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
            ws.jeg_session_layout(|slot, p| {
                Layout::pane(slot, super::terminal(p, cx).unwrap_or(Content::Editor))
            })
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
            CloseSpace | CloseTab | CloseById { .. } => {
                let (target, confirmed) = match &request.command {
                    CloseById { target, confirmed } => (target.clone(), *confirmed),
                    CloseSpace => (space()?, false),
                    _ => (tab()?, false),
                };
                let parent = session
                    .tree()
                    .spaces
                    .iter()
                    .find(|s| s.id == target || s.tabs.iter().any(|t| t.id == target))
                    .ok_or(Error::Missing)?;
                let expected = (target.clone(), session.tree().revision);
                if confirmation
                    .as_ref()
                    .is_some_and(|value| *value != expected)
                {
                    return Err(Error::Conflict);
                }
                if !confirmed
                    && confirmation.is_none()
                    && (parent.id == target || parent.tabs.len() == 1)
                {
                    let answer = window.prompt(
                        PromptLevel::Warning,
                        "Remove this space and its session tabs?",
                        Some("Terminal tabs used only here will close and end their shells. Files stay open."),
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
                    confirmed: confirmed || confirmation.is_some(),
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
        let closing = match &action {
            Action::Close { id, .. } => session.tree().lookup(id).map(|(s, _)| s.workspace.clone()),
            _ => None,
        };
        self.apply_jeg_session(&mut session, &win, action, &mut host, cx)?;
        if let Some(workspace) = closing
            && !host.removed.is_empty()
        {
            self.close_session_terminals(&workspace, &host.removed, window, cx);
        }
        if request.focus && matches!(request.command, NewSpace | NewTab) {
            remember(&mut session, &mut host)?;
        }
        if navigate
            || matches!(request.command, CloseSpace | CloseTab | CloseById { .. })
                && session.cursor(&win).is_some_and(|c| {
                    session
                        .tree()
                        .lookup(&c.tab)
                        .is_some_and(|(s, _)| s.workspace == key)
                })
        {
            self.focus_jeg_session(&session, &win, window, cx)?;
        }
        if self.jeg_window.is_none() {
            self.jeg_window = Some(win.clone());
            self.serialize(cx);
        }
        if let Some((space, tab)) = session
            .cursor(&win)
            .and_then(|c| session.tree().lookup(&c.tab))
            && space.workspace == key
            && (request.focus && matches!(request.command, NewSpace | NewTab)
                || self.jeg_binding.tab.is_none())
        {
            self.jeg_binding.remember(tab, self.workspace().read(cx));
        }
        self.watch_session(window, cx);
        Self::store_session(session, win, cx);
        Ok(())
    }

    // Only close real tabs in the matching workspace after the revision commits.
    // Never send kill requests using addresses from a saved layout alone.
    fn close_session_terminals(
        &self,
        key: &str,
        removed: &BTreeMap<String, bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(&TerminalReference(describe)) = cx.try_global::<TerminalReference>() else {
            return;
        };
        let Some(workspace) = self
            .workspaces()
            .chain(std::iter::once(self.workspace()))
            .find(|w| w.read(cx).jeg_space_key().as_deref() == Some(key))
        else {
            return;
        };
        for pane in workspace
            .read(cx)
            .center_panes()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>()
        {
            let ids = pane
                .read(cx)
                .items()
                .filter_map(|item| {
                    let Content::Terminal { address, .. } = describe(item.as_ref(), cx)? else {
                        return None;
                    };
                    (removed.get(&address) == Some(&false)).then(|| item.item_id())
                })
                .collect::<Vec<_>>();
            if !ids.is_empty() {
                pane.update(cx, |pane, cx| {
                    pane.close_items(window, cx, crate::SaveIntent::Close, &|id| {
                        ids.contains(&id)
                    })
                })
                .detach_and_log_err(cx);
            }
        }
    }

    fn watch_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.jeg_binding.watching, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                if this
                    .update_in(cx, |this, window, cx| {
                        if let Err(error) = this.sync_session(window, cx) {
                            log::debug!("Session sync: {error:?}");
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn sync_session(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<(), Error> {
        let win = self.jeg_window.clone().ok_or(Error::Missing)?;
        let mut session = cx
            .default_global::<LocalStore>()
            .session
            .clone()
            .ok_or(Error::Missing)?;
        let previous_revision = session.tree().revision;
        let previous_cursor = session.cursor(&win).cloned();
        let mut host = Local {
            document: Document::local(cx),
            cwd: None,
            removed: BTreeMap::new(),
        };
        let ws = self.workspace().read(cx);
        if !ws.project().read(cx).is_local() {
            return Ok(());
        }
        let key = ws.jeg_space_key().ok_or(Error::Unavailable)?;
        let active = ws.active_pane().entity_id();
        let zoom = ws.is_pane_maximized() || ws.active_pane().read(cx).is_zoomed();
        let snapshot = host.document.read()?;
        if &snapshot != session.tree() {
            session.refresh(Some(snapshot))?;
        }
        if let Some((space, tab)) = session
            .cursor(&win)
            .and_then(|c| session.tree().lookup(&c.tab))
            && space.workspace == key
        {
            let tab = tab.clone();
            let changed = self
                .jeg_binding
                .tab
                .as_ref()
                .is_none_or(|old| old.id != tab.id || old.layout != tab.layout);
            if !changed {
                let layout = self.jeg_binding.capture(ws, cx).ok_or(Error::Unavailable)?;
                if layout != tab.layout {
                    session.apply(
                        &win,
                        Action::Update {
                            tab: tab.id.clone(),
                            cwd: tab.cwd.clone(),
                            layout,
                        },
                        &mut host,
                    )?;
                    self.jeg_binding
                        .remember(session.tree().lookup(&tab.id).unwrap().1, ws);
                }
            }
            if let Some((id, _)) = self
                .jeg_binding
                .panes
                .iter()
                .find(|(_, entity)| **entity == active)
                && session
                    .cursor(&win)
                    .is_some_and(|c| c.pane != *id || c.zoom != zoom)
                && session
                    .tree()
                    .lookup(&tab.id)
                    .unwrap()
                    .1
                    .layout
                    .find(id)
                    .is_some()
            {
                session.apply(
                    &win,
                    Action::Focus {
                        pane: id.clone(),
                        zoom,
                    },
                    &mut host,
                )?;
            }
            if changed {
                self.focus_jeg_session(&session, &win, window, cx)?;
                cx.notify();
            }
        }
        if self.jeg_binding.revision != session.tree().revision {
            self.jeg_binding.revision = session.tree().revision;
            cx.notify();
        }
        if previous_revision != session.tree().revision
            || previous_cursor.as_ref() != session.cursor(&win)
        {
            Self::store_session(session, win, cx);
        }
        Ok(())
    }

    fn store_session(session: Session, win: String, cx: &mut Context<Self>) {
        let save = session.save(win, cx);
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
            return self.jeg_remote.chrome();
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
            .map(|space| space.chrome(&session.tree().machine))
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
        cx.update(|cx| cx.set_global(document::Directory(tempfile::tempdir().unwrap())));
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

            // Another client removes the dirty pane while a rename is pending.
            let doc = Document::local(cx);
            let mut tree = doc.read().unwrap();
            let old = tree.revision;
            tree.revision += 1;
            let layout = &mut tree.spaces[0].tabs[0].layout;
            let Layout::Split { second, .. } = layout else {
                panic!()
            };
            let mut remaining = *second.clone();
            let Layout::Pane { slot, .. } = &mut remaining else {
                panic!()
            };
            *slot = 0;
            *layout = remaining;
            doc.commit(old, &tree).unwrap();
            assert_eq!(
                run(multi, Command::RenameTab("stale".into()), window, cx),
                Err(Error::Conflict)
            );
            assert_eq!(workspace.read(cx).center_panes(), vec![&left, &right]);
            multi.sync_session(window, cx).unwrap();
            assert_eq!(workspace.read(cx).center_panes(), vec![&right]);
            assert!(
                right
                    .read(cx)
                    .items()
                    .any(|i| i.item_id() == item.entity_id() && i.is_dirty(cx))
            );
            assert_eq!(doc.read().unwrap(), tree);
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let session = Session::load("local", cx).unwrap();
            assert_eq!(session.tree().spaces[0].tabs.len(), 2);
        });
    }

    #[gpui::test]
    async fn windows_follow_splits_and_moves_with_independent_focus(cx: &mut TestAppContext) {
        crate::tests::init_test(cx);
        cx.update(|cx| cx.set_global(document::Directory(tempfile::tempdir().unwrap())));
        let project = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
        let peer = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
        let mut second = cx.clone();
        let mut reopened = cx.clone();
        let fresh = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
        let (a, ca) = cx.add_window_view(|window, cx| MultiWorkspace::test_new(peer, window, cx));
        let (b, cb) = second
            .add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let wa = a.read_with(ca, |m, _| m.workspace().clone());
        let wb = b.read_with(cb, |m, _| m.workspace().clone());
        let id = wa.update(ca, |ws, _| {
            ws.set_random_database_id();
            ws.database_id().unwrap()
        });
        wb.update(cb, |ws, _| ws.set_database_id(id));
        let (tab, win_a) = a.update_in(ca, |m, w, cx| {
            m.jeg_chrome_command(Command::NewSpace, w, cx).unwrap();
            let win = m.jeg_window.clone().unwrap();
            (
                cx.global::<LocalStore>()
                    .session
                    .as_ref()
                    .unwrap()
                    .cursor(&win)
                    .unwrap()
                    .tab
                    .clone(),
                win,
            )
        });
        let win_b = b.update_in(cb, |m, w, cx| {
            m.jeg_chrome_command(Command::Select(tab.clone()), w, cx)
                .unwrap();
            m.jeg_window.clone().unwrap()
        });
        wa.update_in(ca, |ws, w, cx| {
            let left = ws.active_pane().clone();
            let right = ws.split_pane(left.clone(), SplitDirection::Right, w, cx);
            ws.set_active_pane(&right, w, cx);
            ws.center.swap(&left, &right);
        });
        a.update_in(ca, |m, w, cx| {
            m.sync_session(w, cx).unwrap();
            m.jeg_chrome_command(Command::RenameTab("Build".into()), w, cx)
                .unwrap();
            m.try_jeg_command(
                &SessionCommand {
                    command: Command::NewTab,
                    focus: false,
                },
                None,
                w,
                cx,
            )
            .unwrap();
            m.jeg_chrome_command(Command::MoveTab(1), w, cx).unwrap();
        });
        cb.run_until_parked();
        cb.executor()
            .advance_clock(std::time::Duration::from_millis(350));
        cb.run_until_parked();
        b.update_in(cb, |m, _, cx| {
            let saved = Session::load("local", cx).unwrap();
            let tabs = &saved.tree().spaces[0].tabs;
            assert_eq!(tabs[1].id, tab);
            assert_eq!(tabs[1].title(), "Build");
            assert_eq!(tabs[1].cwd, tabs[0].cwd);
            assert_eq!(wb.read(cx).center_panes().len(), 2);
            assert_eq!(
                m.jeg_binding.capture(wb.read(cx), cx).unwrap(),
                tabs[1].layout
            );
            let session = cx.global::<LocalStore>().session.as_ref().unwrap();
            assert_ne!(
                session.cursor(&win_a).unwrap().pane,
                session.cursor(&win_b).unwrap().pane
            );
        });

        cb.run_until_parked();
        let (restored, cr) =
            reopened.add_window_view(|window, cx| MultiWorkspace::test_new(fresh, window, cx));
        restored.update_in(cr, |m, w, cx| {
            m.workspace().update(cx, |ws, _| ws.set_database_id(id));
            assert_eq!(m.workspace().read(cx).center_panes().len(), 1);
            cx.default_global::<LocalStore>().session = None;
            m.restore_jeg_window(win_b.clone(), w, cx);
            let session = cx.global::<LocalStore>().session.as_ref().unwrap();
            assert_eq!(session.cursor(&win_b).unwrap().tab, tab);
            let saved = &session.tree().spaces[0].tabs[1];
            assert_eq!(saved.id, tab);
            assert_eq!(
                m.jeg_binding.capture(m.workspace().read(cx), cx).unwrap(),
                saved.layout
            );
        });
    }
}
