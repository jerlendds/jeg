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
) -> anyhow::Result<(String, String)> {
    let relay = std::env::current_exe()?.with_file_name("ja");
    anyhow::ensure!(relay.is_file(), "ja must be installed beside Jeg");
    let mut client = Client;
    let info = match restore {
        Some(id) => client.call(Request::Attach(id))?,
        None => client.call(Request::Run(Run {
            argv,
            cwd: cwd.unwrap_or(std::env::current_dir()?),
            env,
            keep: true,
            ..Default::default()
        }))?,
    }
    .frame()?
    .info;
    anyhow::ensure!(
        info.status.live() && info.keep,
        "terminal {} is closed or parked",
        info.address
    );
    Ok((relay.to_string_lossy().into_owned(), info.address))
}
