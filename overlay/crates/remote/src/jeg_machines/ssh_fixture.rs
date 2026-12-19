//! Opt-in loopback test. No user SSH files or real session documents are used.
use super::*;
use crate::jeg_machines::{Machines, Status};
use std::{fs, net::TcpListener, process::Child, time::Duration};

struct Fixture {
    server: Child,
    home: PathBuf,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
        // Only stop the private service started by this fixture.
        let daemon = self.home.join(".local/share/jeg/core/jegd");
        for process in fs::read_dir("/proc").unwrap().flatten() {
            if fs::read_link(process.path().join("exe")).as_ref().ok() == Some(&daemon) {
                let _ = Command::new("kill").arg(process.file_name()).status();
            }
        }
    }
}

#[test]
#[ignore = "requires loopback OpenSSH and JEG_TEST_BIN pointing at a Linux build"]
fn loopback_core() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let home = dir.path();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    for name in ["host", "client"] {
        assert!(
            Command::new("ssh-keygen")
                .current_dir(home)
                .args(["-q", "-t", "ed25519", "-N", "", "-f", name])
                .status()
                .unwrap()
                .success()
        );
    }
    let public = fs::read_to_string(home.join("host.pub")).unwrap();
    fs::write(home.join("known"), format!("[127.0.0.1]:{port} {public}")).unwrap();
    let base = home.display();
    fs::write(
        home.join("config"),
        format!(
            "ListenAddress 127.0.0.1
Port {port}
HostKey {base}/host
PidFile {base}/pid
AuthorizedKeysFile {base}/client.pub
PasswordAuthentication no
KbdInteractiveAuthentication no
DisableForwarding yes
# The ephemeral authorized key lives below the shared /tmp directory.
StrictModes no
LogLevel ERROR
"
        ),
    )
    .unwrap();
    let server = Command::new("/usr/sbin/sshd")
        .args(["-D", "-e", "-f"])
        .arg(home.join("config"))
        .spawn()
        .unwrap();
    let mut fixture = Fixture {
        server,
        home: home.to_owned(),
    };
    for _ in 0..100 {
        if home.join("pid").exists() {
            break;
        }
        assert!(fixture.server.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(20));
    }
    let address = Address::Ssh {
        alias: "127.0.0.1".into(),
        port: Some(port),
        user: None,
    };
    let mut machines = Machines::new("local".into());
    machines.register(address.clone(), "fixture".into(), true, None);
    let root = home.to_owned();
    let mut transport = CoreTransport::new(address.clone(), move |script| {
        let mut cmd = Command::new("ssh");
        cmd.current_dir(&root)
            .args([
                "-F",
                "/dev/null",
                "-T",
                "-oBatchMode=yes",
                "-oIdentitiesOnly=yes",
                "-oStrictHostKeyChecking=yes",
                "-oUserKnownHostsFile=known",
                "-i",
                "client",
                "-p",
                &port.to_string(),
                "127.0.0.1",
            ])
            .arg(format!(
                "export HOME={}\nunset XDG_DATA_HOME FLATPAK_XDG_DATA_HOME JEG_CORE_HOME\n{script}",
                root.display()
            ));
        Ok(cmd)
    });
    transport.binaries = Some(
        PathBuf::from(std::env::var_os("JEG_TEST_BIN").unwrap())
            .canonicalize()
            .unwrap(),
    );
    let core = home.join(".local/share/jeg/core");
    fs::rename(home.join("client.pub"), home.join("denied")).unwrap();
    assert_eq!(
        machines.perform(&address, Action::Onboard, &mut transport),
        Ok(&Status::Unavailable(Failure::Authentication))
    );
    fs::rename(home.join("denied"), home.join("client.pub")).unwrap();
    let peer = transport
        .request(&address, &Action::Reconnect, Some("different"))
        .unwrap();
    assert!(!core.exists());
    assert!(
        matches!(machines.perform(&address,Action::Onboard,&mut transport).unwrap(),Status::Ready(s) if s.identity == peer.identity)
    );
    let doc = home.join(".local/share/jeg/db/sessions/ja");
    fs::create_dir_all(doc.parent().unwrap()).unwrap();
    let next = br#"{"machine":"local","revision":2,"spaces":[]}"#;
    fs::write(&doc, next).unwrap();
    assert!(matches!(
        machines.perform(&address, Action::Reconnect, &mut transport),
        Ok(Status::Ready(_))
    ));
    assert_eq!(transport.document.as_deref(), Some(next.as_slice()));
    fs::write(core.join("ja"), "#!/bin/sh\necho 99\n").unwrap();
    assert_eq!(
        machines.perform(&address, Action::Reconnect, &mut transport),
        Ok(&Status::Unavailable(Failure::VersionMismatch))
    );
    fixture.server.kill().unwrap();
    fixture.server.wait().unwrap();
    assert_eq!(
        machines.perform(&address, Action::Reconnect, &mut transport),
        Ok(&Status::Unavailable(Failure::Disconnected))
    );
}
