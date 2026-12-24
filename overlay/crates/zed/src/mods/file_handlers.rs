//! Read-only viewers for explicit opens of local worktree files.
use super::{
    Definition, LocalKey, ModView, Mode, Mods, Permission, Store, Surface, catalog::Manifest,
    files::local,
};
use anyhow::{Result, ensure};
use gpui::{App, AppContext as _, Entity, Task, WeakEntity, Window};
use project::{Project, ProjectPath};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use workspace::{Workspace, jeg_file_handlers::Builder};

pub(super) struct OpenedFile {
    pub path: ProjectPath,
    pub entry_id: project::ProjectEntryId,
    pub model_id: gpui::EntityId,
    pub snapshot: serde_json::Value,
}

impl project::ProjectItem for OpenedFile {
    fn try_open(
        _: &Entity<Project>,
        _: &ProjectPath,
        _: &mut App,
    ) -> Option<Task<Result<Entity<Self>>>> {
        // Only explicit opens may start a mod.
        None
    }

    fn entry_id(&self, _: &App) -> Option<project::ProjectEntryId> {
        Some(self.entry_id)
    }

    fn project_path(&self, _: &App) -> Option<ProjectPath> {
        Some(self.path.clone())
    }

    fn is_dirty(&self) -> bool {
        false
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    extensions: Vec<String>,
}

pub(super) fn validate(manifest: &Manifest) -> Result<()> {
    let rules = &manifest.file_handlers;
    ensure!(
        rules.is_empty() || manifest.permissions.contains(&Permission::HandleFiles),
        "file_handlers require files.handle"
    );
    ensure!(rules.len() <= 16, "too many file handlers");
    for rule in rules {
        ensure!(
            (1..=16).contains(&rule.extensions.len()),
            "expected 1–16 extensions"
        );
        for ext in &rule.extensions {
            ensure!(
                (1..=32).contains(&ext.len())
                    && ext
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
                "invalid file extension"
            );
        }
    }
    Ok(())
}

pub(super) fn matches(definition: &Definition, path: &ProjectPath) -> bool {
    definition.allows(Permission::HandleFiles)
        && path.path.extension().is_some_and(|ext| {
            definition.manifest.file_handlers.iter().any(|rule| {
                rule.extensions
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(ext))
            })
        })
}

pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    project: &Entity<Project>,
    path: &ProjectPath,
    window: &mut Window,
    cx: &mut App,
) -> Option<Task<Option<Builder>>> {
    let window_handle = window.window_handle();
    let registry = cx.global::<Mods>().0.clone();
    let mut handlers = registry.read(cx).mods.values().filter(|d| matches(d, path));
    let definition = handlers.next()?.clone();
    // Ambiguous associations always leave the native viewer in control.
    if handlers.next().is_some() {
        return None;
    }
    let model = project.read(cx);
    let entry = model.entry_for_path(path, cx)?;
    if !model.is_local()
        || model.is_via_remote_server()
        || model.is_via_collab()
        || !entry.is_file()
    {
        return None;
    }
    let entry_id = entry.id;
    let tree = model.worktree_for_id(path.worktree_id, cx)?;
    let tree = tree.read(cx);
    if !tree.is_visible() {
        return None;
    }
    let root = tree.abs_path().to_path_buf();
    let project = project.downgrade();
    let path = path.clone();
    let props = json!({"file": {
        "name": path.path.file_name()?,
        "extension": path.path.extension()?,
        "path": path.path.as_unix_str(),
        "worktreeId": path.worktree_id.to_string(),
        "readOnly": true, "remote": false
    }});
    // LocalKey is persisted. Never include the file contents in it.
    let key = LocalKey::new(&definition.id, &props).ok()?;
    let mut initial = ModView::initial(
        &definition,
        &key,
        Some(&project),
        &Store::transaction(cx),
        cx,
    );
    let relative = path.path.as_unix_str().to_owned();
    let candidate = definition.clone();
    let read = cx.background_spawn(async move {
        if !candidate.still_authorized(paths::config_dir()) {
            return None;
        }
        let target = local::resolve(&root, &relative).ok()?;
        local::read_snapshot(&target).ok()
    });
    Some(cx.spawn(async move |cx| {
        let mut snapshot = props["file"].clone();
        if let Some(text) = read.await?.filter(|text| !text.contains('\0')) {
            snapshot["text"] = json!(text);
        }
        initial["openedFile"] = snapshot.clone();
        let (worker, tree, pending) =
            ModView::prepare(&definition, props.clone(), initial, Mode::Live)
                .await
                .ok()?;
        registry.update(cx, |registry, cx| {
            if !registry
                .mods
                .get(&definition.id)
                .is_some_and(|current| Arc::ptr_eq(current, &definition))
                || !definition.still_authorized(paths::config_dir())
                || !registry.has_room(Surface::Tab, cx)
            {
                return None;
            }
            let view = cx.new(|cx| {
                let mut view = ModView::unstarted(
                    definition.clone(),
                    props,
                    key,
                    workspace,
                    project,
                    Surface::Tab,
                    window_handle,
                    cx,
                );
                view.file = Some(OpenedFile {
                    path,
                    entry_id,
                    model_id: cx.entity_id(),
                    snapshot,
                });
                view
            });
            registry.views.push(view.downgrade());
            Some(Box::new(
                move |_: &mut workspace::Pane,
                      _: &mut Window,
                      cx: &mut gpui::Context<workspace::Pane>| {
                    view.update(cx, |view, cx| {
                        view.install(definition, worker, tree, pending, cx)
                    });
                    Box::new(view) as Box<dyn workspace::ItemHandle>
                },
            ) as Builder)
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::super::{
        catalog::parse_manifest,
        runtime::{Node, Script, Sources},
    };
    use super::*;
    use util::rel_path::RelPath;

    #[test]
    fn only_approved_handlers_match_the_last_extension() -> Result<()> {
        let mut definition = Definition {
            id: "demo".into(),
            manifest: parse_manifest(
                "demo",
                r#"{"permissions":["files.handle"],"file_handlers":[{"extensions":["csv"]}]}"#,
            )?,
            source: None,
        };
        let path = |name: &str| ProjectPath {
            worktree_id: settings::WorktreeId::from_usize(1),
            path: RelPath::from_unix_str(name).unwrap().into(),
        };
        assert!(!matches(&definition, &path("report.csv")));
        definition.source = Some(Arc::new(Sources::single("")));
        assert!(matches(&definition, &path("nested/report.CSV")));
        assert!(!matches(&definition, &path("report.csv.bak")));
        Ok(())
    }

    #[test]
    fn quickjs_reads_only_the_initial_snapshot() -> Result<()> {
        let source = Sources::single(
            r#"
            import { file } from "jeg";
            export default class {
                async init() { this.text = await file.read(); }
                render() { return file.current().name + "=" + this.text; }
            }
        "#,
        );
        let script = Script::new(
            Arc::new(source),
            &serde_json::Value::Null,
            r#"{"openedFile":{"name":"a.csv","text":"a,b"}}"#,
            Mode::Live,
        )?;
        assert!(matches!(script.render("{}")?, Node::Text(text) if text == "a.csv=a,b"));
        Ok(())
    }

    #[test]
    fn validates_handler_declarations() {
        let parse = |ext: &str| {
            parse_manifest(
                "demo",
                &format!(
                    r#"{{"permissions":["files.handle"],"file_handlers":[{{"extensions":["{ext}"]}}]}}"#
                ),
            )
        };
        assert!(parse("csv").is_ok());
        for ext in ["", ".csv", "*", "../csv", "a/b"] {
            assert!(parse(ext).is_err());
        }
        assert!(parse_manifest("demo", r#"{"file_handlers":[{"extensions":["csv"]}]}"#).is_err());
    }
}
