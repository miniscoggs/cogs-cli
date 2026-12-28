//! Finds the newest release of the engine, in GitHub's list of its repository's releases, and of
//! `cogs` itself, in the files of its newest release.

use std::env;

use serde::Deserialize;

use crate::download;
use crate::error::{Error, Result};
use crate::host::Host;
use crate::output::Output;
use crate::version::Version;

/// Holds the address of the list of the engine's releases, in the shape GitHub gives it.
const ENGINE_URL_VARIABLE: &str = "COGS_ENGINE_RELEASES_URL";
const ENGINE_URL: &str =
    "https://api.github.com/repos/miniscoggs/cogs-engine/releases?per_page=100";
const GITHUB_API: &str = "https://api.github.com/";

/// Holds the address of the releases of `cogs`, which `install.sh` and `install.ps1` read too.
/// Under it are `latest/download/SHA256SUMS` and `download/v<version>/<archive>`.
const COGS_URL_VARIABLE: &str = "COGS_CLI_RELEASES_URL";
const COGS_URL: &str = "https://github.com/miniscoggs/cogs-cli/releases";

/// The archive of `cogs` for one host.
#[derive(Debug, PartialEq, Eq)]
pub struct CogsArchive {
    pub version: Version,
    pub file_name: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// The newest version of the engine.
pub fn newest_engine(output: Output) -> Result<Version> {
    let url = address(ENGINE_URL_VARIABLE, ENGINE_URL);
    let list = download::read_text(&url, output)
        .map_err(|failure| explain(&url, failure.status, failure.reason));
    list.and_then(|text| newest(&text)).map_err(|reason| {
        Error::Failed(format!(
            "cannot find out which engine version is the newest. {url}: {reason}. To choose one \
             yourself, add `--engine` and the version"
        ))
    })
}

/// Adds to `reason` what a refusal by GitHub most likely means.
fn explain(url: &str, status: Option<u16>, reason: String) -> String {
    if url.starts_with(GITHUB_API) && matches!(status, Some(403 | 429)) {
        format!(
            "{reason}, probably because GitHub answers only so many requests an hour from one \
             internet address, which `--engine X.Y.Z` avoids"
        )
    } else {
        reason
    }
}

/// The newest `cogs` for `host`.
pub fn newest_cogs(host: Host, output: Output) -> Result<CogsArchive> {
    let base = address(COGS_URL_VARIABLE, COGS_URL);
    let base = base.trim_end_matches('/');
    let url = format!("{base}/latest/download/SHA256SUMS");
    let sums = download::read_text(&url, output).map_err(|failure| failure.reason);
    sums.and_then(|sums| find_archive(&sums, host, base))
        .map_err(|reason| {
            Error::Failed(format!(
                "cannot find out which version of cogs is the newest. {url}: {reason}"
            ))
        })
}

/// Finds `host` in `sums`, whose lines are eg `<SHA-256>  cogs-0.1.0-linux-x64.tar.gz`.
fn find_archive(sums: &str, host: Host, base: &str) -> std::result::Result<CogsArchive, String> {
    let extension = if host == Host::WindowsX64 {
        "zip"
    } else {
        "tar.gz"
    };
    let ending = format!("-{}.{extension}", host.release_name());
    sums.lines()
        .find_map(|line| {
            let (sha256, file_name) = line.split_once("  ")?;
            let version = file_name.strip_prefix("cogs-")?.strip_suffix(&ending)?;
            Some(CogsArchive {
                version: version.parse().ok()?,
                file_name: file_name.to_string(),
                url: format!("{base}/download/v{version}/{file_name}"),
                sha256: sha256.to_string(),
            })
        })
        .ok_or_else(|| format!("lists no cogs for {host}"))
}

fn address(variable: &str, default: &str) -> String {
    env::var(variable)
        .ok()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// The highest version in `list`. GitHub's own "latest" is not used, as it may be a release of
/// something else: the engine's repository also releases libraries that it is built with.
fn newest(list: &str) -> std::result::Result<Version, String> {
    let releases: Vec<Release> = serde_json::from_str(list)
        .map_err(|cause| format!("is not a list of releases: {cause}"))?;
    releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| release.tag_name.strip_prefix('v')?.parse().ok())
        .max()
        .ok_or_else(|| "no version has been released yet".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highest_version_is_the_newest() {
        let list = r#"[
            {"tag_name": "dawn-chromium-8158"},
            {"tag_name": "v0.9.1", "name": "a fix for an old one"},
            {"tag_name": "v0.10.0", "draft": false, "prerelease": false},
            {"tag_name": "v0.11.0", "prerelease": true},
            {"tag_name": "v0.12.0", "draft": true}
        ]"#;
        assert_eq!(newest(list).unwrap().to_string(), "0.10.0");
    }

    #[test]
    fn only_a_refusal_by_github_is_put_down_to_its_limit() {
        let explained = |url, status| explain(url, status, "refused".to_string());
        for status in [403, 429] {
            let reason = explained(ENGINE_URL, Some(status));
            assert!(reason.starts_with("refused, probably because GitHub "));
            let elsewhere = explained("https://example.com/releases", Some(status));
            assert_eq!(elsewhere, "refused");
        }
        for status in [None, Some(404), Some(500)] {
            assert_eq!(explained(ENGINE_URL, status), "refused");
        }
    }

    #[test]
    fn the_archive_for_a_host_is_found_by_its_name() {
        let sums = "aa11  cogs-0.2.0-linux-x64.tar.gz\n\
                    bb22  cogs-0.2.0-macos-universal.tar.gz\n\
                    cc33  cogs-0.2.0-windows-x64.zip\n";
        let base = "https://example.com/releases";
        for (host, sha256, name) in [
            (Host::LinuxX64, "aa11", "cogs-0.2.0-linux-x64.tar.gz"),
            (
                Host::MacosArm64,
                "bb22",
                "cogs-0.2.0-macos-universal.tar.gz",
            ),
            (Host::MacosX64, "bb22", "cogs-0.2.0-macos-universal.tar.gz"),
            (Host::WindowsX64, "cc33", "cogs-0.2.0-windows-x64.zip"),
        ] {
            let archive = find_archive(sums, host, base).unwrap();
            assert_eq!(archive.version.to_string(), "0.2.0");
            assert_eq!(archive.sha256, sha256);
            assert_eq!(archive.url, format!("{base}/download/v0.2.0/{name}"));
        }
        for sums in ["", "<html>", "aa11  cogs-new-linux-x64.tar.gz"] {
            assert_eq!(
                find_archive(sums, Host::LinuxX64, base).unwrap_err(),
                "lists no cogs for linux-x64"
            );
        }
    }

    #[test]
    fn a_list_with_no_version_says_so() {
        for list in ["[]", r#"[{"tag_name": "dawn-chromium-8158"}]"#] {
            assert_eq!(
                newest(list).unwrap_err(),
                "no version has been released yet"
            );
        }
        let reason = newest("<html>").unwrap_err();
        assert!(
            reason.starts_with("is not a list of releases: "),
            "{reason}"
        );
    }
}
