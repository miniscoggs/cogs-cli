//! Finds the newest released version of something in GitHub's list of a repository's releases.

use std::env;

use serde::Deserialize;

use crate::download;
use crate::error::{Error, Result};
use crate::output::Output;
use crate::version::Version;

/// Holds the address of the list of the engine's releases, in the shape GitHub gives it.
const ENGINE_URL_VARIABLE: &str = "COGS_ENGINE_RELEASES_URL";
const ENGINE_URL: &str =
    "https://api.github.com/repos/miniscoggs/cogs-engine/releases?per_page=100";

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
    let url = env::var(ENGINE_URL_VARIABLE)
        .ok()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| ENGINE_URL.to_string());
    let list = download::read_text(&url, output);
    list.and_then(|text| newest(&text)).map_err(|reason| {
        Error::Failed(format!(
            "cannot find out which engine version is the newest. {url}: {reason}. To choose one \
             yourself, add `--engine` and the version"
        ))
    })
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
