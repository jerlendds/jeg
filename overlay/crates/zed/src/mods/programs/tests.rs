use super::{
    catalog::Catalog,
    launcher::{Inventory, Shell},
};
use serde_json::json;
use std::time::{Duration, Instant};

#[test]
fn precedence_and_overrides() {
    let settings = json!({"interpreters":["pipx"],"shells":["xonsh"],"programs":{
        "python3":{"name":"🐍"},"other":{"match":["python3","tool-dev"],"name":"工具","icon":"🪶","tile":"#345678"},
        "claude":{"name":"Claude local"},"alternate":{"run":["claude","--test"]}
    }});
    let c = Catalog::load(Some(&settings)).unwrap();
    assert_eq!(
        c.identity(Some("python3"), Some("tool-dev"), None)["name"],
        "🐍"
    );
    assert_eq!(
        c.identity(None, Some("agent"), Some("claude"))["id"],
        "cursor"
    );
    assert_eq!(c.identity(None, Some("xonsh"), None)["id"], "shell");
    assert_eq!(
        c.identity(None, None, Some("claude"))["name"],
        "Claude local"
    );
    let target = c.process(&["pipx".into(), "run".into(), "/bin/tool-dev".into()]);
    let icon = c.identity(None, target.as_deref(), Some("agent"));
    assert_eq!(icon["icon"], "🪶");
    assert_eq!(icon["name"], "工具");
    assert_eq!(
        c.process(&["node".into(), "vite.js".into()]).as_deref(),
        Some("vite")
    );
    assert_eq!(
        c.process(&["npx".into(), "vitest".into()]).as_deref(),
        Some("vitest")
    );
    assert!(
        c.launchers()
            .any(|(key, run)| key == "alternate" && run.len() == 2)
    );
    assert!(
        c.launchers()
            .any(|(key, run)| key == "codex" && run == ["codex", "--no-daemon"])
    );
    assert!(Catalog::load(Some(&json!({"programs":{"bad":{"run":[]}}}))).is_err());
    assert!(Catalog::load(Some(&json!({"programs":{"bad":{"tile":"#fake"}}}))).is_err());
}

#[test]
fn profiles_and_inventory() {
    let c = Catalog::load(None).unwrap();
    for program in ["sh", "bash", "dash", "fish", "zsh", "ksh", "unsupported"] {
        let shell = Shell::new(program.into(), true);
        let argv = shell.launch(&["a'b".into(), "$x".into()]);
        assert_eq!(&argv[1..4], ["-l", "-i", "-c"]);
        assert!(argv[4].contains("exec "));
        assert!(
            shell
                .probe(&c)
                .starts_with(&format!("'{}' '-l' '-i' '-c'", argv[0]))
        );
        if program == "unsupported" {
            assert_eq!(argv[0], "/bin/sh");
        }
    }
    for output in [None, Some(&b"JEG:1"[..]), Some(&b"JEG:1x"[..])] {
        assert!(Inventory::parse(output, 2).current().is_none());
    }
    assert_eq!(
        Inventory::parse(Some(b"profile\nJEG:10\n"), 2)
            .current()
            .unwrap(),
        [true, false]
    );
    assert!(
        Inventory::Ready(Instant::now() - Duration::from_secs(61), vec![true])
            .current()
            .is_none()
    );
}

#[cfg(target_os = "linux")]
#[test]
fn bash_checks_and_launches_literal_arguments() {
    use std::process::Command;
    let shell = Shell::new("/bin/bash".into(), false);
    let c = Catalog::load(Some(
        &json!({"programs":{"test":{"run":["/bin/true"]},"missing":{"run":["missing ' command"]}}}),
    ))
    .unwrap();
    let output = Command::new("/bin/sh")
        .args(["-c", &shell.probe(&c)])
        .env("HOME", "/nonexistent")
        .output()
        .unwrap();
    assert!(output.status.success());
    let results = Inventory::parse(Some(&output.stdout), c.launchers().count());
    for ((id, _), installed) in c.launchers().zip(results.current().unwrap()) {
        if id == "test" || id == "missing" {
            assert_eq!(*installed, id == "test");
        }
    }
    let literal = "hi ' $(echo expanded) ; 🌻";
    let argv = shell.launch(&["/usr/bin/printf".into(), "%s".into(), literal.into()]);
    let output = Command::new(&argv[0])
        .args(&argv[1..])
        .env("HOME", "/nonexistent")
        .output()
        .unwrap();
    assert_eq!(output.stdout, literal.as_bytes());
}

#[cfg(target_os = "linux")]
#[test]
fn inventory_follows_the_selected_shell_environment() {
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};
    // A fake login shell provides a function only for remote launches. Neither
    // check should treat the interactive alias as an executable.
    let dir = tempfile::tempdir().unwrap();
    let bash = dir.path().join("bash");
    fs::write(
        &bash,
        r#"#!/bin/sh
if [ "$1" = -l ]; then
    shift
    export REMOTE_PROFILE=1
fi
exec /bin/bash --noprofile --rcfile "$0.rc" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&bash, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        dir.path().join("bash.rc"),
        r#"
if [[ $REMOTE_PROFILE == 1 ]]; then
    jeg_remote_tool() { printf remote; }
fi
alias jeg_alias_only=true
"#,
    )
    .unwrap();
    let c = Catalog::load(Some(&json!({"programs":{
        "remote":{"run":["jeg_remote_tool"]},"alias":{"run":["jeg_alias_only"]}
    }})))
    .unwrap();
    for remote in [false, true] {
        let shell = Shell::new(bash.to_str().unwrap().into(), remote);
        let output = Command::new("/bin/sh")
            .args(["-c", &shell.probe(&c)])
            .env_clear()
            .output()
            .unwrap();
        assert!(output.status.success());
        let results = Inventory::parse(Some(&output.stdout), c.launchers().count());
        for ((id, _), installed) in c.launchers().zip(results.current().unwrap()) {
            if id == "remote" {
                assert_eq!(*installed, remote);
            }
            if id == "alias" {
                assert!(!installed);
            }
        }
        if remote {
            let argv = shell.launch(&["jeg_remote_tool".into()]);
            let output = Command::new(&argv[0])
                .args(&argv[1..])
                .env_clear()
                .output()
                .unwrap();
            assert_eq!(output.stdout, b"remote");
        }
    }
}

#[test]
fn guide_catalog_and_reported_identity() {
    assert_eq!(Catalog::load(None).unwrap().len(), 124);
    let catalog = Catalog::load(Some(&json!({"programs":{
        "claude":{"name":"Review","match":["review-cli"],"tile":"#334155"}
    }})))
    .unwrap();
    let process = catalog.process(&["node".into(), "/bin/vite.js".into()]);
    assert_eq!(
        catalog.identity(None, process.as_deref(), None)["name"],
        "Vite"
    );
    let reported = catalog.identity(Some("review-cli"), None, None);
    assert_eq!(reported["name"], "Review");
    assert_eq!(reported["tile"], "#334155");
    assert_eq!(reported["icon"], "ai_claude");
    assert_eq!(
        catalog.identity(Some("review-cli"), process.as_deref(), Some("codex")),
        reported
    );
}

#[test]
fn failed_probe_retries_and_rank_keeps_installation_on_its_machine() {
    let catalog = Catalog::load(None).unwrap();
    let count = catalog.launchers().count();
    assert!(!Inventory::Pending.needs_probe());
    let failed = Inventory::parse(Some(b"login failed"), count);
    assert!(failed.needs_probe());
    let bits: String = catalog
        .launchers()
        .map(|(id, _)| if id == "kiro" { '1' } else { '0' })
        .collect();
    let remote = Inventory::parse(Some(format!("JEG:{bits}").as_bytes()), count);
    assert!(!remote.needs_probe());
    let ranked = catalog.known_agents(remote.current(), Some(&[("kiro".into(), 2)].into()));
    assert_eq!(ranked[0]["id"], "kiro");
    assert_eq!(ranked[0]["installed"], true);
    assert!(ranked[1..].iter().all(|a| a["installed"] == false));
    let local = catalog.known_agents(None, None);
    assert_ne!(local[0]["id"], "kiro");
    assert!(local.iter().all(|a| a["installed"].is_null()));
}
