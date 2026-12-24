#[cfg(target_os = "linux")]
mod mobile;

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    use jeg_core::linux::service;
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => jeg_core::linux::serve(),
        Some("serve") if args.len() == 0 => jeg_core::linux::serve(),
        Some("serve") if args.len() == 1 && args.next().as_deref() == Some("--managed") => {
            service::run_managed()
        }
        Some("install") if args.len() == 0 => {
            let report = service::install()?;
            println!(
                "jegd.service enabled for this user. Terminal service ready (PID {}).",
                report.pid
            );
            if report.pending {
                println!(
                    "Use the Jeg command palette to run `jeg: restart daemon` to switch immediately."
                );
            }
            Ok(())
        }
        Some("uninstall") if args.len() == 0 => {
            service::uninstall()?;
            println!(
                "Removed the Jeg user service. Saved terminal metadata and pairings are unchanged."
            );
            Ok(())
        }
        Some("core-version") => {
            println!("{}", jeg_core::VERSION);
            Ok(())
        }
        Some("--help" | "-h") => {
            println!(
                "jegd [serve]  Run the local terminal service in the foreground (protocol v1).\n\
                 jegd install  Install or update the systemd user service and enable it now.\n\
                 jegd uninstall  Stop, disable and remove the user service.\n\
                 \nOptional phone access, for the owner of this Linux account:\n\
                 jegd listen [--bind IP:PORT] [--project DIR]...\n\
                 jegd pair [--host HOST] [--no-qr]\n\
                 jegd devices\n\
                 jegd revoke DEVICE_ID\n\
                 \nThe listener defaults to 127.0.0.1:7643. Specify a LAN or VPN address for a phone.\n\
                 Paired devices can operate live shells and edit files as you. --project adds a shortcut."
            );
            Ok(())
        }
        Some(cmd) => mobile::run(cmd, args),
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("jegd requires Linux");
    std::process::exit(1)
}
