use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::Manager;

const RELEASES: &str = "https://github.com/Kasra-Borjloo/KadooBerry/releases";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize)]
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

#[cfg(not(windows))]
fn package() -> &'static str {
    if std::env::var_os("APPIMAGE").is_some() {
        "KadooBerry-Linux-x86_64.AppImage"
    } else if std::env::current_exe().is_ok_and(|exe| exe.starts_with("/usr/lib/kadooberry")) {
        if Path::new("/etc/debian_version").exists() {
            "KadooBerry-Linux-amd64.deb"
        } else {
            "KadooBerry-Linux-x86_64.rpm"
        }
    } else {
        "KadooBerry-Linux-x86_64.tar.gz"
    }
}

fn parse_release(body: &Value) -> Result<Update, String> {
    let invalid = "Invalid GitHub release.";
    let tag = body["tag_name"].as_str().ok_or(invalid)?;
    let latest = tag.strip_prefix('v').ok_or(invalid)?;
    let next = version(latest).ok_or(invalid)?;
    if body["draft"] == true || body["prerelease"] == true {
        return Err(invalid.into());
    }
    let name = package();
    let digest = body["assets"].as_array().and_then(|assets| {
        assets.iter().find(|a| a["name"] == name)?["digest"]
            .as_str()?
            .strip_prefix("sha256:")
            .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_ascii_lowercase)
    });
    Ok(Update {
        current_version: CURRENT,
        latest_version: latest.to_owned(),
        update_available: next > version(CURRENT).ok_or(invalid)?,
        release_url: format!("{RELEASES}/tag/{tag}"),
        notes: body["body"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(32_768)
            .collect(),
        can_install: digest.is_some(),
        digest,
    })
}

fn get(url: &str, timeout: u64) -> Result<reqwest::blocking::Response, String> {
    reqwest::blocking::Client::builder()
        .https_only(true)
        .user_agent(concat!("KadooBerry/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(timeout))
        .build()
        .and_then(|client| client.get(url).send())
        .and_then(|response| response.error_for_status())
        .map_err(|_| "Could not reach GitHub Releases. Check your connection.".into())
}

pub fn check() -> Result<Update, String> {
    let response = get(
        "https://api.github.com/repos/Kasra-Borjloo/KadooBerry/releases/latest",
        15,
    )?;
    parse_release(
        &serde_json::from_reader(response.take(2_000_000))
            .map_err(|_| "Could not read release metadata.")?,
    )
}

fn copy_verified(mut source: impl Read, mut dest: impl Write, digest: &str) -> Result<(), String> {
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
    }
    if len == 0 || format!("{:x}", hash.finalize()) != digest {
        return Err("Update verification failed. Please retry.".into());
    }
    Ok(())
}

// The webview supplies only the displayed version. Re-read the trusted release
// and choose both the filename and installer command in the native process.
fn download(cache: PathBuf, requested: String) -> Result<PathBuf, String> {
    let update = check()?;
    if !update.update_available || update.latest_version != requested {
        return Err("The release changed. Check for updates again.".into());
    }
    let digest = update
        .digest
        .ok_or("No verified package for this system.")?;
    let name = package();
    let response = get(&format!("{RELEASES}/download/v{requested}/{name}"), 600)?;
    let dir = cache.join("updates").join(&requested);
    fs::create_dir_all(&dir).map_err(|_| "Cannot create update folder.")?;
    let file = dir.join(name);
    let temp = dir.join(format!("{}.part", uuid::Uuid::new_v4()));
    let result = (|| {
        let out = File::create_new(&temp).map_err(|_| "Cannot save update.")?;
        copy_verified(response, out, &digest)?;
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

#[cfg(windows)]
fn launch(path: &Path, app: &tauri::AppHandle) -> Result<String, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: both arguments are NUL-terminated and valid for the call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("open"),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if result as isize <= 32 {
        return Err("Setup cancelled or unavailable.".into());
    }
    app.exit(0);
    Ok("Starting setup…".into())
}

#[cfg(not(windows))]
fn launch(path: &Path, _app: &tauri::AppHandle) -> Result<String, String> {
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
            return Ok("Updated. Restart KadooBerry to use the new version.".into());
        }
        let _ = fs::remove_file(staged);
        return Err(format!(
            "Cannot replace this AppImage. Verified update saved to {}",
            path.display()
        ));
    }
    let status = std::process::Command::new("xdg-open").arg(path).status();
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
pub async fn install_update(app: tauri::AppHandle, version: String) -> Result<String, String> {
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| "Cache unavailable.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let path = download(cache, version)?;
        launch(&path, &app)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
    fn rejects_incomplete_or_modified_downloads() {
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(copy_verified(&b"abc"[..], Vec::new(), digest).is_ok());
        assert!(copy_verified(&b"ab"[..], Vec::new(), digest).is_err());
    }
}
