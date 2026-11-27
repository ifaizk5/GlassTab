//! Finds newer GlassTab releases on GitHub and downloads their installer.
//! An installer is only accepted if its SHA-256 matches the checksum published
//! in the release notes.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::{
    tls::{TlsConfig, TlsProvider},
    Agent,
};

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/ifaizk5/GlassTab/releases/latest";
const INSTALLER_PREFIX: &str = "GlassTab-Setup-";
const MAX_INSTALLER_BYTES: u64 = 64 * 1024 * 1024;
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    installer_name: String,
    installer_url: String,
    sha256: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Windows' own TLS stack (schannel) keeps the app small and honours system certificates.
fn agent() -> Agent {
    Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build())
        .user_agent(format!("GlassTab/{CURRENT_VERSION}"))
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into()
}

/// The latest release, if it is newer than this build.
pub fn check() -> Result<Option<Release>, String> {
    let release: GithubRelease = agent()
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| format!("Could not reach GitHub: {error}"))?
        .body_mut()
        .read_json()
        .map_err(|error| format!("GitHub sent an unexpected reply: {error}"))?;
    newer_than(release, CURRENT_VERSION)
}

fn newer_than(release: GithubRelease, current: &str) -> Result<Option<Release>, String> {
    let latest = parse_version(&release.tag_name).ok_or_else(|| format!("Unrecognised release tag {}", release.tag_name))?;
    let current = parse_version(current).expect("Cargo.toml holds a valid version");
    if latest <= current {
        return Ok(None);
    }
    let version = format!("{}.{}.{}", latest.0, latest.1, latest.2);
    let installer = release
        .assets
        .into_iter()
        .find(|asset| asset.name.starts_with(INSTALLER_PREFIX) && asset.name.ends_with(".exe"))
        .ok_or_else(|| format!("Release {version} has no installer"))?;
    let sha256 = checksum_for(release.body.as_deref().unwrap_or_default(), &installer.name)
        .ok_or_else(|| format!("Release {version} lists no SHA-256 checksum for {}", installer.name))?;
    Ok(Some(Release { version, installer_name: installer.name, installer_url: installer.browser_download_url, sha256 }))
}

/// "v1.2.3" or "1.2.3" as comparable numbers.
fn parse_version(tag: &str) -> Option<(u64, u64, u64)> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.').map(|part| part.parse().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// Finds a `<sha256>  <file name>` line, the format the release notes use.
fn checksum_for(notes: &str, file_name: &str) -> Option<String> {
    notes.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let (hash, name) = (words.next()?, words.next()?);
        let is_sha256 = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
        (is_sha256 && name == file_name).then(|| hash.to_ascii_lowercase())
    })
}

/// Downloads the installer into `dir` and checks it against the published checksum.
pub fn download(release: &Release, dir: &Path) -> Result<PathBuf, String> {
    let bytes = agent()
        .get(&release.installer_url)
        .call()
        .map_err(|error| format!("Could not download the update: {error}"))?
        .body_mut()
        .with_config()
        .limit(MAX_INSTALLER_BYTES)
        .read_to_vec()
        .map_err(|error| format!("The update download failed: {error}"))?;
    let actual: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if actual != release.sha256 {
        return Err("The downloaded update did not match its published checksum, so it was not installed.".into());
    }
    let path = dir.join(&release.installer_name);
    fs::write(&path, bytes).map_err(|error| format!("Could not save the update: {error}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "4d5e36d73a02a7fa04e89c0b536b202e16f4727b279ff9ccbe70ec4c91149fb4";

    fn release(tag: &str, notes: &str) -> GithubRelease {
        GithubRelease {
            tag_name: tag.into(),
            body: Some(notes.into()),
            assets: vec![
                GithubAsset { name: "GlassTab-0.2.0-x64.exe".into(), browser_download_url: "https://e/x64".into() },
                GithubAsset { name: "GlassTab-Setup-0.2.0.exe".into(), browser_download_url: "https://e/setup".into() },
            ],
        }
    }

    #[test]
    fn newer_release_is_offered_with_its_installer_and_checksum() {
        let notes = format!("```\n{HASH}  GlassTab-Setup-0.2.0.exe\n```");
        let found = newer_than(release("v0.2.0", &notes), "0.1.1").unwrap().unwrap();
        assert_eq!((found.version.as_str(), found.installer_url.as_str(), found.sha256.as_str()), ("0.2.0", "https://e/setup", HASH));
    }

    #[test]
    fn same_or_older_release_is_not_offered() {
        assert_eq!(newer_than(release("v0.1.1", ""), "0.1.1").unwrap(), None);
        assert_eq!(newer_than(release("v0.0.9", ""), "0.1.1").unwrap(), None);
    }

    #[test]
    fn release_without_a_checksum_is_refused() {
        let error = newer_than(release("v0.2.0", "no checksums here"), "0.1.1").unwrap_err();
        assert!(error.contains("no SHA-256 checksum"));
    }

    /// Downloads the real v0.1.1 installer: run with `cargo test -- --ignored` (needs internet).
    #[test]
    #[ignore]
    fn downloads_and_verifies_a_published_installer() {
        let release = Release {
            version: "0.1.1".into(),
            installer_name: "GlassTab-Setup-0.1.1.exe".into(),
            installer_url: "https://github.com/ifaizk5/GlassTab/releases/download/v0.1.1/GlassTab-Setup-0.1.1.exe".into(),
            sha256: HASH.into(),
        };
        let dir = std::env::temp_dir().join(format!("glasstab-update-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = download(&release, &dir).unwrap();
        assert!(fs::metadata(path).unwrap().len() > 1_000_000);

        let tampered = Release { sha256: "0".repeat(64), ..release };
        assert!(download(&tampered, &dir).unwrap_err().contains("did not match"));
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(parse_version("v0.10.0") > parse_version("0.9.9"));
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("v1.2.3.4"), None);
    }
}
