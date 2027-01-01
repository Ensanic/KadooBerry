use crate::{leak::Tunnel, Shared};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{Manager, State};

const RELEASES: &str = "https://github.com/Ensanic/KadooBerry/releases";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

pub(crate) const HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

pub fn direct_route(state: &Shared) -> Result<Option<Tunnel>, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    if client.profile.preferences.tun && (client.engine.running() || client.holding_back()) {
        return client
            .engine
            .update_route()
            .map(Some)
            .ok_or_else(|| "The direct route for updates is unavailable.".into());
    }
    Ok(None)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    current_version: &'static str,
    latest_version: String,
    update_available: bool,
    release_url: String,
    notes: String,
    can_install: bool,
    #[serde(skip)]
    digest: Option<String>,
    #[serde(skip)]
    delta: Option<String>,
}

fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut v = [0; 3];
    for n in &mut v {
        let part = parts.next()?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(v)
}

#[cfg(windows)]
fn package() -> &'static str {
    "KadooBerry-Windows-x64-Setup.exe"
}

#[cfg(target_os = "macos")]
fn package() -> &'static str {
    "KadooBerry-macOS-Universal.dmg"
}

#[cfg(target_os = "linux")]
fn package() -> &'static str {
    if std::env::var_os("APPIMAGE").is_some() {
        "KadooBerry-Linux-x86_64.AppImage"
    } else if std::env::current_exe().is_ok_and(|exe| exe.starts_with("/usr/lib/kadooberry")) {
        if Path::new("/etc/debian_version").exists() {
            "KadooBerry-Linux-amd64.deb"
        } else if Path::new("/etc/arch-release").exists() {
            "KadooBerry-Linux-x86_64.tar.gz"
        } else {
            "KadooBerry-Linux-x86_64.rpm"
        }
    } else {
        "KadooBerry-Linux-x86_64.tar.gz"
    }
}

fn newer_stable(next: [u32; 3], current: &str) -> Option<bool> {
    let (base, beta) = match current.split_once("-beta.") {
        Some((base, n)) => {
            n.parse::<u32>().ok()?;
            (base, true)
        }
        None => (current, false),
    };
    let installed = version(base)?;
    Some(next > installed || (next == installed && beta))
}

fn parse_release(body: &Value) -> Result<Update, String> {
    read_release(body, false)
}

fn beta_version(tag: &str) -> Option<([u32; 3], u32)> {
    let (base, n) = tag.split_once("-beta.")?;
    if n.starts_with('0') || n.len() > 8 || !n.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((version(base)?, n.parse().ok()?))
}

fn latest_beta(list: &Value) -> Result<Update, String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|release| read_release(release, true).ok())
        .filter(|release| release.digest.is_some())
        .max_by_key(|r| beta_version(&r.latest_version))
        .ok_or_else(|| "No verified beta found. Check your connection and try again.".into())
}

fn read_release(body: &Value, beta: bool) -> Result<Update, String> {
    let invalid = "Invalid GitHub release.";
    let tag = body["tag_name"].as_str().ok_or(invalid)?;
    let latest = tag.strip_prefix('v').ok_or(invalid)?;
    let available = if beta {
        let (base, n) = beta_version(latest).ok_or(invalid)?;
        match beta_version(CURRENT) {
            Some(installed) => (base, n) > installed,
            None => base > version(CURRENT).ok_or(invalid)?,
        }
    } else {
        newer_stable(version(latest).ok_or(invalid)?, CURRENT).ok_or(invalid)?
    };
    if body["draft"] == true || (body["prerelease"] == true) != beta {
        return Err(invalid.into());
    }
    let name = package();
    let digest = |name: &str| {
        body["assets"].as_array().and_then(|assets| {
            assets.iter().find(|a| a["name"] == name)?["digest"]
                .as_str()?
                .strip_prefix("sha256:")
                .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_lowercase)
        })
    };
    Ok(Update {
        current_version: CURRENT,
        latest_version: latest.to_owned(),
        update_available: available,
        release_url: format!("{RELEASES}/tag/{tag}"),
        notes: body["body"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(32_768)
            .collect(),
        can_install: digest(name).is_some() && crate::portable_dir().is_none(),
        digest: digest(name),
        delta: digest(&format!("{name}.from-v{CURRENT}.kdp.gz")),
    })
}

fn get(
    route: Option<&Tunnel>,
    url: &str,
    seconds: u64,
) -> Result<reqwest::blocking::Response, String> {
    // Normal route first: with TUN on, GitHub is reached through the tunnel
    // (fast, unfiltered). Forcing the direct bypass made updates slow or
    // unreachable on filtered networks; it stays only as a fallback.
    let mut routes: Vec<Option<&Tunnel>> = vec![None];
    if route.is_some() {
        routes.push(route);
    }
    let mut last = String::new();
    for route in routes {
        match get_once(route, url, seconds) {
            Ok(response) => return Ok(response),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn get_once(
    route: Option<&Tunnel>,
    url: &str,
    seconds: u64,
) -> Result<reqwest::blocking::Response, String> {
    let builder = reqwest::blocking::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let allowed = attempt.url().scheme() == "https"
                && attempt
                    .url()
                    .host_str()
                    .is_some_and(|host| HOSTS.contains(&host));
            if allowed && attempt.previous().len() < 8 {
                attempt.follow()
            } else {
                attempt.error("Unexpected update redirect")
            }
        }))
        .user_agent(concat!("KadooBerry/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(seconds));
    let builder = if let Some(route) = route {
        builder.proxy(route.proxy()?)
    } else {
        builder
    };
    builder
        .build()
        .and_then(|client| client.get(url).send())
        .and_then(|response| response.error_for_status())
        .map_err(|_| "Could not reach GitHub Releases.".to_string())
}

static LAST_UPDATE: OnceLock<Mutex<Option<(Instant, Update)>>> = OnceLock::new();

fn metadata_cache() -> &'static Mutex<Option<(Instant, Update)>> {
    LAST_UPDATE.get_or_init(|| Mutex::new(None))
}

pub fn check(route: Option<&Tunnel>, beta: bool) -> Result<Update, String> {
    let url = if beta {
        "https://api.github.com/repos/Ensanic/KadooBerry/releases?per_page=20"
    } else {
        "https://api.github.com/repos/Ensanic/KadooBerry/releases/latest"
    };
    let response = get(route, url, 15)?;
    let body = serde_json::from_reader(response.take(2_000_000))
        .map_err(|_| "Could not read release metadata.")?;
    let update = if beta {
        latest_beta(&body)?
    } else {
        parse_release(&body)?
    };
    if let Ok(mut entry) = metadata_cache().lock() {
        *entry = Some((Instant::now(), update.clone()));
    }
    Ok(update)
}

#[derive(Clone, Serialize)]
struct Progress {
    received: u64,
    length: Option<u64>,
    rate: u64,
    verifying: bool,
    delta: bool,
}

fn copy_verified(source: impl Read, dest: impl Write, digest: &str) -> Result<(), String> {
    stream_verified(source, dest, digest, None, false, &|_| {})
}

fn stream_verified(
    mut source: impl Read,
    mut dest: impl Write,
    digest: &str,
    length: Option<u64>,
    delta: bool,
    report: &dyn Fn(Progress),
) -> Result<(), String> {
    let mut last = Instant::now();
    let mut previous = 0;
    report(Progress {
        received: 0,
        length,
        rate: 0,
        verifying: false,
        delta,
    });
    let mut hash = Sha256::new();
    let mut buf = [0; 64 * 1024];
    let mut len = 0u64;
    loop {
        let n = source.read(&mut buf).map_err(|_| "Download interrupted.")?;
        if n == 0 {
            break;
        }
        len += n as u64;
        if len > 512 * 1024 * 1024 {
            return Err("Unexpected installer size.".into());
        }
        dest.write_all(&buf[..n])
            .map_err(|_| "Cannot save update. Check disk space.")?;
        hash.update(&buf[..n]);
        let elapsed = last.elapsed();
        if elapsed >= Duration::from_millis(250) {
            report(Progress {
                received: len,
                length,
                rate: ((len - previous) as f64 / elapsed.as_secs_f64()) as u64,
                verifying: false,
                delta,
            });
            previous = len;
            last = Instant::now();
        }
    }
    report(Progress {
        received: len,
        length,
        rate: 0,
        verifying: true,
        delta,
    });
    if len == 0 || format!("{:x}", hash.finalize()) != digest {
        return Err("Update verification failed. Please retry.".into());
    }
    Ok(())
}

// The webview supplies only the displayed version. Re-read the trusted release
// and choose both the filename and installer command in the native process.
fn download(
    route: Option<&Tunnel>,
    cache: PathBuf,
    requested: String,
    report: &dyn Fn(Progress),
) -> Result<PathBuf, String> {
    let saved = metadata_cache().lock().ok().and_then(|entry| {
        let (time, info) = entry.as_ref()?;
        (time.elapsed() < Duration::from_secs(600) && info.latest_version == requested)
            .then(|| info.clone())
    });
    let update = match saved {
        Some(info) => info,
        None => check(route, beta_version(&requested).is_some())?,
    };
    if !update.update_available || update.latest_version != requested {
        return Err("The release changed. Check for updates again.".into());
    }
    let digest = update
        .digest
        .ok_or("No verified package for this system.")?;
    let name = package();
    let dir = cache.join("updates").join(&requested);
    fs::create_dir_all(&dir).map_err(|_| "Cannot create update folder.")?;
    let file = dir.join(name);
    if File::open(&file)
        .ok()
        .is_some_and(|saved| copy_verified(saved, std::io::sink(), &digest).is_ok())
    {
        return Ok(file);
    }
    let temp = dir.join(format!("{}.part", uuid::Uuid::new_v4()));
    let result = (|| {
        let cached_base = cache.join("updates").join(CURRENT).join(name);
        let base = if name.ends_with(".AppImage") {
            std::env::var_os("APPIMAGE").map(PathBuf::from)
        } else if cached_base.is_file() {
            Some(cached_base)
        } else {
            None
        };
        let patched = base.zip(update.delta).is_some_and(|(base, expected)| {
            try_delta(
                route, &base, &dir, &temp, &requested, &expected, &digest, report,
            )
            .is_ok()
        });
        if !patched {
            let response = get(
                route,
                &format!("{RELEASES}/download/v{requested}/{name}"),
                600,
            )?;
            let out = File::create(&temp).map_err(|_| "Cannot save update.")?;
            let length = response.content_length();
            stream_verified(response, out, &digest, length, false, report)?;
        }
        if file.exists() {
            fs::remove_file(&file).map_err(|_| "Close the previous installer and retry.")?;
        }
        fs::rename(&temp, &file).map_err(|_| "Cannot save verified update.")?;
        Ok(file)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

const MAX_PACKAGE: i64 = 512 * 1024 * 1024;

fn try_delta(
    route: Option<&Tunnel>,
    base: &Path,
    dir: &Path,
    target: &Path,
    version: &str,
    patch_hash: &str,
    digest: &str,
    report: &dyn Fn(Progress),
) -> Result<(), String> {
    let name = format!("{}.from-v{CURRENT}.kdp.gz", package());
    let response = get(
        route,
        &format!("{RELEASES}/download/v{version}/{name}"),
        600,
    )?;
    let patch = dir.join(format!("{}.delta", uuid::Uuid::new_v4()));
    let result = (|| {
        let file = File::create_new(&patch).map_err(|e| e.to_string())?;
        let length = response.content_length();
        stream_verified(response, file, patch_hash, length, true, report)?;
        apply_delta(base, &patch, target).map_err(|e| e.to_string())?;
        copy_verified(
            File::open(target).map_err(|e| e.to_string())?,
            std::io::sink(),
            digest,
        )
    })();
    let _ = fs::remove_file(patch);
    result
}

fn read_number(input: &mut impl Read) -> std::io::Result<i64> {
    let mut bytes = [0; 8];
    input.read_exact(&mut bytes)?;
    Ok(i64::from_be_bytes(bytes))
}

fn apply_delta(base: &Path, patch: &Path, target: &Path) -> std::io::Result<()> {
    use std::io::{self, BufReader, BufWriter};
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid update delta");
    let mut delta = BufReader::new(flate2::read::GzDecoder::new(File::open(patch)?));
    let mut header = [0; 36];
    delta.read_exact(&mut header)?;
    if &header[..4] != b"KDP1" {
        return Err(invalid());
    }
    let mut original = File::open(base)?;
    let length = original.metadata()?.len();
    if length == 0 || length > MAX_PACKAGE as u64 {
        return Err(invalid());
    }
    let mut hash = Sha256::new();
    let mut chunk = [0; 64 * 1024];
    loop {
        let count = original.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        hash.update(&chunk[..count]);
    }
    if hash.finalize()[..] != header[4..] {
        return Err(invalid());
    }
    let mut remaining = read_number(&mut delta)?;
    if !(1..=MAX_PACKAGE).contains(&remaining) {
        return Err(invalid());
    }
    let mut output = BufWriter::new(File::create(target)?);
    let mut position = 0i64;
    let mut buffer = [0; 64 * 1024];
    let mut old = [0; 64 * 1024];
    let mut records = 0;
    while remaining > 0 {
        records += 1;
        let mut add = read_number(&mut delta)?;
        let copy = read_number(&mut delta)?;
        let seek = read_number(&mut delta)?;
        if records > 1_000_000
            || !(0..=remaining).contains(&add)
            || !(0..=remaining - add).contains(&copy)
            || !(-MAX_PACKAGE..=MAX_PACKAGE).contains(&seek)
        {
            return Err(invalid());
        }
        remaining -= add + copy;
        while add > 0 {
            let count = add.min(buffer.len() as i64) as usize;
            delta.read_exact(&mut buffer[..count])?;
            let start = position.max(0);
            let end = (length as i64).min(position + count as i64);
            if end > start {
                let offset = (start - position) as usize;
                let n = (end - start) as usize;
                original.seek(SeekFrom::Start(start as u64))?;
                original.read_exact(&mut old[..n])?;
                for (byte, previous) in buffer[offset..offset + n].iter_mut().zip(&old[..n]) {
                    *byte = byte.wrapping_add(*previous);
                }
            }
            output.write_all(&buffer[..count])?;
            add -= count as i64;
            position += count as i64;
        }
        if io::copy(&mut (&mut delta).take(copy as u64), &mut output)? != copy as u64 {
            return Err(invalid());
        }
        position += seek;
        if !(-MAX_PACKAGE..=2 * MAX_PACKAGE).contains(&position) {
            return Err(invalid());
        }
    }
    if delta.read(&mut buffer[..1])? != 0 {
        return Err(invalid());
    }
    output.flush()
}

#[cfg(windows)]
fn launch(path: &Path, app: &tauri::AppHandle, quiet: bool) -> Result<String, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let run = |args: *const u16| unsafe {
        // SAFETY: both arguments are NUL-terminated and valid for the call.
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            wide.as_ptr(),
            args,
            std::ptr::null(),
            1,
        ) as isize
    };
    let mut ok = if quiet {
        run(windows_sys::w!(
            "/VERYSILENT /NORESTART /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS"
        )) > 32
    } else {
        false
    };
    // Fall back to the interactive setup wizard if quiet launch is declined or fails.
    if !ok {
        ok = run(std::ptr::null()) > 32;
    }
    if !ok {
        return Err(format!(
            "Setup cancelled or unavailable. Verified installer saved to {}",
            path.display()
        ));
    }
    app.exit(0);
    Ok("Starting setup…".into())
}

#[cfg(target_os = "macos")]
fn replace_macos_app(dmg: &Path) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app_bundle = exe
        .ancestors()
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        .ok_or("Not running from an app bundle.")?
        .to_path_buf();
    let parent = app_bundle.parent().ok_or("Missing bundle parent.")?;
    let mount = std::env::temp_dir().join(format!("kb-mount-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
    let attached = std::process::Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount)
        .arg(dmg)
        .status()
        .is_ok_and(|s| s.success());
    if !attached {
        let _ = fs::remove_dir(&mount);
        return Err("Could not mount disk image.".into());
    }
    let staged = parent.join(format!("KadooBerry-{}.app.new", uuid::Uuid::new_v4()));
    let backup = parent.join(format!("KadooBerry-{}.app.old", uuid::Uuid::new_v4()));
    let result = (|| -> Result<PathBuf, String> {
        let src = mount.join("KadooBerry.app");
        if !src.is_dir() {
            return Err("Missing app bundle in disk image.".into());
        }
        let copied = std::process::Command::new("/usr/bin/ditto")
            .arg(&src)
            .arg(&staged)
            .status()
            .is_ok_and(|s| s.success());
        if !copied {
            return Err("Could not copy updated app bundle.".into());
        }
        fs::rename(&app_bundle, &backup).map_err(|e| e.to_string())?;
        if let Err(e) = fs::rename(&staged, &app_bundle) {
            let _ = fs::rename(&backup, &app_bundle);
            return Err(e.to_string());
        }
        let _ = fs::remove_dir_all(&backup);
        Ok(app_bundle)
    })();
    let _ = std::process::Command::new("/usr/bin/hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mount)
        .status();
    let _ = fs::remove_dir(&mount);
    if result.is_err() {
        let _ = fs::remove_dir_all(&staged);
    }
    result
}

#[cfg(not(windows))]
fn launch(path: &Path, app: &tauri::AppHandle, _quiet: bool) -> Result<String, String> {
    use std::os::unix::fs::PermissionsExt;
    if package().ends_with(".AppImage") {
        let installed =
            PathBuf::from(std::env::var_os("APPIMAGE").ok_or("Missing AppImage path.")?);
        let staged = installed.with_extension(format!("{}.new", uuid::Uuid::new_v4()));
        let replace = || -> std::io::Result<()> {
            let mut out = File::create_new(&staged)?;
            std::io::copy(&mut File::open(path)?, &mut out)?;
            out.set_permissions(fs::Permissions::from_mode(0o755))?;
            out.sync_all()?;
            fs::rename(&staged, &installed)
        };
        if replace().is_ok() {
            let _ = fs::remove_file(path);
            if std::process::Command::new(&installed).spawn().is_ok() {
                app.exit(0);
                return Ok("Restarting KadooBerry…".into());
            }
            return Ok("Updated. Restart KadooBerry to use the new version.".into());
        }
        let _ = fs::remove_file(staged);
        return Err(format!(
            "Cannot replace this AppImage. Verified update saved to {}",
            path.display()
        ));
    }
    #[cfg(target_os = "macos")]
    if let Ok(bundle) = replace_macos_app(path) {
        let _ = fs::remove_file(path);
        if std::process::Command::new("/usr/bin/open")
            .args(["-n"])
            .arg(&bundle)
            .spawn()
            .is_ok()
        {
            app.exit(0);
            return Ok("Restarting KadooBerry…".into());
        }
        return Ok("Updated. Restart KadooBerry to use the new version.".into());
    }
    #[cfg(target_os = "macos")]
    let opener = "/usr/bin/open";
    #[cfg(target_os = "linux")]
    let opener = "xdg-open";
    let status = std::process::Command::new(opener).arg(path).status();
    if !status.is_ok_and(|s| s.success()) {
        return Err(format!("Open the verified package at {}", path.display()));
    }
    Ok(if package().ends_with(".tar.gz") {
        "Extract the new archive to finish updating."
    } else {
        "Finish the update in your package manager."
    }
    .into())
}

#[tauri::command]
pub async fn install_update(
    app: tauri::AppHandle,
    state: State<'_, Shared>,
    version: String,
    stage_only: Option<bool>,
    quiet: Option<bool>,
) -> Result<String, String> {
    let stage = stage_only.unwrap_or(false);
    let quiet = cfg!(windows)
        && quiet.unwrap_or(false)
        && !stage
        && !version.contains('-')
        && crate::portable_dir().is_none();
    let session = state.inner().clone();
    if stage
        && (version.contains('-')
            || crate::portable_dir().is_some()
            || state
                .lock()
                .map_err(|_| "Session unavailable.")?
                .profile
                .preferences
                .ultra_low_usage)
    {
        return Err("Background downloads disabled.".into());
    }
    let route = direct_route(&state)?;
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| "Cache unavailable.")?;
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Emitter;
        static BUSY: Mutex<()> = Mutex::new(());
        let _guard = BUSY
            .try_lock()
            .map_err(|_| "Download already in progress.")?;
        let root = cache.join("updates");
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == CURRENT
                    || name == version
                    || (self::version(&name).is_none() && beta_version(&name).is_none())
                    || !entry.file_type().is_ok_and(|kind| kind.is_dir())
                {
                    continue;
                }
                let cached = entry.path().join(package());
                if cached.symlink_metadata().is_ok_and(|m| {
                    m.is_file()
                        && m.modified()
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .is_some_and(|age| age > Duration::from_secs(604800))
                }) {
                    let _ = fs::remove_file(cached);
                    let _ = fs::remove_dir(entry.path());
                }
            }
        }
        let path = download(route.as_ref(), cache, version, &|progress| {
            let _ = app.emit_to("main", "update-progress", progress);
        })?;
        if stage {
            return Ok("Ready to install".into());
        }
        if quiet {
            let client = session.lock().map_err(|_| "Session unavailable.")?;
            if client.in_session() || client.holding_back() || client.resolver_id.is_some() {
                return Err("Disconnect before quiet installation.".into());
            }
        }
        launch(&path, &app, quiet)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn download_reports_actual_bytes_and_verification() {
        let samples = std::cell::RefCell::new(Vec::new());
        let data = b"test";
        let digest = format!("{:x}", Sha256::digest(data));
        stream_verified(&data[..], std::io::sink(), &digest, Some(4), true, &|p| {
            samples.borrow_mut().push(p)
        })
        .unwrap();
        let samples = samples.into_inner();
        assert_eq!(samples[0].received, 0);
        let end = samples.last().unwrap();
        assert!(end.verifying && end.delta && end.received == 4 && end.length == Some(4));
    }

    #[test]
    fn beta_install_does_not_downgrade_or_hide_final() {
        assert_eq!(newer_stable([2, 1, 0], "3.0.0-beta.1"), Some(false));
        assert_eq!(newer_stable([3, 0, 0], "3.0.0-beta.1"), Some(true));
        assert_eq!(newer_stable([3, 0, 0], "3.0.0"), Some(false));
    }

    #[test]
    fn manual_beta_ignores_drafts_missing_assets_and_stable() {
        let beta = |n| {
            json!({"tag_name":format!("v3.0.0-beta.{n}"), "prerelease":true,
            "assets":[{"name":package(),"digest":format!("sha256:{}", "b".repeat(64))}]})
        };
        let mut draft = beta(11);
        draft["draft"] = json!(true);
        let mut empty = beta(12);
        empty["assets"] = json!([]);
        let mut stable = beta(13);
        stable["prerelease"] = json!(false);
        let list = json!([beta(2), beta(10), draft, empty, stable]);
        assert_eq!(latest_beta(&list).unwrap().latest_version, "3.0.0-beta.10");
        assert!(parse_release(&beta(10)).is_err());
        assert!(beta_version("3.0.0-beta.1/../../x").is_none());
    }

    #[test]
    fn only_stable_verified_release_is_installable() {
        let mut release = json!({"tag_name":"v20.1.0","html_url":"https://example.org",
            "assets":[{"name":package(),"digest":format!("sha256:{}", "a".repeat(64))}]});
        let u = parse_release(&release).unwrap();
        assert!(u.update_available && u.can_install);
        assert_eq!(u.release_url, format!("{RELEASES}/tag/v20.1.0"));
        release["assets"][0]["digest"] = Value::Null;
        assert!(!parse_release(&release).unwrap().can_install);
        release["tag_name"] = json!("v20.1.0-rc1");
        assert!(parse_release(&release).is_err());
        release["tag_name"] = json!("v0.9.0");
        assert!(!parse_release(&release).unwrap().update_available);
    }

    #[test]
    fn rebuilds_delta_and_rejects_wrong_base() {
        use flate2::{write::GzEncoder, Compression};
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let base = dir.join("base");
        let patch = dir.join("patch");
        let target = dir.join("target");
        fs::write(&base, b"old").unwrap();
        let mut encoder = GzEncoder::new(File::create(&patch).unwrap(), Compression::default());
        encoder.write_all(b"KDP1").unwrap();
        encoder.write_all(&Sha256::digest(b"old")).unwrap();
        for n in [4i64, 3, 1, 0] {
            encoder.write_all(&n.to_be_bytes()).unwrap();
        }
        encoder.write_all(&[255, 249, 19, b'!']).unwrap();
        encoder.finish().unwrap();
        apply_delta(&base, &patch, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new!");
        fs::write(&base, b"bad").unwrap();
        assert!(apply_delta(&base, &patch, &target).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_incomplete_or_modified_downloads() {
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(copy_verified(&b"abc"[..], Vec::new(), digest).is_ok());
        assert!(copy_verified(&b"ab"[..], Vec::new(), digest).is_err());
    }
}
