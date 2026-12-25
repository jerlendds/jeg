use super::*;
use ::cli::JegControl;
use std::path::PathBuf;

mod capture;
mod mobile;
mod target;

// Mirror the empty-workspace snapshot shape without initializing App globals.
fn fixtures(definition: &Definition) -> Value {
    use Permission::*;
    let mut host = json!({});
    for (permission, name, value) in [
        (
            ReadDiagnostics,
            "diagnostics",
            json!({"errors":0,"warnings":0}),
        ),
        (ReadProject, "project", Value::Null),
        (ReadWorkspace, "workspace", Value::Null),
        (ReadWorkspace, "focus", Value::Null),
        (ReadPanes, "panes", json!([])),
        (ReadPanes, "terminals", json!([])),
        (ReadWindow, "window", Value::Null),
        (ReadLayout, "layouts", Value::Null),
        (
            ReadSettings,
            "settings",
            json!({"dark":true,"uiFontSize":14,"bufferFontSize":14}),
        ),
        (ReadKeys, "keys", json!({"bindingCount":0,"revision":0})),
        (ReadFeatures, "features", json!({})),
    ] {
        if definition.allows(permission) {
            host[name] = value;
        }
    }
    if definition.allows(ReadSettings) {
        host["theme"] = json!(workspace::jeg_layout::appearance::theme_snapshot(None));
    }
    host
}

pub(super) fn check(root: &Path) -> Result<Value> {
    let root = root.canonicalize().context("mod directory")?;
    let id = root
        .file_name()
        .and_then(|s| s.to_str())
        .context("missing mod id")?;
    ensure!(catalog::valid_id(id), "invalid mod directory name {id}");
    let manifest = catalog::parse_manifest(
        id,
        &catalog::read_file(&root.join("mod.json"), catalog::MAX_MANIFEST_BYTES)
            .context("reading mod.json")?,
    )
    .context("invalid mod.json")?;
    let mut source = runtime::Sources::read(&root).context("loading main.js")?;
    if manifest.links.iter().any(|rule| rule.action.is_none()) {
        source.load_link(&root).context("invalid link.js export")?;
    }
    let source = Arc::new(source);
    let definition = Arc::new(Definition {
        id: id.into(),
        manifest,
        source: Some(source.clone()),
    });
    let props = Value::Null;
    let mut snapshot = json!({
        "visible": false, "now": now_ms(), "host": fixtures(&definition),
        "commands": commands::describe(Caller::Mod(&definition)),
    });
    let shared = definition.allows(Permission::SharedState);
    let key = LocalKey::new(id, &props)?;
    let mut transaction = Transaction::default();
    transaction.snapshot(&key, shared, &mut snapshot);
    let snapshot = snapshot.to_string();
    let (_, _, pending) =
        futures::executor::block_on(Worker::start(source, props, snapshot, Mode::Check))?;
    transaction.apply(&key, shared, pending.writes)?;
    Ok(
        json!({"mod":id,"deferred":["live workspace data and props","events and timers",
        "async continuations and host effects","link handler execution","animation playback"]}),
    )
}

// Run before profile initialization, GPUI startup or single-instance forwarding.
pub(crate) fn offline() {
    let mut args = std::env::args_os().skip(1);
    let result = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("--jeg-package") => super::packages::run(args, paths::config_dir()),
        Some("--jeg-check") => args
            .next()
            .context("missing directory")
            .and_then(|dir| check(Path::new(&dir))),
        Some("--jeg-schemas") => {
            let schemas = commands::describe(Caller::User);
            match args.next() {
                None => Ok(schemas),
                Some(id) => schemas
                    .as_array()
                    .and_then(|items| items.iter().find(|item| item["id"].as_str() == id.to_str()))
                    .cloned()
                    .context("unknown command"),
            }
        }
        _ => return,
    };
    let (json, status) = response(result);
    println!("{json}");
    std::process::exit(status)
}

fn response(result: Result<Value>) -> (String, i32) {
    match result {
        Ok(value) => (json!({"ok":true,"value":value}).to_string(), 0),
        Err(error) => (
            json!({"ok":false,"error":format!("{error:#}")}).to_string(),
            1,
        ),
    }
}

pub(in crate::zed) async fn handle(
    profile: PathBuf,
    window: Option<String>,
    control: JegControl,
    cx: &mut gpui::AsyncApp,
) -> (String, i32) {
    if profile != *paths::data_dir() {
        return (
            json!({"ok":false,"error":"wrong editor profile"}).to_string(),
            3,
        );
    }
    if let JegControl::Do { command, args: Some(args) } = &control
        && command == "mobile.language"
    {
        return response(mobile::query(args, window.as_deref(), cx).await);
    }
    let window = if window.is_none() && !matches!(control, JegControl::List) {
        let selected = cx.update(|cx| {
            target::single(cx.windows().into_iter().filter_map(|handle| {
                let id = handle.window_id().as_u64().to_string();
                handle
                    .update(cx, |_, window, cx| {
                        Workspace::for_window(window, cx).map(|_| id)
                    })
                    .ok()
                    .flatten()
            }))
        });
        match selected {
            Ok(id) => Some(id),
            Err(message) => return response(Err(anyhow::anyhow!(message))),
        }
    } else {
        window
    };
    if let JegControl::Screenshot { path } = control {
        return response(capture::save(window, path, cx).await);
    }
    cx.update(|cx| app(profile, window, control, cx))
}

fn app(
    profile: PathBuf,
    window: Option<String>,
    control: JegControl,
    cx: &mut App,
) -> (String, i32) {
    if let JegControl::Do { command, args } = control {
        let (message, ok) = commands::cli(command, args, window, cx);
        return (message, i32::from(!ok));
    }
    let active = cx.active_window().map(|w| w.window_id());
    let mut windows = Vec::new();
    for handle in cx.windows() {
        let id = handle.window_id().as_u64().to_string();
        let focused = active == Some(handle.window_id());
        if !window.as_ref().map_or(
            focused || matches!(control, JegControl::List),
            |requested| requested == &id,
        ) {
            continue;
        }
        let result = handle.update(cx, |_, window, cx| -> Result<Option<Value>> {
            let Some(owner) = Workspace::for_window(window, cx) else { return Ok(None) };
            if matches!(control, JegControl::List) {
                windows.push(json!({"window":id,"active":focused}));
                return Ok(None);
            }
            let workspace = owner.read(cx);
            let status = commands::snapshots::collect(Caller::User, Some(workspace.project().read(cx)),
                Some((workspace, window)), cx, |topic| matches!(topic, Topic::Focus | Topic::Layouts));
            Ok(Some(json!({"window":id,"profile":profile,"focus":status.get("focus"),
                "layouts":status.get("layouts"),"overlays":overlays::status(workspace,cx),
                "errors":cx.try_global::<errors::Status>().map(|s| &s.0).cloned().unwrap_or_default()})))
        });
        match result.and_then(|value| value) {
            Ok(None) => continue,
            Ok(Some(value)) => return response(Ok(value)),
            Err(error) => return response(Err(error)),
        }
    }
    if matches!(control, JegControl::List) && (window.is_none() || !windows.is_empty()) {
        response(Ok(json!({"profile":profile,"windows":windows})))
    } else {
        response(Err(anyhow::anyhow!(
            "window unavailable, use app list and --window ID"
        )))
    }
}
