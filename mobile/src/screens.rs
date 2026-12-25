use rquickjs::{function::Func, Ctx, Exception};
use serde::Deserialize;
use std::{fs, io::Read, path::Path};

#[derive(Deserialize)]
pub struct Screen {
    pub key: String,
    #[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
    pub source: String,
    pub agents: Option<serde_json::Value>,
    pub panes: Option<serde_json::Value>,
}

impl Screen {
    pub fn install<'js>(&self, ctx: &Ctx<'js>, root: &Path) -> rquickjs::Result<()> {
        if self.key.is_empty()
            || self.key.len() > 108
            || !self
                .key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(Exception::throw_message(ctx, "Invalid screen id"));
        }
        let path = root.join("mobile-data").join(&self.key);
        for directory in [root.join("mobile-data"), path.clone()] {
            if directory
                .symlink_metadata()
                .is_ok_and(|meta| !meta.is_dir())
            {
                return Err(Exception::throw_message(
                    ctx,
                    "Expected a real storage directory",
                ));
            }
        }
        if let Some(threads) = &self.agents {
            ctx.globals().set("agentThreads", threads.to_string())?;
            #[cfg(target_os = "android")]
            ctx.globals().set(
                "requestAgentMessage",
                Func::from(move |ctx: Ctx<'js>, thread: String, text: String| {
                    crate::android::propose_message(&thread, &text)
                        .map_err(|e| Exception::throw_message(&ctx, &e))
                }),
            )?;
        }
        let reader = path.clone();
        ctx.globals().set(
            "desktopPanes",
            self.panes
                .as_ref()
                .map_or_else(|| "null".to_owned(), ToString::to_string),
        )?;
        ctx.globals().set(
            "readMobileFile",
            Func::from(move |ctx: Ctx<'js>, name: String| {
                read(&reader, &name).map_err(|e| Exception::throw_message(&ctx, &e.to_string()))
            }),
        )?;
        ctx.globals().set(
            "writeMobileFile",
            Func::from(move |ctx: Ctx<'js>, name: String, text: String| {
                write(&path, &name, &text)
                    .map_err(|e| Exception::throw_message(&ctx, &e.to_string()))
            }),
        )
    }
}

const LIMIT: u64 = 256 * 1024;

fn check(name: &str) -> std::io::Result<()> {
    if name.starts_with('.')
        || name.is_empty()
        || name.len() > 80
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    {
        return Err(std::io::Error::other("Expected a simple file name"));
    }
    Ok(())
}

fn read(dir: &Path, name: &str) -> std::io::Result<Option<String>> {
    check(name)?;
    let path = dir.join(name);
    let meta = match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(std::io::Error::other(
            "Expected a regular file up to 256 KiB",
        ));
    }
    let mut text = String::new();
    fs::File::open(path)?
        .take(LIMIT)
        .read_to_string(&mut text)?;
    Ok(Some(text))
}

fn write(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    check(name)?;
    if text.len() as u64 > LIMIT {
        return Err(std::io::Error::other("Maximum file size is 256 KiB"));
    }
    fs::create_dir_all(dir)?;
    let mut count = 0;
    for entry in fs::read_dir(dir)? {
        let file = entry?.file_name();
        if file != name && file != ".saving" {
            count += 1;
        }
        if count >= 32 {
            return Err(std::io::Error::other("Maximum 32 files per screen"));
        }
    }
    let tmp = dir.join(".saving");
    use std::io::Write;
    if tmp.symlink_metadata().is_ok() {
        fs::remove_file(&tmp)?;
    }
    fs::File::create_new(&tmp)?.write_all(text.as_bytes())?;
    fs::rename(tmp, dir.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversations_are_shared_only_at_launch() {
        let root = std::env::temp_dir().join(format!("jeg-agents-{}", std::process::id()));
        let mut screen = Screen {
            key: "phone-agents".into(),
            source: include_str!("../examples/agents.js").into(),
            agents: None,
            panes: None,
        };
        let theme = jeg_theme::provider::builtin(jeg_theme::Appearance::Dark).snapshot;
        let load = |s: &Screen| {
            crate::runtime::View::with_screen(&s.source, &theme, Some((s, &root))).unwrap()
        };
        assert!(load(&screen).tree.items[1].text.as_ref().unwrap().contains("Share"));
        screen.agents = Some(serde_json::json!([{"id":"t1","title":"Review","status":"idle"}]));
        let view = load(&screen);
        assert!(view.tree.items[1].items[0].text.as_ref().unwrap().contains("Review · idle"));
        screen.source = r#"import { agents } from "jeg";
            import { div } from "gpui-kit";
            export default class Test {
                render() {
                    try { agents.send("other", "hello"); } catch (_) { return div().child("denied"); }
                    throw Error("Unshared thread was accepted");
                }
            }"#.into();
        assert_eq!(load(&screen).tree.items[0].text.as_deref(), Some("denied"));
    }

    #[test]
    fn tasks_persist_and_paths_are_scoped() {
        let root = std::env::temp_dir().join(format!("jeg-screen-{}", std::process::id()));
        let screen = Screen {
            key: "phone-tasks".into(),
            source: include_str!("../examples/tasks.js").into(),
            agents: None,
            panes: Some(serde_json::json!([{}])),
        };
        let theme = jeg_theme::provider::builtin(jeg_theme::Appearance::Dark).snapshot;
        let load = || {
            crate::runtime::View::with_screen(&screen.source, &theme, Some((&screen, &root)))
                .unwrap()
        };
        let mut view = load();
        assert_eq!(
            view.tree.items.last().unwrap().text.as_deref(),
            Some("Open desktop panes · 1")
        );
        view.update(view.tree.items[1].action).unwrap();
        assert_eq!(load().tree.items[0].text.as_deref(), Some("Tasks · 1"));
        assert!(read(&root, "../view.js").is_err());
        assert!(write(&root, "/outside", "").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
#[test]
#[ignore = "Set JEG_TEST_SCREEN to a trusted screen"]
fn load_screen_from_disk() {
    let root = std::env::temp_dir().join(format!("jeg-preview-{}", std::process::id()));
    let screen = Screen {
        key: "check".into(),
        source: fs::read_to_string(std::env::var_os("JEG_TEST_SCREEN").unwrap()).unwrap(),
        agents: None,
        panes: None,
    };
    let theme = jeg_theme::provider::builtin(jeg_theme::Appearance::Dark).snapshot;
    crate::runtime::View::with_screen(&screen.source, &theme, Some((&screen, &root))).unwrap();
    if root.exists() { fs::remove_dir_all(root).unwrap(); }
}
