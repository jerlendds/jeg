use super::{Action, Address, Failure, Service, Transport};
use std::{path::PathBuf, process::Command};

type Builder = dyn Fn(&str) -> Result<Command, Failure> + Send;

/// Blocking transport. Run on the background executor only.
pub struct CoreTransport {
    address: Address,
    command: Box<Builder>,
    pub document: Option<Vec<u8>>,
    binaries: Option<PathBuf>,
}

const IDENTIFY: &str = r#"
set -eu
test "$(uname -s)" = Linux || exit 40
id="$(cat /etc/machine-id):$(id -u)"
dir="$HOME/.local/share/jeg/core"
"#;

impl CoreTransport {
    pub(super) fn new(
        address: Address,
        command: impl Fn(&str) -> Result<Command, Failure> + Send + 'static,
    ) -> Self {
        Self {
            address,
            command: Box::new(command),
            document: None,
            binaries: std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(PathBuf::from)),
        }
    }

    /// Check the identity again on the channel carrying the actual command.
    pub fn verified_command(
        &self,
        identity: &str,
        script: &str,
    ) -> Result<Command, Failure> {
        if !identity.bytes().all(|b| b.is_ascii_hexdigit() || b == b':') {
            return Err(Failure::Authentication);
        }
        (self.command)(&format!(
            "{IDENTIFY}\ntest \"$id\" = '{identity}' || exit 43\n{script}"
        ))
    }

    fn run(&self, script: &str, install: bool) -> Result<Vec<u8>, Failure> {
        let mut command = (self.command)(&format!("{IDENTIFY}\n{script}"))?;
        if install {
            let archive = tempfile::tempfile().map_err(|_| Failure::Provisioning)?;
            let mut input = archive.try_clone().map_err(|_| Failure::Provisioning)?;
            let status = Command::new("tar")
                .arg("-C")
                .arg(self.binaries.as_ref().ok_or(Failure::Provisioning)?)
                .args(["-cf", "-", "ja", "jegd"])
                .stdout(archive)
                .status()
                .map_err(|_| Failure::Provisioning)?;
            if !status.success() {
                return Err(Failure::Provisioning);
            }
            std::io::Seek::rewind(&mut input).map_err(|_| Failure::Provisioning)?;
            command.stdin(input);
        }
        let output = command.output().map_err(|_| Failure::Disconnected)?;
        let err = String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => Ok(output.stdout),
            Some(40) => Err(Failure::Unsupported),
            Some(41) => Err(Failure::VersionMismatch),
            Some(42) => Err(Failure::Document),
            Some(43) => Err(Failure::Authentication),
            Some(255)
                if err.contains("Host key verification failed")
                    || err.contains("HOST IDENTIFICATION HAS CHANGED") =>
            {
                Err(Failure::HostKey)
            }
            Some(255) if err.contains("Permission denied") => Err(Failure::Authentication),
            Some(255) | None => Err(Failure::Disconnected),
            _ if err.contains("incompatible jegd") => Err(Failure::VersionMismatch),
            _ => Err(Failure::Provisioning),
        }
    }
}

impl Transport for CoreTransport {
    fn request(
        &mut self,
        address: &Address,
        action: &Action,
        expected: Option<&str>,
    ) -> Result<Service, Failure> {
        self.document = None;
        if address != &self.address {
            return Err(Failure::UnknownMachine);
        }
        let info = self.run(
            r#"
printf '%s %s ' "$id" "$(uname -m)"
if test -x "$dir/ja" && test -x "$dir/jegd"; then
    echo installed
else
    echo missing
fi"#,
            false,
        )?;
        let mut fields = std::str::from_utf8(&info)
            .map_err(|_| Failure::Authentication)?
            .split_whitespace();
        let [Some(identity), Some(arch), Some(version), None] =
            [fields.next(), fields.next(), fields.next(), fields.next()]
        else {
            return Err(Failure::Authentication);
        };
        let (machine, uid) = identity.split_once(':').ok_or(Failure::Authentication)?;
        if machine.len() != 32
            || !machine.bytes().all(|b| b.is_ascii_hexdigit())
            || uid.parse::<u32>().is_err()
            || !uid.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(Failure::Authentication);
        }
        let service = Service {
            identity: identity.into(),
            update_available: None,
            linux_linger_disabled: None,
        };
        if expected.map_or(*action != Action::Onboard, |id| id != identity) {
            return Ok(service);
        }
        let install = version == "missing";
        if install {
            if *action == Action::Probe {
                return Err(Failure::Disconnected);
            }
            if !cfg!(target_os = "linux") || arch != std::env::consts::ARCH {
                return Err(Failure::Unsupported);
            }
        } else if version != "installed" {
            return Err(Failure::VersionMismatch);
        }

        // Repeat the identity check on the channel that actually writes the binaries.
        let mut script = format!("test \"$id\" = '{identity}' || exit 43\n");
        if install {
            script.push_str(
                r#"
umask 077
mkdir -p "$dir"
stage=$(mktemp -d "$dir/.install.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
tar -xf - -C "$stage"
test "$("$stage/ja" core-version)" = 1 || exit 41
test "$("$stage/jegd" core-version)" = 1 || exit 41
mv "$stage/jegd" "$dir/jegd"
mv "$stage/ja" "$dir/ja"
"#,
            );
        }
        script.push_str(
            r#"
test "$("$dir/ja" core-version)" = 1 || exit 41
test "$("$dir/jegd" core-version)" = 1 || exit 41
"#,
        );
        script.push_str(if *action == Action::Probe {
            "\"$dir/ja\" core-probe >/dev/null\n"
        } else {
            "\"$dir/ja\" ready >/dev/null\n"
        });
        script.push_str(
            r#"
doc="${FLATPAK_XDG_DATA_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}}/jeg/db/sessions/ja"
if test -f "$doc"; then
    head -c 4194305 "$doc" || exit 42
elif test -e "$doc" || test -L "$doc"; then
    exit 42
else
    echo '{"machine":"local","revision":0,"spaces":[]}'
fi"#,
        );
        let bytes = self.run(&script, install)?;
        if bytes.len() > 4194304 || bytes.is_empty() {
            return Err(Failure::Document);
        }
        self.document = Some(bytes);
        Ok(service)
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "ssh_fixture.rs"]
mod ssh_fixture;
