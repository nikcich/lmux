//! "A new version is available" check. Asks GitHub for the latest published release and, if it is newer than
//! this build, reports its tag and page so the UI can link to it. Nothing is downloaded or installed.

use std::process::{Command, Stdio};

const LATEST_URL: &str = "https://api.github.com/repos/nikcich/lmux/releases/latest";

/// The version of this build. CI rewrites `Cargo.toml` from the release branch name before building.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub tag: String,
    pub url: String,
}

/// Parses `v1.2.3` / `1.2.3` (ignoring any `-rc1` or `+build` suffix) into comparable numbers.
fn parse(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    let patch = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse(latest), parse(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Picks the release out of GitHub's `releases/latest` JSON. Drafts and pre-releases are never offered, and the
/// link must point at github.com so a bad response can't make the app open an arbitrary address.
fn release_from_json(body: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    if v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = v["tag_name"].as_str()?.to_string();
    let url = v["html_url"].as_str()?.to_string();
    if !url.starts_with("https://github.com/") {
        return None;
    }
    Some(Release { tag, url })
}

/// Blocking: fetches the latest release with `curl` (present on macOS and practically every Linux install, and
/// it avoids bundling a TLS stack just for this). Returns `None` on any failure; a missing update check should
/// never bother anyone.
fn fetch_latest() -> Option<Release> {
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "10", "-H", "Accept: application/vnd.github+json", "-A"])
        .arg(format!("lmux/{CURRENT}"))
        .arg(LATEST_URL)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    release_from_json(&String::from_utf8_lossy(&out.stdout))
}

/// Opens the release page. GIO's launcher needs a session bus and a registered browser handler; when it fails
/// (minimal desktops, no bus) fall back to the platform opener so the button always goes somewhere.
pub fn open(url: &str) {
    if gtk4::gio::AppInfo::launch_default_for_uri(url, None::<&gtk4::gio::AppLaunchContext>).is_ok() {
        return;
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = Command::new(opener).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Blocking: the newest release if it is newer than this build.
pub fn check() -> Option<Release> {
    fetch_latest().filter(|r| is_newer(&r.tag, CURRENT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v0.3.1", "0.3.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(!is_newer("v0.3.0", "0.3.0"));
        assert!(!is_newer("v0.2.9", "0.3.0"));
        assert!(!is_newer("garbage", "0.3.0"));
        assert!(!is_newer("v0.3.1", "garbage"));
        assert!(is_newer("v0.3.1-rc1", "0.3.0"));
    }

    #[test]
    fn reads_release_json() {
        let ok = r#"{"tag_name":"v0.3.1","html_url":"https://github.com/nikcich/lmux/releases/tag/v0.3.1","draft":false,"prerelease":false}"#;
        assert_eq!(
            release_from_json(ok),
            Some(Release { tag: "v0.3.1".into(), url: "https://github.com/nikcich/lmux/releases/tag/v0.3.1".into() })
        );
        assert_eq!(release_from_json(&ok.replace("\"prerelease\":false", "\"prerelease\":true")), None);
        assert_eq!(release_from_json(&ok.replace("\"draft\":false", "\"draft\":true")), None);
        assert_eq!(release_from_json(&ok.replace("https://github.com/", "https://evil.example/")), None);
        assert_eq!(release_from_json("not json"), None);
        assert_eq!(release_from_json(r#"{"message":"Not Found"}"#), None);
    }
}
