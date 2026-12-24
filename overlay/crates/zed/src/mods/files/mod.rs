pub(super) mod local;

pub(super) fn program_icon(path: &str, cx: &App) -> std::io::Result<Value> {
    let path = local::resolve(paths::config_dir(), path)?;
    local::program_icon(&path, &cx.svg_renderer())
}
use super::{CommandError, ModView, Permission, Request};
use gpui::{App, AppContext as _, Entity, PathPromptOptions, Task};
use serde_json::{Value, json};
use std::path::Path;

// Each runtime owns its own images. A late load cannot populate a replacement runtime.
pub(super) type Images = std::sync::Arc<
    std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<gpui::RenderImage>>>,
>;

type Response = Result<Value, CommandError>;

fn io_error(_: std::io::Error) -> CommandError {
    CommandError::new(
        "file_unavailable",
        "Invalid, oversized or inaccessible file or folder",
    )
}

async fn snapshot(fs: &dyn fs::Fs, path: &Path) -> anyhow::Result<Value> {
    use futures::StreamExt as _;
    let mut entries = std::collections::BTreeMap::new();
    let mut children = fs.read_dir(path).await?.enumerate();
    while let Some((i, item)) = children.next().await {
        anyhow::ensure!(i < 128, "folder scan limit");
        let child = item?;
        let Some(name) = child.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if ignored(name) || fs.is_symlink(&child).await? {
            continue;
        }
        let Some(meta) = fs.metadata(&child).await? else {
            continue;
        };
        entries.insert(
            name.to_owned(),
            (meta.len, meta.mtime.timestamp_for_user(), meta.is_dir),
        );
    }
    Ok(json!(entries))
}

fn asset_path<'a>(id: &str, path: &'a str) -> Result<&'a str, CommandError> {
    if let Some(rest) = path.strip_prefix("mods/") {
        let (owner, file) = rest.split_once('/').ok_or_else(CommandError::arguments)?;
        if owner != id {
            return Err(CommandError::denied());
        }
        return Ok(file);
    }
    Ok(path.strip_prefix("./").unwrap_or(path))
}

fn ignored(name: &str) -> bool {
    matches!(name, ".git" | "node_modules" | "target")
}

fn start(view: &ModView, request: Request, cx: &mut App) -> Result<Task<Response>, CommandError> {
    use Permission::*;
    let definition = view.definition.clone();
    let permission = match request.command.as_str() {
        "files.read" => ReadFiles,
        "files.remoteRead" => ReadRemoteFiles,
        "files.remoteWatch" => WatchFiles,
        "files.asset" => ReadFiles,
        "files.create" => CreateFiles,
        "files.write" => WriteFiles,
        "files.pick" => PickFiles,
        "files.watch" => WatchFiles,
        _ => return Err(CommandError::arguments()),
    };
    if request.window_id.is_some()
        || !definition.allows(permission)
        || !definition.still_authorized(paths::config_dir())
    {
        return Err(CommandError::denied());
    }
    let args = request.args;
    if permission == PickFiles {
        let folder = args["folder"]
            .as_bool()
            .ok_or_else(CommandError::arguments)?;
        let multiple = match args.get("multiple") {
            None => false,
            Some(Value::Bool(value)) if !folder => *value,
            _ => return Err(CommandError::arguments()),
        };
        let prompt = match args.get("prompt") {
            None => None,
            Some(Value::String(text)) if text.len() <= 256 && !text.contains(char::is_control) => {
                Some(text.clone().into())
            }
            _ => return Err(CommandError::arguments()),
        };
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple,
            prompt,
        });
        return Ok(cx.spawn(async move |_| {
            let selection = dialog
                .await
                .map_err(|_| CommandError::target())?
                .map_err(|_| CommandError::target())?;
            if multiple {
                let Some(paths) = selection.filter(|paths| !paths.is_empty()) else {
                    return Ok(Value::Null);
                };
                let paths = paths
                    .iter()
                    .map(|path| path.to_str().ok_or_else(CommandError::target))
                    .collect::<Result<Vec<_>, _>>()?;
                return Ok(json!(paths));
            }
            match selection.and_then(|v| v.into_iter().next()) {
                Some(path) => Ok(json!(path.to_str().ok_or_else(CommandError::target)?)),
                None => Ok(Value::Null),
            }
        }));
    }
    if matches!(
        request.command.as_str(),
        "files.remoteRead" | "files.remoteWatch"
    ) {
        if !definition.allows(ReadRemoteFiles) {
            return Err(CommandError::denied());
        }
        return remote(
            view,
            args["path"].as_str().ok_or_else(CommandError::arguments)?,
            permission == WatchFiles,
            cx,
        );
    }
    let workspace = view.workspace.upgrade().ok_or_else(CommandError::stale)?;
    let project = workspace.read(cx).project().read(cx);
    let fs = project.fs().clone();
    let root = if request.command == "files.asset" {
        paths::config_dir().join("mods").join(&definition.id)
    } else {
        if !project.is_local() || project.is_via_remote_server() {
            return Err(CommandError::target());
        }
        project
            .visible_worktrees(cx)
            .next()
            .ok_or_else(CommandError::target)?
            .read(cx)
            .abs_path()
            .to_path_buf()
    };
    let images = view.images.clone();
    Ok(cx.background_spawn(async move {
        if !definition.still_authorized(paths::config_dir()) {
            return Err(CommandError::denied());
        }
        let string = |key: &str| args[key].as_str().ok_or_else(CommandError::arguments);
        let relative = string("path")?;
        let relative = if request.command == "files.asset" {
            asset_path(&definition.id, relative)?
        } else {
            relative
        };
        if permission == WatchFiles && relative.split('/').any(ignored) {
            return Err(CommandError::denied());
        }
        if permission == CreateFiles {
            local::create(&root, relative, string("text")?).map_err(|error| {
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    CommandError::new("file_exists", "File already exists")
                } else {
                    io_error(error)
                }
            })?;
            return Ok(Value::Null);
        }
        let path = local::resolve(&root, relative).map_err(io_error)?;
        match permission {
            ReadFiles if request.command == "files.asset" && args["image"] == true => {
                let image = local::load_image(&path).map_err(io_error)?;
                images
                    .lock()
                    .map_err(|_| CommandError::stale())?
                    .insert(relative.to_owned(), image);
                Ok(json!({"key": relative}))
            }
            ReadFiles => Ok(json!(local::read(&path).map_err(io_error)?)),
            WriteFiles => {
                if !local::replace(&path, string("expected")?, string("text")?).map_err(io_error)? {
                    return Err(CommandError::new("stale_version", "File contents changed"));
                }
                Ok(Value::Null)
            }
            WatchFiles => snapshot(fs.as_ref(), &path)
                .await
                .map_err(|_| CommandError::target()),
            _ => Err(CommandError::arguments()),
        }
    }))
}

pub(super) fn dispatch(view: &Entity<ModView>, request: Request, ticket: u32, cx: &mut App) {
    let generation = view.read(cx).runtime_generation;
    let task = view.update(cx, |view, cx| start(view, request, cx));
    let origin = view.downgrade();
    cx.spawn(async move |cx| {
        let result = match task {
            Ok(task) => task.await,
            Err(e) => Err(e),
        };
        let _ = origin.update(cx, |view, cx| {
            if generation != view.runtime_generation || !view.authorized(cx) {
                return;
            }
            view.submit(
                super::Turn::Complete(ticket, CommandError::response(result)),
                cx,
            );
        });
    })
    .detach();
}

pub(super) fn drop_paths(paths: &[std::path::PathBuf]) -> Option<Vec<&str>> {
    if paths.is_empty() || paths.len() > 16 {
        return None;
    }
    let mut total = 0;
    paths
        .iter()
        .map(|path| {
            let text = path.to_str()?;
            total += text.len();
            (total <= 4096 && !text.chars().any(char::is_control)).then_some(text)
        })
        .collect()
}

// The project owns remote paths. Never interpret them as paths on the UI host.
fn remote(
    view: &ModView,
    relative: &str,
    watch: bool,
    cx: &mut App,
) -> Result<Task<Response>, CommandError> {
    use util::rel_path::RelPath;
    let workspace = view.workspace.upgrade().ok_or_else(CommandError::stale)?;
    let project = workspace.read(cx).project().clone();
    if !project.read(cx).is_via_remote_server() {
        return Err(CommandError::target());
    }
    let tree = project
        .read(cx)
        .visible_worktrees(cx)
        .next()
        .ok_or_else(CommandError::target)?;
    let root = tree.read(cx);
    let path = RelPath::from_unix_str(relative).map_err(|_| CommandError::arguments())?;
    if relative.contains(['\\', ':'])
        || relative.chars().any(char::is_control)
        || path.as_unix_str() != relative
    {
        return Err(CommandError::arguments());
    }
    for part in path.ancestors() {
        let entry = root.entry_for_path(part).ok_or_else(CommandError::target)?;
        if entry.is_external
            || entry.canonical_path.is_some()
            || entry.is_private
            || entry.is_ignored
            || part.file_name().is_some_and(ignored)
        {
            return Err(CommandError::denied());
        }
    }
    let entry = root.entry_for_path(path).ok_or_else(CommandError::target)?;
    if watch && entry.is_dir() {
        let mut entries = std::collections::BTreeMap::new();
        for (i, child) in root.child_entries(path).enumerate() {
            if i >= 128 {
                return Err(CommandError::target());
            }
            let Some(name) = child.path.file_name() else {
                continue;
            };
            if child.is_external
                || child.is_private
                || child.is_ignored
                || child.canonical_path.is_some()
                || ignored(name)
            {
                continue;
            }
            entries.insert(
                name,
                (
                    child.size,
                    child.mtime.map(|m| m.timestamp_for_user()),
                    child.is_dir(),
                ),
            );
        }
        return Ok(Task::ready(Ok(json!(entries))));
    }
    if watch || !entry.is_file() || entry.is_fifo || entry.size > local::LIMIT as u64 {
        return Err(CommandError::target());
    }
    let target = project::ProjectPath {
        worktree_id: root.id(),
        path: entry.path.clone(),
    };
    let load = project.update(cx, |project, cx| project.open_buffer(target, cx));
    Ok(cx.spawn(async move |cx| {
        let buffer = load.await.map_err(|_| CommandError::target())?;
        buffer.read_with(cx, |buffer, _| {
            if buffer.is_dirty() || buffer.len() > local::LIMIT {
                return Err(CommandError::target());
            }
            Ok(json!(buffer.text()))
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_mode_never_polls_and_live_watch_stops() -> anyhow::Result<()> {
        use super::super::runtime::{Mode, Script, Sources};
        let source = std::sync::Arc::new(Sources::single(
            r#"
            import { files } from "jeg";
            export default class {
                init(_, cx) {
                    this.stop = files.watch(cx, "雪", result => {
                        if (!result.ok) throw new Error("watch failed");
                        this.stop();
                    });
                }
                render() { return "watch"; }
            }
        "#,
        ));
        let check = Script::new(source.clone(), &Value::Null, "{}", Mode::Check)?;
        assert!(check.pending()?.jobs.is_empty());
        let live = Script::new(source, &Value::Null, "{}", Mode::Live)?;
        let job = live.pending()?.jobs[0].id;
        let requests = live.fire(job, "{}")?;
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].command, "files.watch");
        assert_eq!(requests[0].args, json!({"path":"雪"}));
        live.complete(requests[0].ticket.unwrap(), &json!({"ok":true,"value":{}}))?;
        let job = live.pending()?.jobs[0].id;
        assert!(live.fire(job, "{}")?.is_empty());
        assert!(live.pending()?.jobs.is_empty());
        Ok(())
    }

    #[test]
    fn file_grants_do_not_imply_one_another() -> anyhow::Result<()> {
        use super::super::catalog::Catalog;
        let config = tempfile::tempdir()?;
        let root = config.path().join("mods/review");
        std::fs::create_dir_all(&root)?;
        std::fs::write(root.join("main.js"), "export default class {}")?;
        for (name, allowed, denied) in [
            ("files.read", Permission::ReadFiles, Permission::WriteFiles),
            ("files.create", Permission::CreateFiles, Permission::WriteFiles),
            ("files.write", Permission::WriteFiles, Permission::CreateFiles),
            ("files.write", Permission::WriteFiles, Permission::ReadFiles),
            (
                "files.remote_read",
                Permission::ReadRemoteFiles,
                Permission::ReadFiles,
            ),
        ] {
            std::fs::write(
                root.join("mod.json"),
                json!({"name":"Review","permissions":[name]}).to_string(),
            )?;
            std::fs::write(
                config.path().join("mod-permissions.json"),
                json!({"review":[name]}).to_string(),
            )?;
            let catalog = Catalog::read(config.path());
            assert!(catalog.mods["review"].allows(allowed));
            assert!(!catalog.mods["review"].allows(denied));
        }
        Ok(())
    }

    #[gpui::test]
    async fn folder_snapshots_skip_links_and_ignored_folders(cx: &mut gpui::TestAppContext) {
        let fs = fs::FakeFs::new(cx.executor());
        let root = Path::new("/project");
        fs.insert_tree(
            root,
            json!({"雪":"test",".git":{},"node_modules":{},"target":{}}),
        )
        .await;
        fs.insert_symlink(root.join("link"), root.join("雪")).await;
        let entries = snapshot(fs.as_ref(), root).await.unwrap();
        assert_eq!(entries.as_object().unwrap().len(), 1);
        assert_eq!(entries["雪"][0], 4);
    }

    #[test]
    fn asset_paths_stay_in_the_owning_mod() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let icon = root.path().join("icon.svg");
        std::fs::write(&icon, "<svg/>")?;
        for path in ["icon.svg", "./icon.svg", "mods/demo/icon.svg"] {
            assert_eq!(
                local::resolve(root.path(), asset_path("demo", path)?)?,
                icon
            );
        }
        assert!(asset_path("demo", "mods/other/icon.svg").is_err());
        for path in ["/icon.svg", "../icon.svg", "mods/demo/../icon.svg"] {
            assert!(local::resolve(root.path(), asset_path("demo", path)?).is_err());
        }
        Ok(())
    }

    #[test]
    fn native_drop_keeps_windows_and_wsl_spelling() {
        let paths = [r"C:\雪", r"\\wsl.localhost\Ubuntu\home\雪"];
        assert_eq!(
            drop_paths(&paths.map(std::path::PathBuf::from)).unwrap(),
            paths
        );
        assert!(drop_paths(&["bad\npath".into()]).is_none());
    }
}
