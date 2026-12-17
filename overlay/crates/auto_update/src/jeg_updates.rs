//! Distribution settings for Jeg editor releases.

pub(super) const RELEASES_URL: &str = "https://github.com/jerlendds/jeg/releases";
// A release builder may provide a base URL for the /releases/.../asset API.
// Without a feed, Check for Updates opens the release page instead.
pub(super) const UPDATE_FEED: Option<&str> = option_env!("JEG_UPDATE_FEED");
