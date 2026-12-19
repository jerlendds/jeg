use super::catalog::{self, Definition, Permission};
use futures::AsyncReadExt;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

const LIMIT: usize = 16384;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Profile {
    Process {
        executable: PathBuf,
        args: Vec<String>,
        cwd: Option<PathBuf>,
    },
    Get {
        url: String,
        address: Ipv4Addr,
    },
}

pub(super) fn lookup(def: &Definition, name: &str) -> Option<Profile> {
    lookup_at(paths::config_dir(), def, name)
}

fn lookup_at(root: &Path, def: &Definition, name: &str) -> Option<Profile> {
    if !def.allows(Permission::Effects) || !def.still_authorized(root) {
        return None;
    }
    let raw = catalog::read_file(&root.join("ui-mod-effects.json"), 65536).ok()?;
    let mut profiles: BTreeMap<String, BTreeMap<String, Profile>> =
        serde_json::from_str(&raw).ok()?;
    profiles.get_mut(&def.id)?.remove(name)
}

pub(super) fn failure(code: &str) -> Value {
    json!({"error":code})
}
struct Slot;
impl Drop for Slot {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

pub(super) async fn run(profile: Profile) -> Value {
    if ACTIVE
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            (n < 4).then_some(n + 1)
        })
        .is_err()
    {
        return failure("busy");
    }
    let _slot = Slot;
    smol::future::race(
        async { execute(profile).await.unwrap_or_else(failure) },
        async {
            smol::Timer::after(Duration::from_secs(5)).await;
            failure("timeout")
        },
    )
    .await
}

type Outcome = Result<Value, &'static str>;

async fn execute(profile: Profile) -> Outcome {
    match profile {
        Profile::Process {
            executable,
            args,
            cwd,
        } => {
            let parent = executable.parent().ok_or("denied")?;
            let dir = cwd.as_deref().unwrap_or(parent);
            if !local(&executable)
                || !local(dir)
                || (cfg!(windows)
                    && !executable
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")))
            {
                return Err("denied");
            }
            let mut child = smol::process::Command::new(&executable)
                .args(args)
                .env_clear()
                .current_dir(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .map_err(|_| "start")?;
            let mut bytes = Vec::new();
            child
                .stdout
                .take()
                .ok_or("start")?
                .take((LIMIT + 1) as u64)
                .read_to_end(&mut bytes)
                .await
                .map_err(|_| "start")?;
            if bytes.len() > LIMIT {
                return Err("limit");
            }
            let status = child.status().await.map_err(|_| "start")?;
            Ok(
                json!({"kind":"process","exitCode":status.code(),"stdout":String::from_utf8_lossy(&bytes)}),
            )
        }
        Profile::Get { url, address } => {
            let url = reqwest::Url::parse(&url).map_err(|_| "denied")?;
            let domain = url.domain().ok_or("denied")?;
            if url.scheme() != "https"
                || !url.username().is_empty()
                || url.password().is_some()
                || url.fragment().is_some()
                || !public(address)
            {
                return Err("denied");
            }
            let client = reqwest::Client::builder()
                .no_proxy()
                .redirect_policy(reqwest::redirect::Policy::none())
                .resolve(domain, (address, 443).into())
                .build()
                .map_err(|_| "start")?;
            get(client, url).await
        }
    }
}

fn local(path: &Path) -> bool {
    path.is_absolute()
        && (!cfg!(windows)
            || matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_))))
}

fn public(ip: Ipv4Addr) -> bool {
    !ip.is_private()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !matches!(
            ip.octets(),
            [0 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [192, 0, 0, _]
                | [192, 88, 99, _]
                | [198, 18..=19, ..]
        )
}

async fn get(client: reqwest::Client, url: reqwest::Url) -> Outcome {
    let mut response = client.get(url).send().await.map_err(|_| "unreachable")?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "unreachable")? {
        if bytes.len() + chunk.len() > LIMIT {
            return Err("limit");
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(
        json!({"kind":"get","status":response.status().as_u16(),"body":String::from_utf8_lossy(&bytes)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_operations_require_both_current_grants() -> anyhow::Result<()> {
        use std::fs;
        let config = tempfile::tempdir()?;
        let root = config.path();
        let dir = root.join("mods/panel");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("main.js"), "export default class {}")?;
        fs::write(
            dir.join("mod.json"),
            r#"{"name":"Panel","permissions":["effects.run"]}"#,
        )?;
        let grants = root.join(catalog::GRANTS_FILE);
        fs::write(&grants, r#"{"panel":["effects.run"]}"#)?;
        let def = catalog::Catalog::read(root).mods["panel"].clone();
        let profile = root.join("ui-mod-effects.json");
        let allow =
            r#"{"panel":{"clock":{"kind":"process","executable":"/bin/date","args":["-u"]}}}"#;
        assert!(lookup_at(root, &def, "clock").is_none());
        fs::write(&profile, allow)?;
        assert!(lookup_at(root, &def, "clock").is_some());
        assert!(lookup_at(root, &def, "other").is_none());
        fs::write(&profile, "{}")?;
        assert!(lookup_at(root, &def, "clock").is_none());
        fs::write(&profile, allow)?;
        fs::write(grants, "{}")?;
        assert!(lookup_at(root, &def, "clock").is_none());
        Ok(())
    }

    #[test]
    fn rejects_unregistered_routes_and_private_destinations() {
        for ip in [
            "127.0.0.1",
            "169.254.169.254",
            "192.168.1.1",
            "10.0.0.1",
            "100.64.0.1",
            "224.0.0.1",
        ] {
            assert!(!public(ip.parse().unwrap()));
        }
        assert!(
            serde_json::from_value::<Profile>(
                json!({"kind":"process","args":[],"executable":"/bin/echo","machine":"remote"})
            )
            .is_err()
        );
        for url in [
            "http://example.org",
            "https://user@example.org",
            "https://127.0.0.1",
        ] {
            assert_eq!(
                smol::block_on(execute(Profile::Get {
                    url: url.into(),
                    address: Ipv4Addr::new(1, 1, 1, 1)
                })),
                Err("denied")
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn process_has_literal_arguments_empty_environment_and_bounded_output() {
        let invoke = |path: &str, args: &[&str]| {
            smol::block_on(run(Profile::Process {
                executable: path.into(),
                args: args.iter().map(|s| s.to_string()).collect(),
                cwd: None,
            }))
        };
        assert_eq!(invoke("/bin/echo", &["$HOME"])["stdout"], "$HOME\n");
        assert_eq!(invoke("/usr/bin/env", &[])["stdout"], "");
        assert_eq!(invoke("/usr/bin/yes", &[]), failure("limit"));
        assert_eq!(invoke("echo", &[]), failure("denied"));
        assert_eq!(invoke("/no/such/executable", &[]), failure("start"));
        assert_eq!(invoke("/bin/sleep", &["10"]), failure("timeout"));
    }
}

#[cfg(test)]
mod http_test;
