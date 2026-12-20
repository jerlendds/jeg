//! The editor owns a relay PTY only. Dropping the relay never kills a core session.
#[cfg(target_os = "linux")]
pub use jeg_core::linux::Client;
pub use jeg_core::*;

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
    let frame = linux::shell(
        restore,
        Run {
            argv,
            cwd: cwd.unwrap_or(std::env::current_dir()?),
            env,
            ..Default::default()
        },
    )?;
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
