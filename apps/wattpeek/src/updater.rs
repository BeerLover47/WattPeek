use crate::backend::DaemonBackend;
use crate::ipc::UpdateInfo;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;

const RELEASES_API_URL: &str = "https://api.github.com/repos/BeerLover47/WattPeek/releases/latest";
const RELEASES_PAGE_URL: &str = "https://github.com/BeerLover47/WattPeek/releases";
const REPO_URL_PREFIX: &str = "https://github.com/BeerLover47/WattPeek/";
const STARTUP_DELAY_SECS: u64 = 20;
const FAKE_UPDATE_STARTUP_DELAY_SECS: u64 = 1;
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
}

pub(crate) fn parse_version(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    let without_build = stripped.split('+').next()?;
    let (core, is_prerelease) = match without_build.split_once('-') {
        Some((core, suffix)) => (core, !suffix.is_empty()),
        None => (without_build, false),
    };

    let mut parts = core.split('.');
    let parse_part = |part: Option<&str>| -> Option<u64> {
        let p = part?;
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse::<u64>().ok()
    };

    let major = parse_part(parts.next())?;
    let minor = parse_part(parts.next())?;
    let patch = parse_part(parts.next())?;
    if parts.next().is_some() {
        return None;
    }

    Some((major, minor, patch, is_prerelease))
}

pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    let (Some((l_maj, l_min, l_pat, l_pre)), Some((c_maj, c_min, c_pat, c_pre))) =
        (parse_version(latest), parse_version(current))
    else {
        return false;
    };

    (l_maj, l_min, l_pat, !l_pre) > (c_maj, c_min, c_pat, !c_pre)
}

fn fake_update_override() -> Option<String> {
    std::env::var("WATTPEEK_FAKE_UPDATE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn sanitize_release_url(url: &str) -> String {
    if url.starts_with(REPO_URL_PREFIX) {
        url.to_string()
    } else {
        RELEASES_PAGE_URL.to_string()
    }
}

fn fetch_latest() -> Result<(String, String), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();

    let resp = agent
        .get(RELEASES_API_URL)
        .set(
            "User-Agent",
            concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
        )
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| format!("HTTP request failed: {err}"))?;

    let release: GithubRelease = resp
        .into_json()
        .map_err(|err| format!("Failed to parse release JSON: {err}"))?;

    Ok((release.tag_name, sanitize_release_url(&release.html_url)))
}

pub fn spawn_update_checker(backend: Arc<DaemonBackend>) {
    tokio::spawn(async move {
        let initial_delay = if fake_update_override().is_some() {
            Duration::from_secs(FAKE_UPDATE_STARTUP_DELAY_SECS)
        } else {
            Duration::from_secs(STARTUP_DELAY_SECS)
        };
        tokio::time::sleep(initial_delay).await;

        let current_version = env!("CARGO_PKG_VERSION");

        loop {
            if backend.config_snapshot().check_updates {
                let fetched = if let Some(fake_tag) = fake_update_override() {
                    Ok((fake_tag, RELEASES_PAGE_URL.to_string()))
                } else {
                    match tokio::task::spawn_blocking(fetch_latest).await {
                        Ok(res) => res,
                        Err(err) => Err(format!("Update check task failed: {err}")),
                    }
                };

                match fetched {
                    Ok((tag, url)) => {
                        if is_newer(&tag, current_version) {
                            tracing::debug!(
                                "Update available: latest={} current={}",
                                tag,
                                current_version
                            );
                            backend.set_update(Some(UpdateInfo { version: tag, url }));
                        } else {
                            tracing::debug!(
                                "No newer update: latest={} current={}",
                                tag,
                                current_version
                            );
                        }
                    }
                    Err(err) => {
                        tracing::debug!("Update check skipped/failed: {err}");
                    }
                }
            } else if backend.snapshot().update.is_some() {
                backend.set_update(None);
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(CHECK_INTERVAL_SECS)) => {}
                _ = backend.wait_update_wake() => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{is_newer, parse_version, sanitize_release_url, RELEASES_PAGE_URL};

    #[test]
    fn sanitize_release_url_validates_repo_prefix() {
        let valid = "https://github.com/BeerLover47/WattPeek/releases/tag/v0.3.0";
        assert_eq!(sanitize_release_url(valid), valid);
        assert_eq!(
            sanitize_release_url("https://evil.example/WattPeek/releases/tag/v0.3.0"),
            RELEASES_PAGE_URL
        );
        assert_eq!(
            sanitize_release_url("http://github.com/BeerLover47/WattPeek/releases"),
            RELEASES_PAGE_URL
        );
        assert_eq!(sanitize_release_url(""), RELEASES_PAGE_URL);
    }

    #[test]
    fn parse_version_handles_valid_and_invalid_inputs() {
        assert_eq!(parse_version("0.2.0"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("V1.0.0"), Some((1, 0, 0, false)));
        assert_eq!(parse_version(" V1.2.3 "), Some((1, 2, 3, false)));
        assert_eq!(parse_version("v0.2.0-beta.1"), Some((0, 2, 0, true)));
        assert_eq!(parse_version("0.2.0+build.42"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("v0.2.0-rc1+abc"), Some((0, 2, 0, true)));
        assert_eq!(parse_version("0.2.0-"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("0.2"), None);
        assert_eq!(parse_version("1"), None);
        assert_eq!(parse_version("0.2.0.1"), None);
        assert_eq!(parse_version("0.2."), None);
        assert_eq!(parse_version("0.a.0"), None);
        assert_eq!(parse_version("-1.0.0"), None);
        assert_eq!(parse_version("v"), None);
        assert_eq!(parse_version("garbage"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn is_newer_compares_semver_and_prereleases() {
        // Major / minor / patch bumps.
        assert!(is_newer("V1.0.0", "0.9.9"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("0.2.1", "0.2.0"));
        assert!(!is_newer("0.9.9", "V1.0.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.1"));

        // Release vs prerelease and equal versions.
        assert!(is_newer("v0.2.0", "0.2.0-beta"));
        assert!(!is_newer("v0.2.0-beta", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.2.0-beta", "0.2.0-beta"));
        assert!(!is_newer("0.2.0-rc1", "0.2.0-beta"));
        assert!(is_newer("0.2.1-alpha", "0.2.0"));

        // Build metadata does not alter precedence.
        assert!(!is_newer("0.2.0+build.2", "0.2.0+build.1"));
        assert!(is_newer("0.2.1+build.1", "0.2.0+build.99"));
        assert!(is_newer("V1.0.0+exp.sha", "1.0.0-rc.1+exp.sha"));

        // Invalid inputs always return false.
        assert!(!is_newer("garbage", "0.2.0"));
        assert!(!is_newer("v0.2.0", "garbage"));
        assert!(!is_newer("0.2", "0.1.9"));
        assert!(!is_newer("0.2.0", "0.1"));
        assert!(!is_newer("", "0.2.0"));
    }
}
