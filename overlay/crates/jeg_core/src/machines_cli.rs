// Share the editor's lifecycle and provisioning logic without linking GPUI.
#[path = "../../remote/src/jeg_machines/lifecycle.rs"]
mod lifecycle;
use lifecycle::*;
#[path = "../../remote/src/jeg_machines/core_transport.rs"]
mod core_transport;
use anyhow::{Context, Result, bail, ensure};
use core_transport::CoreTransport;
use std::{fs, io::Write, os::unix::process::CommandExt, process::Command};

fn quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

pub fn dispatch(op: &str, args: &[String]) -> Result<()> {
    let home = jeg_core::linux::home()?.join("machines");
    fs::create_dir_all(&home)?;
    if op == "machine" && args == ["ls"] {
        let mut names = Vec::new();
        for entry in fs::read_dir(home)? {
            let entry = entry?;
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix("ssh-"))
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        println!("local");
        for name in names {
            println!("{name}");
        }
        return Ok(());
    }
    let login = op == "machine";
    let [flag, name, rest @ ..] = args else {
        bail!("use ja machine ls, ja machine login HOST or ja {op} --on HOST PROGRAM");
    };
    if login {
        ensure!(
            flag == "login" && rest.is_empty(),
            "usage: ja machine login HOST"
        );
    } else {
        ensure!(flag == "--on", "expected --on HOST");
    }
    let rest = if op == "exec" && rest.first().is_some_and(|s| s == "--") {
        &rest[1..]
    } else {
        rest
    };
    ensure!(
        op != "exec"
            || rest
                .first()
                .is_some_and(|s| !s.is_empty() && !s.starts_with('-')),
        "expected PROGRAM after --on HOST"
    );
    let address = Address::Ssh {
        alias: name.clone(),
        user: None,
        port: None,
    };
    ensure!(
        name != "local" && address.login().is_some(),
        "expected a remote SSH alias"
    );
    let path = home.join(format!("ssh-{name}"));
    let trusted = match fs::read_to_string(&path) {
        Ok(id) => Some(id),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            ensure!(login, "run ja machine login {name} first");
            None
        }
        Err(e) => return Err(e.into()),
    };
    let alias = name.clone();
    let mut transport = CoreTransport::new(address.clone(), move |script| {
        let mut ssh = Command::new("ssh");
        ssh.args(["-T", "-oConnectTimeout=10"]);
        if !login {
            ssh.args(["-oBatchMode=yes", "-oStrictHostKeyChecking=yes"]);
        }
        ssh.arg(&alias).arg(format!("sh -c {}", quote(script)));
        Ok(ssh)
    });
    let mut machines = Machines::new("local".into());
    let first = trusted.is_none();
    machines.register(address.clone(), name.clone(), false, trusted);
    let action = if first {
        Action::Onboard
    } else if login {
        Action::Login
    } else {
        Action::Reconnect
    };
    let status = machines
        .perform(&address, action, &mut transport)
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let Status::Ready(service) = status else {
        bail!(
            "{name}: {status:?}. Verify the SSH host and account with ssh {name}, then retry ja machine login {name}"
        );
    };
    if first {
        let mut tmp = tempfile::NamedTempFile::new_in(home)?;
        tmp.write_all(service.identity.as_bytes())?;
        tmp.persist_noclobber(path)?;
    }
    if login {
        println!("{name} ready");
        return Ok(());
    }
    let mut script = if op == "run" {
        String::from("exec \"$dir/ja\" run --json")
    } else {
        String::from("exec")
    };
    for arg in rest {
        script.push(' ');
        script.push_str(&quote(arg));
    }
    let mut command = transport
        .verified_command(&service.identity, &script)
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    if op == "exec" {
        return Err(command.exec()).context("starting ssh");
    }
    let output = command.stderr(std::process::Stdio::inherit()).output()?;
    ensure!(
        output.status.success(),
        "{name}: remote run failed ({})",
        output.status
    );
    let mut info: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let address = format!(
        "{name}/{}",
        info["address"].as_str().context("missing remote address")?
    );
    if rest
        .iter()
        .take_while(|s| *s != "--")
        .any(|s| s == "--json")
    {
        info["address"] = address.into();
        println!("{info}");
    } else {
        println!("{address}");
    }
    Ok(())
}
