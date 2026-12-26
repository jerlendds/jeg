//! The paired Workbench binds the screen identity. Only reviewed host code executes.
use super::{auth, files};
use anyhow::{Context, Result, ensure};
use rustix::fs::{Mode, OFlags};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{ErrorKind, Read, Seek, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn read(file: File) -> Result<String> {
    ensure!(file.metadata()?.is_file(), "Expected a regular file");
    let mut data = String::new();
    file.take(65537).read_to_string(&mut data)?;
    ensure!(data.len() <= 65536, "File exceeds 64 KiB");
    Ok(data)
}

pub(super) fn run(
    config: &Path,
    screen: &str,
    revision: &str,
    script: &str,
    input: Value,
) -> Result<Value> {
    let simple = |s: &str| {
        (1..=64).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    };
    let (stem, kind) = script
        .rsplit_once('.')
        .context("Expected a .py or .sh script")?;
    ensure!(
        simple(screen) && simple(stem),
        "Invalid screen or script name"
    );
    let mut command = match kind {
        "py" => {
            let mut cmd = Command::new("/usr/bin/python3");
            cmd.args(["-I", "-c"]);
            cmd
        }
        "sh" => {
            let mut cmd = Command::new("/bin/bash");
            cmd.args(["--noprofile", "--norc", "-c"]);
            cmd
        }
        _ => anyhow::bail!("Expected a .py or .sh script"),
    };
    let input = serde_json::to_vec(&input)?;
    ensure!(input.len() <= 8192, "Script input exceeds 8 KiB");
    let config_dir: File = rustix::fs::open(config, files::DIR, Mode::empty())?.into();
    let permissions = files::child(
        &config_dir,
        "mobile-mod-permissions.json",
        files::FILE | OFlags::RDONLY,
    )
    .context("No mobile-mod-permissions.json approval")?;
    let grants: Value = serde_json::from_str(&read(permissions)?)?;
    let grant = &grants[screen];
    ensure!(
        grant["view"] == revision && grant["scripts"][script].is_string(),
        "This screen and script need approval in mobile-mod-permissions.json"
    );
    let root = config.join("mods/mobile");
    let snapshot = files::mobile_mods(&root, "")?;
    let source = snapshot["screens"][screen]
        .as_str()
        .context("Screen removed")?;
    ensure!(
        auth::hash(source.as_bytes()) == revision,
        "Screen changed. Sync again."
    );
    let folder = root.join(screen);
    let dir: File = rustix::fs::open(&folder, files::DIR, Mode::empty())?.into();
    let code = read(files::child(&dir, script, files::FILE | OFlags::RDONLY)?)?;
    ensure!(
        grant["scripts"][script] == auth::hash(code.as_bytes()),
        "Script changed. Review mobile-mod-permissions.json"
    );
    // Execute the verified bytes. Never interpolate input into a command.
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(&input)?;
    stdin.write_all(b"\n")?;
    stdin.rewind()?;
    command
        .arg(code)
        .current_dir(folder)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = command.spawn()?;
    let mut out = child.stdout.take().context("Missing stdout")?;
    let mut err = child.stderr.take().context("Missing stderr")?;
    let result = (|| -> Result<Value> {
        rustix::fs::fcntl_setfl(&out, OFlags::NONBLOCK)?;
        rustix::fs::fcntl_setfl(&err, OFlags::NONBLOCK)?;
        let deadline = Instant::now() + Duration::from_secs(8);
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let drain = |pipe: &mut dyn Read, buffer: &mut Vec<u8>| -> Result<()> {
            if let Err(e) = pipe.take(65537 - buffer.len() as u64).read_to_end(buffer)
                && e.kind() != ErrorKind::WouldBlock
            {
                return Err(e.into());
            }
            ensure!(buffer.len() <= 65536, "Script output exceeds 64 KiB");
            Ok(())
        };
        loop {
            drain(&mut out, &mut stdout)?;
            drain(&mut err, &mut stderr)?;
            if let Some(status) = child.try_wait()? {
                drain(&mut out, &mut stdout)?;
                drain(&mut err, &mut stderr)?;
                return Ok(json!({"ok":status.success(),"code":status.code(),
                    "stdout":String::from_utf8_lossy(&stdout),"stderr":String::from_utf8_lossy(&stderr)}));
            }
            ensure!(Instant::now() < deadline, "Script timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err() && child.try_wait()?.is_none() {
        use rustix::process::{Pid, Signal, kill_process_group};
        if let Some(pid) = Pid::from_raw(child.id() as i32) {
            let _ = kill_process_group(pid, Signal::KILL);
        }
        let _ = child.wait();
    }
    result
}
