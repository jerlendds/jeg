use super::*;
use util::rel_path::RelPath;

mod upload;

// Separate from OS drops so releasing over a non-terminal cannot open a file.
pub struct ModPaths {
    pub paths: Vec<PathBuf>,
    pub machine: Option<String>,
}

impl TerminalView {
    pub(crate) fn drop_mod_paths(
        &mut self,
        drag: &ModPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project.upgrade() else {
            return;
        };
        if self.read_only {
            return;
        }
        let remote = project.read(cx).is_via_remote_server();
        match drag.machine.as_deref() {
            None if remote => {
                self.offer_remote_copy(project, &drag.paths, window, cx);
            }
            None if project.read(cx).is_local() => {
                self.add_paths_to_terminal(&drag.paths, window, cx);
            }
            Some(id) if remote && id == format!("remote-{}", project.entity_id().as_u64()) => {
                self.add_paths_to_terminal(&drag.paths, window, cx);
            }
            _ => {}
        }
    }

    pub(crate) fn offer_remote_copy(
        &self,
        project: Entity<Project>,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let [source] = paths else { return false };
        let project = project.read(cx);
        if !project.is_via_remote_server() {
            return false;
        }
        let Some(tree) = project.visible_worktrees(cx).next() else {
            return false;
        };
        let Some(name) = source.file_name().and_then(|s| s.to_str()) else {
            return false;
        };
        if !source.is_absolute()
            || source
                .to_str()
                .is_none_or(|s| s.chars().any(char::is_control))
            || name.contains(['\\', ':'])
            || !tree.read(cx).root_entry().is_some_and(|e| e.is_dir())
        {
            return false;
        }
        // Use a new name, never a user-controlled destination such as .bashrc.
        let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
            return false;
        };
        let filename = format!("jeg-{}-{name}", now.as_nanos());
        let Ok(path) = RelPath::from_unix_str(&filename) else {
            return false;
        };
        let path: Arc<RelPath> = path.into();
        let destination = tree.read(cx).absolutize(&path);
        let Some(target) = destination.to_str() else {
            return false;
        };
        if target.chars().any(char::is_control) {
            return false;
        }
        let prompt = format!(
            "Copy {} to the remote project at {target} and paste its path?",
            source.display()
        );
        let source = source.clone();
        let view = self.self_handle.clone();
        let answer = window.prompt(
            gpui::PromptLevel::Info,
            &prompt,
            None,
            &["Copy", "Cancel"],
            cx,
        );
        window
            .spawn(cx, async move |cx| {
                if answer.await != Ok(0) {
                    return;
                }
                let Ok(bytes) = cx
                    .background_executor()
                    .spawn(async move { upload::load(&source) })
                    .await
                else {
                    return;
                };
                let Ok(Some(copy)) = cx.update(|_, cx| {
                    let _view = view.upgrade()?;
                    tree.update(cx, |root, cx| {
                        if root.entry_for_path(&path).is_some() {
                            return None;
                        }
                        Some(root.create_entry(path, false, Some(bytes), cx))
                    })
                }) else {
                    return;
                };
                if copy.await.is_err() {
                    return;
                }
                let _ = cx.update(|window, cx| {
                    let _ = view.update(cx, |view, cx| {
                        view.add_paths_to_terminal(&[destination], window, cx)
                    });
                });
            })
            .detach();
        true
    }
}
