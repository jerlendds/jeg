use super::{config, errors};
use anyhow::{Context as _, Result};
use gpui::{App, Modifiers};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) fn install(cx: &mut App) {
    cx.intercept_keystrokes(|event, _, cx| {
        if event.keystroke.key == "escape"
            && event.keystroke.modifiers
                == (Modifiers {
                    control: true,
                    alt: true,
                    shift: true,
                    ..Modifiers::default()
                })
        {
            cx.stop_propagation();
            cx.defer(|cx| {
                recover(paths::config_dir(), cx, |cx| {
                    super::super::reload_keymaps(cx, Vec::new());
                });
            });
        }
    })
    .detach();
}

fn recover(root: &Path, cx: &mut App, reset_native_keys: fn(&mut App)) {
    let active_layout = cx
        .try_global::<config::Consumer>()
        .and_then(|consumer| (consumer.active_layout)(cx))
        .filter(|path| config::is_layout(path));
    let mut files = vec![
        PathBuf::from(config::KEYS_FILE),
        PathBuf::from("keymap.json"),
    ];
    files.extend(active_layout);
    for file in files {
        match backup(root, &file) {
            Ok(()) => {
                errors::set(&file, None, cx);
                if config::is_consumer_file(&file) {
                    config::apply(&file, Ok(None), cx);
                }
                if file == Path::new("keymap.json") {
                    reset_native_keys(cx);
                }
            }
            Err(error) => errors::set(&file, Some(format!("Recovery failed: {error:#}")), cx),
        }
    }
}

fn backup(config: &Path, file: &Path) -> Result<()> {
    let path = config.join(file);
    if let Some(parent) = path.parent().filter(|parent| *parent != config) {
        match parent.symlink_metadata() {
            Ok(meta) => anyhow::ensure!(meta.is_dir(), "layout directory is not a real directory"),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
    match path.symlink_metadata() {
        Ok(meta) => anyhow::ensure!(!meta.is_dir(), "expected a file, not a directory"),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".reset-{stamp}"));
    let backup = PathBuf::from(name);
    anyhow::ensure!(!backup.exists(), "backup already exists");
    fs::rename(&path, &backup).with_context(|| format!("backing up {}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Layout(Option<serde_json::Value>);
    impl gpui::Global for Layout {}

    #[gpui::test]
    fn recovers_the_active_layout_without_parsing_failed_files(cx: &mut gpui::TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        let config = root.path();
        let layout = Path::new("layouts/custom.json");
        fs::create_dir(config.join("layouts")).unwrap();
        fs::write(config.join(layout), r#"{"name":"Custom"}"#).unwrap();
        fs::write(config.join("layouts/alternate.json"), "{}").unwrap();
        fs::write(config.join("keys.json"), "not even JSON").unwrap();
        fs::write(config.join("AGENTS.local.md"), "notes").unwrap();

        cx.update(|cx| {
            cx.set_global(Layout::default());
            cx.set_global(config::Consumer {
                apply: |path, value, cx| {
                    if config::is_layout(path) {
                        cx.set_global(Layout(value.cloned()));
                    }
                    Ok(())
                },
                active_layout: |_| Some("layouts/custom.json".into()),
            });
            config::apply(layout, config::read(config, layout), cx);
            assert!(cx.global::<Layout>().0.is_some());

            fs::write(config.join(layout), "{ invalid").unwrap();
            config::apply(layout, config::read(config, layout), cx);
            assert!(cx.global::<Layout>().0.is_some());

            recover(config, cx, |_| {});
            assert!(cx.global::<Layout>().0.is_none());
        });
        assert!(!config.join(layout).exists());
        assert!(!config.join("keys.json").exists());
        assert!(config.join("layouts/alternate.json").exists());
        assert!(config.join("AGENTS.local.md").exists());
        for (dir, prefix, contents) in [
            ("layouts", "custom.json.reset-", "{ invalid"),
            ("", "keys.json.reset-", "not even JSON"),
        ] {
            let entry = fs::read_dir(config.join(dir))
                .unwrap()
                .filter_map(|entry| entry.ok())
                .find(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
                .expect("missing recovery backup");
            assert_eq!(fs::read_to_string(entry.path()).unwrap(), contents);
        }
    }
}
