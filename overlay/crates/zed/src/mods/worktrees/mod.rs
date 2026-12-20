//! Layout adapters borrow the native project, panel selection and Git store.
mod refresh;

use editor::Editor;
use futures::StreamExt as _;
use git::repository::DiffType;
use gpui::{
    App, AppContext as _, Context, Entity, EntityId, SharedString, Task, TaskExt as _, WeakEntity,
    Window,
};
use project_panel::ProjectPanel;
use std::{collections::HashSet, sync::Arc, time::Duration};
use ui::{Button, Label, prelude::*};
use util::{paths::PathStyle, rel_path::RelPath};
use workspace::{
    Workspace,
    jeg_layout::{self, Resource},
};

pub(super) fn init(cx: &mut App) {
    for name in ["worktree", "worktrees"] {
        jeg_layout::register_slot(
            name,
            |ws, window, cx| {
                let owner = ws.weak_handle();
                let git = ws.project().read(cx).git_store().clone();
                let key = SharedString::from(format!("worktrees-{}", owner.entity_id()));
                let view = window.use_keyed_state(key, cx, |_, cx: &mut Context<Controls>| {
                    cx.subscribe(&git, |_, _, _, cx| cx.notify()).detach();
                    Controls {
                        owner,
                        preview: None,
                        loading: None,
                        error: None,
                    }
                });
                Some(Resource {
                    view: view.into(),
                    exclusive: None,
                    focus: None,
                })
            },
            cx,
        );
    }
}

struct Controls {
    owner: WeakEntity<Workspace>,
    preview: Option<Entity<Editor>>,
    loading: Option<Task<()>>,
    error: Option<String>,
}

fn snapshot_editor(text: String, window: &mut Window, cx: &mut Context<Editor>) -> Editor {
    let mut editor = Editor::multi_line(window, cx);
    editor.set_text(text, window, cx);
    editor.set_read_only(true);
    editor
}

impl Controls {
    fn create_session(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        owner.update(cx, |ws, cx| {
            let creation = git_ui_core::worktree_service::create_foreground_worktree(
                ws,
                &zed_actions::CreateWorktree {
                    worktree_name: None,
                    branch_target: zed_actions::NewWorktreeBranchTarget::CurrentBranch,
                },
                window,
                None,
                cx,
            );
            cx.spawn_in(window, async move |_, cx| {
                let destination = creation.await?.workspace;
                let terminal = cx.update(|window, cx| {
                    destination.update(cx, |ws, cx| {
                        terminal_view::terminal_panel::TerminalPanel::add_center_terminal(
                            ws,
                            window,
                            cx,
                            |project, cx| {
                                let directory = project.first_project_directory(cx);
                                project.create_terminal_shell(directory, cx)
                            },
                        )
                    })
                })?;
                terminal.await?;
                anyhow::Ok(())
            })
            .detach_and_log_err(cx);
        });
    }

    fn show(&mut self, diff: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.owner.upgrade() else {
            return;
        };
        self.preview = None;
        self.error = None;
        self.loading = None;
        cx.notify();
        let ws = ws.read(cx);
        let project = ws.project().clone();
        let text = if diff {
            let Some(repo) = project.read(cx).active_repository(cx) else {
                self.error = Some("No active repository".into());
                return;
            };
            let request = repo.update(cx, |repo, cx| repo.diff(DiffType::HeadToWorktree, cx));
            cx.background_spawn(async move { request.await? })
        } else {
            let Some(path) = ws
                .panel::<ProjectPanel>(cx)
                .and_then(|panel| panel.read(cx).selected_entry_project_path(cx))
            else {
                self.error = Some("Select a file in Files".into());
                return;
            };
            let buffer = project.update(cx, |project, cx| project.open_buffer(path, cx));
            cx.spawn(async move |_, cx| {
                let buffer = buffer.await?;
                cx.update(|cx| {
                    let buffer = buffer.read(cx);
                    anyhow::ensure!(
                        buffer.len() <= 4 * 1024 * 1024,
                        "File exceeds the 4 MiB preview limit"
                    );
                    Ok(buffer.text())
                })
            })
        };
        self.loading = Some(cx.spawn_in(window, async move |this, cx| {
            let result = text.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(text) if text.len() > 4 * 1024 * 1024 => {
                        this.error = Some("Diff exceeds the 4 MiB preview limit".into())
                    }
                    Ok(text) => {
                        this.preview = Some(cx.new(|cx| snapshot_editor(text, window, cx)));
                    }
                    Err(err) => this.error = Some(err.to_string()),
                }
                cx.notify();
            });
        }));
    }
}

impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self
            .owner
            .upgrade()
            .and_then(|ws| ws.read(cx).project().read(cx).active_repository(cx))
            .map(|repo| {
                let repo = repo.read(cx);
                let branch = repo.branch.as_ref();
                let name = branch.map_or("Detached HEAD", |b| b.name());
                let counts = branch
                    .and_then(|b| b.upstream.as_ref())
                    .and_then(|u| u.tracking.status())
                    .map(|s| format!(" ↑{} ↓{}", s.ahead, s.behind))
                    .unwrap_or_default();
                let dirty = if repo.status().next().is_some() {
                    "modified"
                } else {
                    "clean"
                };
                format!("{name}{counts} · {dirty}")
            })
            .unwrap_or_else(|| "No repository".into());
        v_flex()
            .size_full()
            .overflow_hidden()
            .child(Label::new(status))
            .child(
                h_flex()
                    .flex_wrap()
                    .child(
                        Button::new("worktrees", "Worktrees").on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(zed_actions::git::Worktree), cx);
                        }),
                    )
                    .child(
                        Button::new("new-session", "New worktree + terminal").on_click(
                            cx.listener(|this, _, window, cx| this.create_session(window, cx)),
                        ),
                    )
                    .child(
                        Button::new("session", "Terminal").on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(workspace::NewTerminal::default()), cx);
                        }),
                    )
                    .child(
                        Button::new("preview", "Preview").on_click(
                            cx.listener(|this, _, window, cx| this.show(false, window, cx)),
                        ),
                    )
                    .child(
                        Button::new("diff", "Diff").on_click(
                            cx.listener(|this, _, window, cx| this.show(true, window, cx)),
                        ),
                    )
                    .when(self.preview.is_some(), |row| {
                        row.child(Button::new("close", "Close").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.preview = None;
                                cx.notify();
                            },
                        )))
                    }),
            )
            .children(self.error.clone().map(Label::new))
            .children(
                self.preview
                    .clone()
                    .map(|editor| div().flex_1().min_h_0().child(editor)),
            )
    }
}

// Only a mounted block can arm another interval. GPUI drops the keyed state
// (and cancels its task) when a tab, space or layout goes away.
#[derive(Default)]
struct Poll {
    pending: Option<Task<()>>,
    ready: bool,
    scans: refresh::Quiet<Vec<(EntityId, usize)>>,
}

pub(super) fn visible_panel(ws: &Workspace, id: EntityId, window: &mut Window, cx: &mut App) {
    if !window.is_visible() {
        return;
    }
    let key = SharedString::from(format!("panel-refresh-{id}"));
    let poll = window.use_keyed_state(key, cx, |_, _| Poll::default());
    poll.update(cx, |poll, cx| {
        if poll.pending.is_some() && !poll.ready {
            return;
        }
        let files = ws
            .panel::<ProjectPanel>(cx)
            .filter(|panel| panel.entity_id() == id);
        let trees: Vec<_> = ws.visible_worktrees(cx).collect();
        let scans = trees
            .iter()
            .map(|tree| (tree.entity_id(), tree.read(cx).scan_id()))
            .collect();
        let quiet = poll.scans.tick(scans);
        poll.ready = false;
        let mut work = Vec::new();
        if quiet && let Some(panel) = files {
            for tree in trees {
                let snapshot = tree.read(cx);
                let Some(local) = snapshot.as_local() else {
                    continue;
                };
                for path in panel.read(cx).jeg_expanded_paths(snapshot) {
                    let known: HashSet<_> = snapshot
                        .child_entries(&path)
                        .map(|e| e.path.clone())
                        .collect();
                    work.push((
                        tree.clone(),
                        local.fs().clone(),
                        snapshot.absolutize(&path),
                        path,
                        known,
                    ));
                }
            }
        } else if quiet {
            let store = ws.project().read(cx).git_store().clone();
            store.update(cx, |store, cx| store.jeg_refresh_status(cx));
        }
        poll.pending = Some(cx.spawn(async move |this, cx| {
            for (tree, fs, dir, parent, mut known) in work {
                let Ok(mut stream) = fs.read_dir(&dir).await else {
                    continue;
                };
                let mut changes = Vec::new();
                while let Some(item) = stream.next().await {
                    let Ok(path) = item else {
                        known.clear();
                        break;
                    };
                    let Ok(name) = path.strip_prefix(&dir) else {
                        continue;
                    };
                    let Ok(name) = RelPath::new(name, PathStyle::local()) else {
                        continue;
                    };
                    let path: Arc<RelPath> = parent.join(&name).into_arc();
                    if !known.remove(&path) {
                        changes.push(path);
                    }
                }
                changes.extend(known);
                if !changes.is_empty() {
                    cx.update(|cx| {
                        if let Some(local) = tree.read(cx).as_local() {
                            drop(local.refresh_entries_for_paths(changes));
                        }
                    });
                }
            }
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            let _ = this.update(cx, |poll, cx| {
                poll.ready = true;
                cx.notify();
            });
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_layout_parses() {
        let layout: jeg_layout::Layout =
            serde_json::from_str(include_str!("fixture.json")).unwrap();
        assert_eq!(layout.root.children.len(), 3);
    }

    #[gpui::test]
    fn snapshots_are_read_only(cx: &mut gpui::TestAppContext) {
        let _state = cx.update(workspace::AppState::test);
        for text in ["目录/🦀.rs", "@@ -1 +1 @@\n-old\n+new"] {
            let handle =
                cx.add_window(move |window, cx| snapshot_editor(text.to_owned(), window, cx));
            handle
                .update(cx, |editor, _, cx| {
                    assert!(editor.read_only(cx));
                    assert_eq!(editor.text(cx), text);
                })
                .unwrap();
        }
    }
}
