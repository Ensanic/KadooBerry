//! Desktop `kadooberry://add?url=...` deep links.
//!
//! The browser launches a fresh process for a protocol link. When KadooBerry
//! is already running that process hands the link to the running instance
//! over an authenticated loopback socket and exits, so the import dialog
//! opens in the window the user already has. The link is only ever placed in
//! the import dialog; nothing is imported without the user confirming.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};
use tauri::{Emitter, Manager};

static PENDING: Mutex<Option<String>> = Mutex::new(None);

/// Unwraps `kadooberry://add?url=<subscription-or-config>` links, matching
/// the Android handler. Sealed `kadooberry://v1/...` links pass through.
pub fn unwrap(data: &str) -> String {
    let trimmed = data.trim();
    let Some(rest) = trimmed
        .get(.."kadooberry://".len())
        .filter(|prefix| prefix.eq_ignore_ascii_case("kadooberry://"))
        .map(|_| &trimmed["kadooberry://".len()..])
    else {
        return trimmed.to_owned();
    };
    let host = rest
        .split(['/', '?'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        host.as_str(),
        "add" | "import" | "subscribe" | "install-sub" | "subscription"
    ) {
        return trimmed.to_owned();
    }
    let Some(query) = rest.split_once('?').map(|(_, query)| query) else {
        return trimmed.to_owned();
    };
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key.eq_ignore_ascii_case("url") {
            let decoded = percent_encoding::percent_decode_str(value.replace('+', " ").as_str())
                .decode_utf8_lossy()
                .into_owned();
            if !decoded.trim().is_empty() {
                return decoded;
            }
        }
    }
    trimmed.to_owned()
}

/// The deep link this process was launched with, if any.
pub fn from_args() -> Option<String> {
    std::env::args().skip(1).find_map(|arg| {
        let lower = arg.to_ascii_lowercase();
        (lower.starts_with("kadooberry://add")
            || lower.starts_with("kadooberry://import")
            || lower.starts_with("kadooberry://subscribe")
            || lower.starts_with("kadooberry://install-sub")
            || lower.starts_with("kadooberry://subscription")
            || lower.starts_with("kadooberry://v1/"))
        .then(|| unwrap(&arg))
    })
}

pub fn set_pending(link: String) {
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some(link);
    }
}

#[tauri::command]
pub fn take_pending_import() -> Option<String> {
    PENDING.lock().ok().and_then(|mut pending| pending.take())
}

/// Shows the main window and asks the interface to open the import dialog.
pub fn deliver(app: &tauri::AppHandle, link: String) {
    set_pending(link);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.emit_to("main", "deep-link-import", ());
}

/// Where the running instance leaves its loopback address. This must match
/// the folder Tauri gives the app, so a protocol-launched process can find
/// the instance the user already has open.
fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .filter(|dir| dir.join("portable.flag").is_file())
    {
        return Some(dir.join("KadooBerryData"));
    }
    let identifier = "ir.kasra.kasrang";
    #[cfg(windows)]
    {
        return std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join(identifier));
    }
    #[cfg(target_os = "macos")]
    {
        return std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library/Application Support")
                .join(identifier)
        });
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        return match std::env::var_os("XDG_DATA_HOME") {
            Some(base) if !base.is_empty() => Some(PathBuf::from(base).join(identifier)),
            _ => std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".local/share").join(identifier)),
        };
    }
}

fn instance_file(folder: &std::path::Path) -> PathBuf {
    folder.join("instance.json")
}

/// Hands the link to the running instance. False means none answered, so
/// this process should start normally and open the import dialog itself.
pub fn forward_if_running(link: &str) -> bool {
    let Some(folder) = data_dir() else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(instance_file(&folder)) else {
        return false;
    };
    let Ok(info) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let (Some(port), Some(token)) = (
        info["port"].as_u64().and_then(|port| u16::try_from(port).ok()),
        info["token"].as_str(),
    ) else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    if writeln!(stream, "{token}").is_err() || writeln!(stream, "{link}").is_err() {
        return false;
    }
    let mut reply = String::new();
    stream
        .take(16)
        .read_to_string(&mut reply)
        .is_ok_and(|_| reply.trim() == "ok")
}

/// Starts listening for deep links from later protocol launches.
pub fn start_server(folder: &std::path::Path, app: tauri::AppHandle) {
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return;
    };
    let Ok(address) = listener.local_addr() else {
        return;
    };
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let info = serde_json::json!({"port": address.port(), "token": token});
    if std::fs::write(instance_file(folder), info.to_string()).is_err() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(
            instance_file(folder),
            std::fs::Permissions::from_mode(0o600),
        );
    }
    std::thread::Builder::new()
        .name("deep-link".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                if !stream
                    .peer_addr()
                    .is_ok_and(|peer| peer.ip().is_loopback())
                {
                    continue;
                }
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let Ok(mut reply) = stream.try_clone() else {
                    continue;
                };
                let mut lines = BufReader::new(stream.take(210_000)).lines();
                let (Some(Ok(sent)), Some(Ok(link))) = (lines.next(), lines.next()) else {
                    continue;
                };
                if sent != token || link.trim().is_empty() || link.len() > 200_000 {
                    continue;
                }
                let _ = writeln!(reply, "ok");
                deliver(&app, unwrap(&link));
            }
        })
        .ok();
}

/// Registers the `kadooberry://` scheme for this executable, so portable and
/// AppImage builds work too. Installers register it system-wide as well;
/// macOS reads it from the app bundle's Info.plist instead.
pub fn register_scheme() {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let exe = exe.display().to_string();
        let classes = RegKey::predef(HKEY_CURRENT_USER);
        let Ok((scheme, _)) = classes.create_subkey(r"Software\Classes\kadooberry") else {
            return;
        };
        let _ = scheme.set_value("", &"URL:KadooBerry Protocol");
        let _ = scheme.set_value("URL Protocol", &"");
        if let Ok((icon, _)) = scheme.create_subkey("DefaultIcon") {
            let _ = icon.set_value("", &format!("\"{exe}\",0"));
        }
        if let Ok((command, _)) = scheme.create_subkey(r"shell\open\command") {
            let _ = command.set_value("", &format!("\"{exe}\" \"%1\""));
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let base = match std::env::var_os("XDG_DATA_HOME") {
            Some(base) if !base.is_empty() => PathBuf::from(base),
            _ => PathBuf::from(home).join(".local/share"),
        };
        let folder = base.join("applications");
        if std::fs::create_dir_all(&folder).is_err() {
            return;
        }
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=KadooBerry\nName[fa]=کدوبری\n\
             Comment=Xray-core VPN client\nExec=\"{}\" %u\nIcon=kadooberry\n\
             Terminal=false\nCategories=Network;Utility;\nStartupWMClass=kadooberry\n\
             MimeType=x-scheme-handler/kadooberry;\n",
            exe.display()
        );
        let _ = std::fs::write(folder.join("kadooberry.desktop"), entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_subscription_deep_links() {
        let sub = "https://example.com/sub/abc?x=1&y=2";
        let encoded = "https%3A%2F%2Fexample.com%2Fsub%2Fabc%3Fx%3D1%26y%3D2";
        for host in ["add", "import", "subscribe", "install-sub", "subscription"] {
            assert_eq!(unwrap(&format!("kadooberry://{host}?url={encoded}")), sub);
        }
        assert_eq!(unwrap("KadooBerry://ADD?URL=https://example.com/sub"), "https://example.com/sub");
        // Sealed links and plain configs pass through untouched.
        assert_eq!(unwrap("kadooberry://v1/xyz"), "kadooberry://v1/xyz");
        assert_eq!(unwrap("vless://id@example.com:443#a"), "vless://id@example.com:443#a");
        assert_eq!(unwrap("kadooberry://add"), "kadooberry://add");
    }
}
