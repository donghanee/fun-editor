// Modified for Funiz Editor. Original Fulgur license and notices apply.
use anyhow::{Context, ensure};
use semver::Version;

const RELEASES: &str = "https://github.com/donghanee/fun-editor/releases";
const RELEASE_PREFIX: &str = "https://github.com/donghanee/fun-editor/releases/tag/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckTrigger {
    Automatic,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateChannel {
    GitHub,
    MacAppStore,
    MicrosoftStore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub channel: UpdateChannel,
}

#[cfg(target_os = "windows")]
#[allow(
    unsafe_code,
    reason = "Win32 exposes the package identity size probe through a raw pointer"
)]
fn installation_channel() -> anyhow::Result<UpdateChannel> {
    use windows::Win32::{
        Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER},
        Storage::Packaging::Appx::GetCurrentPackageFullName,
    };
    // MSIX and NSIS use the same executable. Probe the running process, not its path.
    let mut length = 0;
    // SAFETY: the size is writable and starts at zero. No output buffer is supplied.
    match unsafe { GetCurrentPackageFullName(&raw mut length, None) } {
        APPMODEL_ERROR_NO_PACKAGE => Ok(UpdateChannel::GitHub),
        ERROR_INSUFFICIENT_BUFFER => Ok(UpdateChannel::MicrosoftStore),
        error => anyhow::bail!("Could not identify Windows installation ({})", error.0),
    }
}

#[cfg(not(target_os = "windows"))]
const fn installation_channel() -> UpdateChannel {
    if cfg!(all(target_os = "macos", feature = "mac-app-store")) {
        UpdateChannel::MacAppStore
    } else {
        UpdateChannel::GitHub
    }
}

fn parse_version(value: &str) -> anyhow::Result<Version> {
    Ok(Version::parse(value.strip_prefix('v').unwrap_or(value))?)
}

fn release_version(location: &str) -> anyhow::Result<Version> {
    let tag = location
        .strip_prefix(RELEASE_PREFIX)
        .and_then(|tag| tag.strip_prefix('v'))
        .context("Unexpected release location")?;
    Ok(Version::parse(tag.strip_suffix('/').unwrap_or(tag))?)
}

fn update_from_location(
    current: &str,
    location: &str,
    channel: UpdateChannel,
) -> anyhow::Result<Option<UpdateInfo>> {
    let latest = release_version(location)?;
    let installed = parse_version(current)?;
    if !latest.pre.is_empty()
        || !latest.build.is_empty()
        || !latest.cmp_precedence(&installed).is_gt()
    {
        return Ok(None);
    }
    Ok(Some(UpdateInfo {
        latest_version: latest.to_string(),
        channel,
    }))
}

/// Ask GitHub for its latest stable tag without API credentials or release assets.
/// The caller runs this blocking request on a background executor.
///
/// # Errors
/// Returns an error for network failures, unknown packages or unexpected release metadata.
pub fn check_for_updates(current_version: &str) -> anyhow::Result<Option<UpdateInfo>> {
    #[cfg(target_os = "windows")]
    let channel = installation_channel()?;
    #[cfg(not(target_os = "windows"))]
    let channel = installation_channel();
    let agent = super::http_agent::update_agent();
    let response = agent
        .head(format!("{RELEASES}/latest"))
        .header("User-Agent", "Fun-Editor")
        .call()?;
    ensure!(
        response.status().is_redirection(),
        "No GitHub release redirect"
    );
    let location = response
        .headers()
        .get("Location")
        .context("Missing release location")?
        .to_str()?;
    update_from_location(current_version, location, channel)
}

fn github_url(version: &str, os: &str, arch: &str) -> String {
    let suffix = match (os, arch) {
        ("macos", "aarch64") => "macos-arm64.dmg",
        ("windows", "x86_64") => "windows-x64-setup.exe",
        _ => return format!("{RELEASE_PREFIX}v{version}"),
    };
    format!("{RELEASES}/download/v{version}/Fun-Editor-{version}-{suffix}")
}

impl UpdateInfo {
    /// Construct links locally. Never pass a server-supplied URL to the OS.
    pub(crate) fn links(&self) -> anyhow::Result<(String, String)> {
        let version = Version::parse(&self.latest_version)?;
        ensure!(
            version.pre.is_empty() && version.build.is_empty(),
            "Expected a stable release"
        );
        Ok(match self.channel {
            UpdateChannel::GitHub => (
                github_url(
                    &self.latest_version,
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                ),
                format!("{RELEASE_PREFIX}v{version}"),
            ),
            UpdateChannel::MacAppStore => (
                "macappstores://apps.apple.com/app/id6842496919".into(),
                "https://apps.apple.com/app/id6842496919".into(),
            ),
            UpdateChannel::MicrosoftStore => (
                "ms-windows-store://pdp/?ProductId=9P9NVZL3VNFC".into(),
                "https://apps.microsoft.com/detail/9P9NVZL3VNFC".into(),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_valid_release_page_url(url: &str) -> bool {
        release_version(url).is_ok()
    }

    #[test]
    fn stable_version_comparison_handles_equal_older_and_prerelease_versions() {
        for (installed, tag, available) in [
            ("0.4.0", "v0.4.0", false),
            ("0.5.0", "v0.4.0", false),
            ("0.4.0-beta.1", "v0.4.0", true),
            ("0.4.0+local", "v0.4.0", false),
            ("0.4.0", "v0.4.1-rc.1", false),
            ("0.4.0", "v0.4.1+nightly", false),
            ("0.9.0", "v0.10.0", true),
        ] {
            let result = update_from_location(
                installed,
                &format!("{RELEASE_PREFIX}{tag}"),
                UpdateChannel::GitHub,
            )
            .unwrap();
            assert_eq!(result.is_some(), available, "{installed} vs {tag}");
        }
    }

    #[test]
    fn only_exact_release_tags_are_accepted() {
        for url in [
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2.3?redirect=evil",
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2.3#fragment",
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2.3//",
            "https://github.com:80/donghanee/fun-editor/releases/tag/v1.2.3",
            "https://user@github.com/donghanee/fun-editor/releases/tag/v1.2.3",
        ] {
            assert!(release_version(url).is_err());
        }
    }

    #[test]
    fn direct_downloads_are_pinned_to_the_checked_release_and_cpu() {
        let root =
            "https://github.com/donghanee/fun-editor/releases/download/v0.5.1/Fun-Editor-0.5.1";
        assert_eq!(
            github_url("0.5.1", "macos", "aarch64"),
            format!("{root}-macos-arm64.dmg")
        );
        assert_eq!(
            github_url("0.5.1", "windows", "x86_64"),
            format!("{root}-windows-x64-setup.exe")
        );
        assert_eq!(
            github_url("0.5.1", "linux", "x86_64"),
            format!("{RELEASE_PREFIX}v0.5.1")
        );
        assert_eq!(
            github_url("0.5.1", "macos", "x86_64"),
            format!("{RELEASE_PREFIX}v0.5.1")
        );
    }

    #[test]
    fn store_destinations_never_point_to_installers() {
        for (channel, scheme, product) in [
            (UpdateChannel::MacAppStore, "macappstores://", "6842496919"),
            (
                UpdateChannel::MicrosoftStore,
                "ms-windows-store://",
                "9P9NVZL3VNFC",
            ),
        ] {
            let update = update_from_location("0.4.0", &format!("{RELEASE_PREFIX}v0.5.1"), channel)
                .unwrap()
                .unwrap();
            assert_eq!(update.latest_version, "0.5.1");
            let (primary, fallback) = update.links().unwrap();
            assert!(primary.starts_with(scheme) && primary.contains(product));
            assert!(fallback.starts_with("https://apps.") && fallback.contains(product));
        }
    }

    #[test]
    #[ignore = "explicit live check of the public GitHub release redirect"]
    fn live_public_release() {
        let update = check_for_updates("0.0.0").unwrap().unwrap();
        println!("Found {} via {:?}", update.latest_version, update.channel);
        assert!(check_for_updates(&update.latest_version).unwrap().is_none());
    }

    #[test]
    fn test_parse_version_with_v_prefix() {
        let result = parse_version("v1.2.3");
        assert!(result.is_ok());
        let version = result.unwrap();
        assert_eq!(version.major, 1);
        assert_eq!(version.minor, 2);
        assert_eq!(version.patch, 3);
    }

    #[test]
    fn test_parse_version_without_v_prefix() {
        let result = parse_version("1.2.3");
        assert!(result.is_ok());
        let version = result.unwrap();
        assert_eq!(version.major, 1);
        assert_eq!(version.minor, 2);
        assert_eq!(version.patch, 3);
    }

    #[test]
    fn test_parse_version_with_prelease() {
        let result = parse_version("v1.2.3-alpha.1");
        assert!(result.is_ok());
        let version = result.unwrap();
        assert_eq!(version.major, 1);
        assert_eq!(version.minor, 2);
        assert_eq!(version.patch, 3);
    }

    #[test]
    fn test_parse_version_with_build_metadata() {
        let result = parse_version("v1.2.3+20240101");
        assert!(result.is_ok());
        let version = result.unwrap();
        assert_eq!(version.major, 1);
        assert_eq!(version.minor, 2);
        assert_eq!(version.patch, 3);
    }

    #[test]
    fn test_parse_version_invalid_format() {
        let result = parse_version("not-a-version");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_version_empty_string() {
        let result = parse_version("");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_version_multiple_v_prefixes() {
        assert!(parse_version("vv1.2.3").is_err());
    }

    #[test]
    fn test_validate_release_page_url_canonical() {
        assert!(is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/v0.6.0"
        ));
    }

    #[test]
    fn test_validate_release_page_url_canonical_with_prerelease_tag() {
        assert!(is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2.3-rc.1"
        ));
    }

    #[test]
    fn test_validate_release_page_url_canonical_with_nightly_tag() {
        assert!(is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2.3-nightly"
        ));
    }

    #[test]
    fn test_validate_release_page_url_canonical_with_trailing_slash() {
        assert!(is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2.3/"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_non_semver_tag() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/vEVIL"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_tag_missing_v_prefix() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/1.2.3"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_tag_with_double_v() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/vv1.2.3"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_tag_with_extra_path() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2.3/../malware"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_empty_tag() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_partial_version_tag() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/tag/v1.2"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_http_scheme() {
        assert!(!is_valid_release_page_url(
            "http://github.com/donghanee/fun-editor/releases/tag/v0.6.0"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_subdomain_lookalike() {
        assert!(!is_valid_release_page_url(
            "https://github.com.evil.com/donghanee/fun-editor/releases/tag/v0.6.0"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_repo_lookalike() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor.evil.com/releases/tag/v0.6.0"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_wrong_owner() {
        assert!(!is_valid_release_page_url(
            "https://github.com/attacker/fun-editor/releases/tag/v0.6.0"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_releases_download_path() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/releases/download/v0.6.0/Fulgur-macos-aarch64.dmg"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_random_path() {
        assert!(!is_valid_release_page_url(
            "https://github.com/donghanee/fun-editor/issues/1"
        ));
    }

    #[test]
    fn test_validate_release_page_url_rejects_malformed_url() {
        assert!(!is_valid_release_page_url("not a url"));
    }

    #[test]
    fn test_validate_release_page_url_rejects_empty_string() {
        assert!(!is_valid_release_page_url(""));
    }
}
