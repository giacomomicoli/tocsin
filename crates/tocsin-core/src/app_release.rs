//! Whether a newer Tocsin is out: the "Check for Tocsin updates" button.
//!
//! A check, never an update. Tocsin's releases are not signed, and the
//! checksum file sits on the same release as the zip, so whoever could
//! replace one could replace the other: an updater would push a bad exe to
//! every install by itself. Downloading and replacing the program stays
//! with the user. The check runs only when the user asks (no timer, no
//! start-up check): every request tells GitHub that this address runs
//! Tocsin.
//!
//! Only the version number of the answer is used, and only once it has
//! passed [`plain_version`]. The release page the user is sent to is built
//! here from that number ([`release_page`]), never taken from the answer.

use crate::http::Http;
use crate::sources::{github, Credentials, SourceError};
use crate::version::Version;

/// The repository Tocsin is released from.
pub const OWNER: &str = "giacomomicoli";
/// See [`OWNER`].
pub const REPO: &str = "tocsin";

/// The longest version text shown (`65535.65535.65535` is 17).
const MAX_VERSION_LEN: usize = 24;

/// How the newest release compares with the running program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// A newer release is out: its version, checked by [`plain_version`].
    Newer(String),
    /// The running program is the newest release.
    Same,
    /// The running program is newer than any release (a build from source).
    Older(String),
    /// One of the two versions is not a plain `1.2.3`: nothing is claimed.
    Unparsable,
}

/// Ask GitHub for the newest stable release and compare it with `running`
/// (the GUI passes `env!("CARGO_PKG_VERSION")`). One request, uncached.
pub async fn check(http: &Http, creds: &Credentials, running: &str) -> Result<Verdict, SourceError> {
    let newest = github::newest_version(http, creds, OWNER, REPO).await?;
    Ok(decide(newest.as_str(), running))
}

/// Compare the newest release's version with the running one. Either one
/// that is not a plain version gives [`Verdict::Unparsable`]: the answer
/// comes from the network and is shown to the user, so it is never shown
/// unchecked, and a lenient parse of junk would claim an update that is not.
pub fn decide(newest: &str, running: &str) -> Verdict {
    let (Some(newest), Some(running)) = (plain_version(newest), plain_version(running)) else {
        return Verdict::Unparsable;
    };
    match Version::parse(newest).cmp(&Version::parse(running)) {
        std::cmp::Ordering::Greater => Verdict::Newer(newest.to_string()),
        std::cmp::Ordering::Equal => Verdict::Same,
        std::cmp::Ordering::Less => Verdict::Older(newest.to_string()),
    }
}

/// `text` when it is a plain release version: two to four dot-separated
/// numbers of at most five digits each, optionally after a `v`, nothing
/// else. Tocsin's tags are `v0.4.4`. The `v` is dropped.
pub fn plain_version(text: &str) -> Option<&str> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let mut parts = text.split('.');
    let count = parts.clone().count();
    let numeric = parts.all(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    (text.len() <= MAX_VERSION_LEN && (2..=4).contains(&count) && numeric).then_some(text)
}

/// The page of release `version` on GitHub, built from a fixed prefix and a
/// version that passed [`plain_version`]; the releases list for anything
/// else. Release tags are `v` + version (`release.yml` runs on `v*`).
pub fn release_page(version: &str) -> String {
    let base = format!("https://github.com/{OWNER}/{REPO}/releases");
    match plain_version(version) {
        Some(v) => format!("{base}/tag/v{v}"),
        None => format!("{base}/latest"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_release_is_reported_with_its_version() {
        assert_eq!(decide("0.5.0", "0.4.4"), Verdict::Newer("0.5.0".into()));
        assert_eq!(decide("v0.4.10", "0.4.9"), Verdict::Newer("0.4.10".into()));
        assert_eq!(decide("1.0", "0.9.9"), Verdict::Newer("1.0".into()));
    }

    #[test]
    fn same_and_older_are_told_apart() {
        assert_eq!(decide("0.4.4", "0.4.4"), Verdict::Same);
        assert_eq!(decide("v0.4.4", "0.4.4"), Verdict::Same);
        assert_eq!(decide("0.4", "0.4.0"), Verdict::Same);
        assert_eq!(decide("0.4.3", "0.4.4"), Verdict::Older("0.4.3".into()));
    }

    #[test]
    fn anything_but_a_plain_version_claims_nothing() {
        for junk in [
            "",
            "v",
            "1",
            "0.5.0-rc1",
            "0.5.0 <b>now</b>",
            "0.5.0/../../evil",
            "0.5.0?x=1",
            "1.2.3.4.5",
            "123456.0",
            "0..5",
            ".0.5",
            "0.5.",
            "１.２",
        ] {
            assert_eq!(decide(junk, "0.4.4"), Verdict::Unparsable, "{junk:?}");
            assert_eq!(decide("0.5.0", junk), Verdict::Unparsable, "running {junk:?}");
        }
    }

    #[test]
    fn the_release_page_is_built_never_taken() {
        assert_eq!(
            release_page("0.5.0"),
            "https://github.com/giacomomicoli/tocsin/releases/tag/v0.5.0"
        );
        assert_eq!(
            release_page("0.5.0/../../evil"),
            "https://github.com/giacomomicoli/tocsin/releases/latest"
        );
        // What the browser path accepts, unchanged.
        let page = release_page("0.5.0");
        assert_eq!(crate::http::browser_url(&page).as_deref(), Some(page.as_str()));
    }

    #[test]
    fn the_running_version_is_plain() {
        assert!(plain_version(env!("CARGO_PKG_VERSION")).is_some());
    }
}
