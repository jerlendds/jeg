//! The editor owns a relay PTY. A committed tab close also ends the shell in jegd.
#[cfg(target_os = "linux")]
pub use jeg_core::linux::Client;
pub use jeg_core::*;

#[cfg(target_os = "linux")]
impl crate::Terminal {
    pub fn close_service_shell(&self, cx: &gpui::App) {
        // A relay that exited on its own may have lost the connection to a
        // previous daemon. Never kill the recovered shell in that case.
        if self.child_exited.is_some() {
            return;
        }
        let Some(address) = self.service_address.clone() else {
            return;
        };
        let executor = cx.background_executor().clone();
        cx.background_executor()
            .spawn(async move {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                loop {
                    match Client.call(Request::Kill(address.clone())) {
                        Ok(_) => break,
                        // Closing a tab during a daemon restart must also close
                        // its recovered shell. Never start a daemon just to kill.
                        Err(error)
                            if Client::disconnected(&error)
                                && std::time::Instant::now() < deadline =>
                        {
                            executor.timer(std::time::Duration::from_millis(100)).await;
                        }
                        Err(error) => {
                            log::warn!("Failed to close jegd shell {address}: {error:#}");
                            break;
                        }
                    }
                }
            })
            .detach();
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn connect(
    restore: Option<String>,
    argv: Vec<String>,
    cwd: Option<std::path::PathBuf>,
    env: Labels,
) -> anyhow::Result<(String, String, bool)> {
    let relay = std::env::current_exe()?.with_file_name("ja");
    anyhow::ensure!(relay.is_file(), "ja must be installed beside Jeg");
    use std::os::unix::fs::PermissionsExt;
    anyhow::ensure!(
        relay.metadata()?.permissions().mode() & 0o111 != 0,
        "ja is not executable"
    );
    // Attaching a mobile-visible shell must not change its persistence policy.
    let frame = if let Some(address) = restore {
        linux::ready()?;
        let frame = Client.call(Request::Attach(address))?.frame()?;
        anyhow::ensure!(frame.info.status.live(), "terminal is closed");
        frame
    } else {
        linux::shell(
            None,
            Run {
                argv,
                cwd: cwd.unwrap_or(std::env::current_dir()?),
                env,
                ..Default::default()
            },
        )?
    };
    let program = frame
        .info
        .labels
        .get("jeg.right-click")
        .is_some_and(|to| to == "program");
    Ok((
        relay.to_string_lossy().into_owned(),
        frame.info.address,
        program,
    ))
}

#[cfg(target_os = "linux")]
pub(crate) fn foreground(address: String) -> Option<crate::pty_info::ProcessInfo> {
    // Read at the end of history to request only the session metadata.
    let info = Client
        .call(Request::Read(address, u64::MAX))
        .ok()?
        .frame()
        .ok()?
        .info;
    if info.process.is_empty() {
        return None;
    }
    // A Node launcher can remain the group leader while its native CLI runs.
    // Resolve only the script name. Never put command arguments in the tab.
    let mut name = info.process;
    if matches!(
        name.as_str(),
        "node" | "bun" | "deno" | "python" | "python3"
    ) && let Some(pid) = info.pid
        && let Ok(bytes) = std::fs::read(format!("/proc/{pid}/cmdline"))
        && let Some(script) = bytes.split(|b| *b == 0).nth(1)
        && let Ok(script) = std::str::from_utf8(script)
        && !script.starts_with('-')
        && let Some(command) = crate::normalize_script_command_name(script)
    {
        name = command;
    }
    Some(crate::pty_info::ProcessInfo {
        argv: vec![name.clone()],
        name,
        cwd: info.cwd,
    })
}
