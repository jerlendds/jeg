use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use jeg_core::{Backend, Request};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};

#[derive(Subcommand)]
pub(super) enum Operation {
    List {
        #[arg(long, default_value = "local")]
        machine: String,
    },
    Run {
        #[arg(long, default_value = "local")]
        machine: String,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(last = true, required = true)]
        argv: Vec<String>,
    },
    Read {
        target: String,
        #[arg(long, default_value_t = 0)]
        cursor: u64,
    },
    Send {
        target: String,
        text: String,
    },
    Wait {
        target: String,
        #[arg(long, default_value_t = 30)]
        timeout: u64,
    },
    Label {
        target: String,
        label: String,
    },
    Kill {
        target: String,
    },
}

fn target(input: &str) -> Result<(&str, &str)> {
    let (machine, id) = input.split_once(':').unwrap_or(("local", input));
    ensure!(
        !machine.is_empty() && !id.is_empty() && !id.contains(':'),
        "expected [machine:]terminal"
    );
    Ok((machine, id))
}

fn execute<B: Backend>(op: Operation, connect: impl FnOnce(&str) -> Result<B>) -> Result<Value> {
    use Operation::*;
    let (machine, id) = match &op {
        List { machine } | Run { machine, .. } => (machine.as_str(), ""),
        Read { target: t, .. }
        | Send { target: t, .. }
        | Wait { target: t, .. }
        | Label { target: t, .. }
        | Kill { target: t } => target(t)?,
    };
    let mut backend = connect(machine)?;
    let machine = machine.to_owned();
    let id = id.to_owned();
    let req = match op {
        List { .. } => Request::List,
        Run { cwd, argv, .. } => Request::Run(jeg_core::Run {
            cwd: std::path::absolute(cwd.unwrap_or_else(|| ".".into()))?,
            argv,
            ..Default::default()
        }),
        Read { cursor, .. } => Request::Read(id, cursor),
        Send { text, .. } => Request::Send(id, text.into_bytes()),
        Wait { timeout, .. } => {
            return Ok(
                json!({"machine":machine,"status":backend.wait(&id, Duration::from_secs(timeout))?}),
            );
        }
        Label { label, .. } => {
            let (key, value) = label.split_once('=').context("expected key=value")?;
            ensure!(!key.is_empty(), "empty label");
            Request::Label(id, [(key.to_owned(), value.to_owned())].into())
        }
        Kill { .. } => Request::Kill(id),
    };
    Ok(
        json!({"machine":machine,"reply":backend.call(req).context("terminal service request failed")?}),
    )
}

pub(super) fn run(op: Operation) -> Result<Value> {
    #[cfg(target_os = "linux")]
    return execute(op, |machine| {
        if machine != "local" {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                format!("terminal service unavailable for machine {machine}"),
            )
            .into());
        }
        Ok(jeg_core::linux::Client)
    });
    #[cfg(not(target_os = "linux"))]
    anyhow::bail!("terminal service unavailable on this platform")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_before_dispatch() -> Result<()> {
        let mut backend = jeg_core::Memory::default();
        backend.call(Request::Run(jeg_core::Run {
            argv: vec!["test".into()],
            cwd: "/".into(),
            ..Default::default()
        }))?;
        let reply = execute(
            Operation::Read {
                target: "remote:t1".into(),
                cursor: 0,
            },
            |name| {
                assert_eq!(name, "remote");
                Ok(backend)
            },
        )?;
        assert_eq!(reply["reply"]["Frame"]["info"]["address"], "t1");
        assert_eq!(target("t2")?, ("local", "t2"));
        assert!(target("remote:").is_err());
        assert!(
            run(Operation::Kill {
                target: "missing:t1".into()
            })
            .is_err()
        );
        Ok(())
    }
}
