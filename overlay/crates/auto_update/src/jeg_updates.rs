//! Distribution settings for Jeg editor releases.

pub(super) const RELEASES_URL: &str = "https://github.com/jerlendds/jeg/releases";
// A release builder may provide a base URL for the /releases/.../asset API.
// Without a feed, Check for Updates opens the release page instead.
pub(super) const UPDATE_FEED: Option<&str> = option_env!("JEG_UPDATE_FEED");

use super::*;

pub fn feed_url(path: &str) -> Option<Url> {
    let feed = if cfg!(test) {
        Some("https://jeg.test")
    } else {
        UPDATE_FEED
    }?;
    endpoint(feed, path)
}

fn endpoint(feed: &str, path: &str) -> Option<Url> {
    let base = Url::parse(feed).ok()?;
    if base.scheme() != "https"
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return None;
    }
    Url::parse(&format!("{}{path}", base.as_str().trim_end_matches('/'))).ok()
}

pub fn mode(cx: &App) -> &'static str {
    match *AutoUpdateSetting::get_global(cx) {
        AutoUpdateSetting(false, _) => "off",
        AutoUpdateSetting(true, true) => "notify",
        AutoUpdateSetting(true, false) => "auto",
    }
}

pub fn installation(cx: &App) -> &'static str {
    if cfg!(test) {
        return "bundle";
    }
    if option_env!("ZED_UPDATE_EXPLANATION").is_some()
        || env::var_os("ZED_UPDATE_EXPLANATION").is_some()
    {
        return "package";
    }
    let Some(channel) = ReleaseChannel::try_global(cx).filter(|c| c.poll_for_updates()) else {
        return "source";
    };
    let Ok(path) = cx.app_path() else {
        return "source";
    };
    if cfg!(target_os = "macos") && path.extension() == Some(OsStr::new("app")) {
        // Never rsync over a potentially signed app.
        return "external";
    }
    if cfg!(windows)
        && path
            .parent()
            .is_some_and(|p| p.join("tools/auto_update_helper.exe").is_file())
    {
        return "bundle";
    }
    if cfg!(target_os = "linux") && linux_bundle(&path, channel.dev_name()) {
        return "bundle";
    }
    "source"
}

fn linux_bundle(path: &Path, channel: &str) -> bool {
    let name = if channel == "stable" {
        "jeg.app".into()
    } else {
        format!("jeg-{channel}.app")
    };
    path.ends_with(Path::new(&name).join("libexec/zed-editor"))
}

pub fn enabled(cx: &App) -> bool {
    feed_url("/").is_some() && matches!(installation(cx), "bundle" | "external")
}

pub fn snapshot(cx: &App) -> serde_json::Value {
    use AutoUpdateStatus::*;
    let Some(updater) = cx
        .try_global::<GlobalAutoUpdate>()
        .and_then(|g| g.0.as_ref())
    else {
        return serde_json::Value::Null;
    };
    let updater = updater.read(cx);
    let (status, version, progress) = match &updater.status {
        Idle => ("idle", None, None),
        Checking => ("checking", None, None),
        Available { version } => ("available", Some(version), None),
        Downloading { version, progress } => ("downloading", Some(version), *progress),
        Installing { version } => ("installing", Some(version), None),
        Updated { version } => ("restart", Some(version), None),
        Errored { .. } => ("error", None, None),
    };
    serde_json::json!({
        "mode": mode(cx), "installation": installation(cx),
        "feed": enabled(cx), "current": updater.current_version.to_string(),
        "status": status, "version": version.map(ToString::to_string), "progress": progress,
        "waiting": matches!(status, "available" | "restart"),
        "service": null
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_and_bundles() {
        assert!(endpoint("http://example.org", "/asset").is_none());
        assert!(endpoint("https://example.org/?q", "/asset").is_none());
        assert_eq!(
            endpoint("https://example.org/jeg/", "/asset")
                .unwrap()
                .as_str(),
            "https://example.org/jeg/asset"
        );
        assert!(linux_bundle(
            Path::new("/opt/jeg.app/libexec/zed-editor"),
            "stable"
        ));
        assert!(!linux_bundle(Path::new("/usr/bin/zed"), "stable"));
        assert!(!linux_bundle(
            Path::new("/opt/jeg.app/libexec/zed-editor"),
            "preview"
        ));
    }
}

pub fn media_url(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && !url.as_str().contains(['<', '>', '\\']))
    .then(|| url.to_string())
}
