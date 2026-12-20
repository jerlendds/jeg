#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        None | Some("serve") => jeg_core::linux::serve(),
        Some("core-version") => {
            println!("{}", jeg_core::VERSION);
            Ok(())
        }
        Some("--help") => {
            println!(
                "jegd [serve]  Run Jeg's local terminal service in the foreground (protocol v1)."
            );
            Ok(())
        }
        _ => anyhow::bail!("usage: jegd [serve]"),
    }
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("jegd requires Linux");
    std::process::exit(1)
}
