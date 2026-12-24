use super::*;

/// Only explicit file opens opt in. Editor commands and session restore stay native.
pub struct FileHandler(
    pub  fn(
        WeakEntity<Workspace>,
        &Entity<Project>,
        &ProjectPath,
        &mut Window,
        &mut App,
    ) -> Option<Task<Option<Builder>>>,
);

pub type Builder = WorkspaceItemBuilder;

impl Global for FileHandler {}

// Explorer discards the returned item. A removed entry is a cancelled open,
// not an I/O failure that should prompt the user.
#[derive(Debug)]
struct RemovedEntry;

impl std::fmt::Display for RemovedEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("File removed while opening")
    }
}

pub fn explorer_open(open: Task<Result<Box<dyn ItemHandle>>>, cx: &App) -> Task<Result<()>> {
    cx.spawn(async move |_| match open.await {
        Err(error) if !error.is::<RemovedEntry>() => Err(error),
        _ => Ok(()),
    })
}

impl Workspace {
    pub(super) fn load_user_path(
        &mut self,
        path: ProjectPath,
        use_handlers: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<(Option<ProjectEntryId>, Builder)>> {
        let Some(task) = use_handlers
            .then(|| cx.try_global::<FileHandler>().map(|handler| handler.0))
            .flatten()
            .and_then(|open| open(self.weak_self.clone(), self.project(), &path, window, cx))
        else {
            return self.load_path(path, window, cx);
        };
        let entry_id = self
            .project()
            .read(cx)
            .entry_for_path(&path, cx)
            .map(|entry| entry.id);
        let workspace = self.weak_self.clone();
        let (removed, cancelled) = oneshot::channel();
        let mut removed = Some(removed);
        let subscription = cx.subscribe(self.project(), move |_, event, _| {
            if let project::Event::DeletedEntry(_, id) = event
                && Some(*id) == entry_id
                && let Some(sender) = removed.take()
            {
                let _ = sender.send(());
            }
        });
        window.spawn(cx, async move |cx| {
            // Cancel both viewer preparation and native fallback on removal.
            let _subscription = subscription;
            let load = async {
                if let Some(build) = task.await {
                    return Ok((entry_id, build));
                }
                workspace
                    .update_in(cx, |workspace, window, cx| {
                        workspace.load_path(path, window, cx)
                    })?
                    .await
            };
            futures::pin_mut!(load);
            match futures::future::select(cancelled, load).await {
                futures::future::Either::Left(_) => Err(anyhow::Error::msg(RemovedEntry)),
                futures::future::Either::Right((result, _)) => result,
            }
        })
    }
}
