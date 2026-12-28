//! Authenticated GPUI draft delivery. This channel only checks and stages.
use super::{copy_verified, direct_route, get, stream_verified, version, Progress, HOSTS};
use crate::{leak::Tunnel, Client};
use reqwest::{blocking::Response, header, redirect, Url};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::Read,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

const API: &str = "https://api.github.com/repos/Ensanic/KadooBerry/releases";
const TOKEN: &str = "KADOOBERRY_GPUI_RELEASE_TOKEN";
const TAG: &str = "gpui-v";
const CACHE: &str = "preview-updates";
const INVALID: &str = "No verified GPUI draft prerelease is available for this system.";

#[cfg(windows)]
const PACKAGE: &str = "KadooBerry-GPUI-Windows-x64-Setup.exe";
#[cfg(target_os = "linux")]
const PACKAGE: &str = "KadooBerry-GPUI-Linux-x86_64.AppImage";

#[derive(Clone)]
pub struct Preview {
    pub version: String,
    pub notes: String,
    tag: String,
    asset: u64,
    digest: String,
}

#[derive(Clone, Copy, Default)]
pub struct StageProgress {
    pub received: u64,
    pub length: Option<u64>,
    pub verifying: bool,
}

struct Cancellable<'a, R>(R, &'a AtomicBool);
impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, data: &mut [u8]) -> std::io::Result<usize> {
        if self.1.load(Ordering::Acquire) {
            return Err(std::io::Error::other("Preview staging cancelled."));
        }
        self.0.read(data)
    }
}

fn version_key(preview: &str) -> Option<([u32; 3], u32)> {
    let (release, number) = preview.split_once("-preview.")?;
    if number.is_empty() || number.starts_with('0') || !number.bytes().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    Some((version(release)?, number.parse().ok()?))
}

fn read_release(release: &Value) -> Option<(Preview, ([u32; 3], u32))> {
    if release["draft"] != true || release["prerelease"] != true {
        return None;
    }
    let raw = release["tag_name"].as_str()?;
    let tag = raw.strip_prefix(TAG)?;
    let key = version_key(tag)?;
    let asset = release["assets"]
        .as_array()?
        .iter()
        .find(|asset| asset["name"] == PACKAGE && asset["state"] == "uploaded")?;
    let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    if digest.len() != 64 || !digest.bytes().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let id = asset["id"].as_u64().filter(|id| *id != 0)?;
    Some((
        Preview {
            version: tag.into(),
            notes: release["body"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(4_000)
                .collect(),
            tag: raw.into(),
            asset: id,
            digest: digest.to_ascii_lowercase(),
        },
        key,
    ))
}

fn latest(releases: &Value, current: &str) -> Result<Option<Preview>, String> {
    let current = version_key(current)
        .or_else(|| version(current).map(|v| (v, 0)))
        .ok_or("Unknown GPUI version.")?;
    let (preview, key) = releases
        .as_array()
        .ok_or("Could not read the GPUI draft catalog.")?
        .iter()
        .filter_map(read_release)
        .max_by_key(|(_, key)| *key)
        .ok_or(INVALID)?;
    Ok((key > current).then_some(preview))
}

fn token() -> Result<String, String> {
    std::env::var(TOKEN)
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "The authenticated GPUI draft feed is unavailable.".into())
}

pub fn configured() -> bool {
    token().is_ok()
}

/// The only bearer-authorized requests go to this fixed repository's API.
/// Following a signed CDN link uses the reference transport without the bearer token.
fn github(
    route: Option<&Tunnel>,
    path: &str,
    media: &'static str,
    seconds: u64,
) -> Result<Response, String> {
    let token = token()?;
    let builder = reqwest::blocking::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(redirect::Policy::none())
        .user_agent("KadooBerry-GPUI")
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(seconds));
    let builder = match route {
        Some(route) => builder.proxy(route.proxy()?),
        None => builder,
    };
    builder
        .build()
        .and_then(|client| {
            client
                .get(format!("{API}{path}"))
                .header(header::ACCEPT, media)
                .bearer_auth(token)
                .send()
        })
        .map_err(|_| "Could not reach the authenticated GPUI draft feed.".into())
}

pub fn check(client: &Client, current: &str) -> Result<Option<Preview>, String> {
    native_directory(client)?;
    let route = direct_route(client)?;
    let response = github(
        route.as_ref(),
        "?per_page=30",
        "application/vnd.github+json",
        15,
    )?;
    if !response.status().is_success() {
        return Err("The GPUI draft catalog could not be opened.".into());
    }
    let releases = serde_json::from_reader(response.take(2_000_000))
        .map_err(|_| "Could not read the GPUI draft catalog.")?;
    latest(&releases, current)
}

fn native_directory(client: &Client) -> Result<PathBuf, String> {
    if !cfg!(target_arch = "x86_64") {
        return Err("No verified GPUI package for this architecture.".into());
    }
    client.native_ui_directory()
}

fn package_response(route: Option<&Tunnel>, asset: u64) -> Result<Response, String> {
    let response = github(
        route,
        &format!("/assets/{asset}"),
        "application/octet-stream",
        600,
    )?;
    if response.status().is_success() {
        return Ok(response);
    }
    if !response.status().is_redirection() {
        return Err("The GPUI draft artifact could not be downloaded.".into());
    }
    let destination = response
        .headers()
        .get(header::LOCATION)
        .and_then(|header| header.to_str().ok())
        .and_then(|url| Url::parse(url).ok())
        .filter(allowed_asset_url)
        .ok_or("Unexpected GPUI draft asset redirect.")?;
    get(route, destination.as_str(), 600)
}

fn allowed_asset_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443)
        && url.host_str().is_some_and(|host| HOSTS.contains(&host))
}

pub fn stage(
    client: &Client,
    selected: Preview,
    current: &str,
    cancelled: &AtomicBool,
    report: impl Fn(StageProgress),
) -> Result<PathBuf, String> {
    static BUSY: Mutex<()> = Mutex::new(());
    let _guard = BUSY
        .try_lock()
        .map_err(|_| "Download already in progress.")?;
    let directory = native_directory(client)?;
    // Recheck the authorized catalog before reading or downloading an asset.
    let verified = check(client, current)?
        .filter(|fresh| {
            fresh.tag == selected.tag
                && fresh.asset == selected.asset
                && fresh.digest == selected.digest
        })
        .ok_or("The GPUI draft changed. Check for updates again.")?;
    let folder = directory.join(CACHE).join(verified.tag);
    fs::create_dir_all(&folder).map_err(|_| "Cannot create GPUI preview update folder.")?;
    let package = folder.join(PACKAGE);
    if package.symlink_metadata().is_ok_and(|info| info.is_file())
        && File::open(&package)
            .ok()
            .is_some_and(|file| copy_verified(file, std::io::sink(), &verified.digest).is_ok())
    {
        return Ok(package);
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("Preview staging cancelled.".into());
    }
    let route = direct_route(client)?;
    let response = package_response(route.as_ref(), verified.asset)?;
    let length = response.content_length();
    stage_bytes(
        response,
        length,
        package,
        &verified.digest,
        cancelled,
        report,
    )
}

fn stage_bytes(
    source: impl Read,
    length: Option<u64>,
    package: PathBuf,
    digest: &str,
    cancelled: &AtomicBool,
    report: impl Fn(StageProgress),
) -> Result<PathBuf, String> {
    if length.is_some_and(|length| length > super::MAX_PACKAGE as u64) {
        return Err("Unexpected GPUI draft artifact size.".into());
    }
    let folder = package
        .parent()
        .ok_or("Invalid GPUI preview update folder.")?;
    let pending = folder.join(format!("{}.part", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file =
            File::create_new(&pending).map_err(|_| "Cannot save GPUI draft artifact.")?;
        stream_verified(
            Cancellable(source, cancelled),
            &mut file,
            digest,
            length,
            false,
            &|p: Progress| {
                report(StageProgress {
                    received: p.received,
                    length: p.length,
                    verifying: p.verifying,
                });
            },
        )?;
        if cancelled.load(Ordering::Acquire) {
            return Err("Preview staging cancelled.".into());
        }
        file.sync_all()
            .map_err(|_| "Cannot finish saving GPUI draft artifact.")?;
        drop(file);
        fs::rename(&pending, &package).map_err(|_| "Cannot stage GPUI draft artifact.")?;
        Ok(package)
    })();
    if result.is_err() {
        let _ = fs::remove_file(pending);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, draft: bool, prerelease: bool, name: &str) -> Value {
        json!({
            "tag_name": tag, "draft": draft, "prerelease": prerelease,
            "assets": [{"name": name, "state": "uploaded", "id": 42, "digest": format!("sha256:{}", "a".repeat(64))}]
        })
    }

    #[test]
    fn native_channel_ignores_stable_beta_published_artifacts_and_reference_packages() {
        let feed = json!([
            release("v99.0.0", false, false, PACKAGE),
            release("v99.0.0-beta.1", true, true, PACKAGE),
            release("gpui-v99.0.0-preview.1", false, true, PACKAGE),
            release("gpui-v99.0.0-preview.2", true, false, PACKAGE),
            release(
                "gpui-v99.0.0-preview.3",
                true,
                true,
                "KadooBerry-Windows-x64-Setup.exe"
            ),
            release("gpui-v0.1.0-preview.2", true, true, PACKAGE),
            release("gpui-v0.1.0-preview.10", true, true, PACKAGE)
        ]);
        assert_eq!(
            latest(&feed, "0.1.0").unwrap().unwrap().version,
            "0.1.0-preview.10"
        );
        assert!(latest(&feed, "0.1.0-preview.10").unwrap().is_none());
        assert!(latest(&feed, "1.0.0").unwrap().is_none());
        assert!(latest(
            &json!([release("gpui-v0.1.0-preview.0", true, true, PACKAGE)]),
            "0.1.0"
        )
        .is_err());
    }

    #[test]
    fn reference_release_selectors_reject_native_previews() {
        let draft = release("gpui-v9.0.0-preview.1", true, true, PACKAGE);
        assert!(super::super::parse_release(&draft).is_err());
        assert!(super::super::latest_beta(&json!([draft])).is_err());
    }

    #[test]
    fn staging_writes_verified_bytes_and_removes_failed_temporary_files() {
        use sha2::{Digest, Sha256};
        let root =
            std::env::temp_dir().join(format!("kadooberry-gpui-draft-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let package = root.join(PACKAGE);
        let fixture = b"synthetic release fixture";
        let digest = format!("{:x}", Sha256::digest(fixture));
        let cancelled = AtomicBool::new(false);
        let invalid = stage_bytes(
            &fixture[..],
            None,
            package.clone(),
            &"a".repeat(64),
            &cancelled,
            |_| {},
        );
        assert!(invalid.is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        let path = stage_bytes(
            &fixture[..],
            Some(fixture.len() as u64),
            package.clone(),
            &digest,
            &cancelled,
            |_| {},
        )
        .unwrap();
        assert_eq!(path, package);
        assert_eq!(fs::read(path).unwrap(), fixture);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn closing_preview_cancels_the_next_stream_read() {
        let cancelled = AtomicBool::new(true);
        assert!(Cancellable(&b"bytes"[..], &cancelled)
            .read(&mut [0])
            .is_err());
    }

    #[test]
    fn preview_redirects_allow_only_trusted_https_asset_locations() {
        for url in [
            "http://github.com/download",
            "https://github.com.evil.example/download",
            "https://user@github.com/download",
            "https://github.com:444/download",
        ] {
            assert!(!allowed_asset_url(&Url::parse(url).unwrap()));
        }
        assert!(allowed_asset_url(
            &Url::parse("https://release-assets.githubusercontent.com/download").unwrap()
        ));
    }
}
