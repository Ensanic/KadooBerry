use crate::{logs::Level, subscriptions, Request, Shared};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    net::UdpSocket,
    time::{Duration, Instant, SystemTime},
};
use tauri::{
    menu::{Menu, MenuItem, Submenu},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

#[derive(Serialize)]
pub struct RunningApp {
    pub exe: String,
    pub title: String,
    pub windowed: bool,
    pub running: bool,
}

#[cfg(target_os = "windows")]
mod os {
    use super::RunningApp;
    use std::{
        collections::{BTreeMap, HashMap},
        path::Path,
    };
    use windows_sys::{
        core::BOOL,
        Win32::{
            Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM},
            Networking::WinInet::{
                InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
            },
            System::Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            UI::{
                Controls::Dialogs::{
                    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST,
                    OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
                },
                Shell::{IsUserAnAdmin, ShellExecuteW},
                WindowsAndMessaging::{
                    EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
                    IsWindowVisible,
                },
            },
        },
    };
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        RegKey,
    };

    unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return 1;
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if copied > 0 {
            let title = String::from_utf16_lossy(&buf[..copied as usize])
                .trim()
                .to_owned();
            if !title.is_empty() {
                let map = &mut *(lparam as *mut HashMap<u32, String>);
                map.entry(pid).or_insert(title);
            }
        }
        1
    }

    pub fn running_apps() -> Result<Vec<RunningApp>, String> {
        let mut titles: HashMap<u32, String> = HashMap::new();
        unsafe {
            EnumWindows(
                Some(collect_window),
                (&mut titles as *mut HashMap<u32, String>) as LPARAM,
            );
        }
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap == INVALID_HANDLE_VALUE {
            return Err("Could not list running applications.".into());
        }
        let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut by_exe: BTreeMap<String, RunningApp> = BTreeMap::new();
        unsafe {
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    let lower = exe.to_ascii_lowercase();
                    if lower.len() > 4
                        && lower.ends_with(".exe")
                        && lower != "kadooberry.exe"
                        && lower != "xray.exe"
                        && !exe
                            .chars()
                            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
                    {
                        let title = titles.get(&entry.th32ProcessID).cloned();
                        match by_exe.get_mut(&lower) {
                            Some(existing) => {
                                if !existing.windowed {
                                    if let Some(t) = title {
                                        existing.title = t;
                                        existing.windowed = true;
                                    }
                                }
                            }
                            None => {
                                let windowed = title.is_some();
                                let display =
                                    title.unwrap_or_else(|| exe[..exe.len() - 4].to_owned());
                                by_exe.insert(
                                    lower,
                                    RunningApp {
                                        exe,
                                        title: display,
                                        windowed,
                                        running: true,
                                    },
                                );
                            }
                        }
                    }
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        for (exe, title) in installed_apps() {
            by_exe
                .entry(exe.to_ascii_lowercase())
                .or_insert(RunningApp {
                    exe,
                    title,
                    windowed: false,
                    running: false,
                });
        }
        let mut apps: Vec<_> = by_exe.into_values().collect();
        apps.sort_by(|a, b| {
            b.windowed
                .cmp(&a.windowed)
                .then_with(|| {
                    a.title
                        .to_ascii_lowercase()
                        .cmp(&b.title.to_ascii_lowercase())
                })
                .then_with(|| a.exe.to_ascii_lowercase().cmp(&b.exe.to_ascii_lowercase()))
        });
        Ok(apps)
    }

    /// Installed programs that Windows knows the executable of, with their names.
    fn installed_apps() -> Vec<(String, String)> {
        let mut found = Vec::new();
        let mut add = |path: &str, title: Option<String>| {
            // Icons are written as "C:\\App\\app.exe",0 with either part optional.
            let path = path
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"');
            let name = path.rsplit('\\').next().unwrap_or("");
            let Some(stem) = name
                .len()
                .checked_sub(4)
                .and_then(|end| name.get(..end).filter(|_| name.is_char_boundary(end)))
            else {
                return;
            };
            let lower = name.to_ascii_lowercase();
            let helper = ["unins", "setup", "install", "msiexec", "kadooberry", "xray"]
                .iter()
                .any(|word| lower.contains(word));
            if lower.ends_with(".exe") && !stem.is_empty() && !helper {
                let title = title.unwrap_or_else(|| stem.to_owned());
                found.push((name.to_owned(), title));
            }
        };
        const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
        const UNINSTALL_32: &str =
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
        const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";
        // Uninstall entries carry a readable name, so they come first.
        for branch in [UNINSTALL, UNINSTALL_32, APP_PATHS] {
            for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
                let Ok(list) = RegKey::predef(root).open_subkey(branch) else {
                    continue;
                };
                for id in list.enum_keys().flatten() {
                    let Ok(entry) = list.open_subkey(&id) else {
                        continue;
                    };
                    if branch == APP_PATHS {
                        add(&id, None);
                    } else if let (Ok(icon), Ok(title)) = (
                        entry.get_value::<String, _>("DisplayIcon"),
                        entry.get_value::<String, _>("DisplayName"),
                    ) {
                        add(&icon, Some(title));
                    }
                }
            }
        }
        found
    }

    pub fn save_backup_file(data: &str) -> Result<bool, String> {
        let mut buffer = vec![0u16; 32768];
        for (out, ch) in buffer
            .iter_mut()
            .zip("KadooBerry-backup.json".encode_utf16())
        {
            *out = ch;
        }
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = windows_sys::w!("Encrypted backup (*.json)\0*.json\0");
        ofn.lpstrDefExt = windows_sys::w!("json");
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        ofn.Flags = OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
        if unsafe { GetSaveFileNameW(&mut ofn) } == 0 {
            if unsafe { CommDlgExtendedError() } != 0 {
                return Err("Could not open the save dialog.".into());
            }
            return Ok(false);
        }
        let end = buffer
            .iter()
            .position(|ch| *ch == 0)
            .ok_or("Invalid file path.")?;
        std::fs::write(String::from_utf16_lossy(&buffer[..end]), data)
            .map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn browse_app() -> Result<Option<String>, String> {
        let filter: Vec<u16> = "Applications (*.exe)\0*.exe\0All Files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title: Vec<u16> = "Select application\0".encode_utf16().collect();
        let mut file_buf = vec![0u16; 4096];
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok == 0 {
            return Ok(None);
        }
        let end = file_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(file_buf.len());
        let path = String::from_utf16_lossy(&file_buf[..end]);
        let name = Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Could not read executable name.")?
            .to_owned();
        if name.len() <= 4 || !name[name.len() - 4..].eq_ignore_ascii_case(".exe") {
            return Err("Select an .exe application file.".into());
        }
        Ok(Some(name))
    }

    pub fn startup(enabled: bool) -> Result<(), String> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .map_err(|e| e.to_string())?
            .0;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if enabled {
            key.set_value("KasraNG", &format!("\"{}\" --login", exe.display()))
                .map_err(|e| e.to_string())?;
        } else if let Err(e) = key.delete_value("KasraNG") {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.to_string());
            }
        }
        Ok(())
    }

    pub fn admin() -> bool {
        unsafe { IsUserAnAdmin() != 0 }
    }

    /// Windows elevates the whole app instead, see elevated_start.
    pub fn elevated_core(_: &Path, _: &Path) -> Result<std::process::Command, String> {
        Err("Restart KadooBerry as administrator.".into())
    }

    pub fn elevated_start(args: &str) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let path = exe.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let args = args.encode_utf16().chain([0]).collect::<Vec<_>>();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                windows_sys::w!("runas"),
                path.as_ptr(),
                args.as_ptr(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            Err("This needs administrator approval. Connection cancelled.".into())
        } else {
            Ok(())
        }
    }

    pub fn notify_proxy_change() {
        unsafe {
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_SETTINGS_CHANGED,
                std::ptr::null_mut(),
                0,
            );
            InternetSetOptionW(
                std::ptr::null_mut(),
                INTERNET_OPTION_REFRESH,
                std::ptr::null_mut(),
                0,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod os {
    use super::RunningApp;
    use std::{collections::BTreeMap, fs, path::Path, process::Command};

    /// Xray matches the name of the executable file. The kernel's own name for a process
    /// is cut to 15 characters and may be a thread's, so it often does not match.
    pub fn running_apps() -> Result<Vec<RunningApp>, String> {
        if cfg!(target_os = "macos") {
            let output = Command::new("/bin/ps")
                .args(["-ax", "-o", "comm="])
                .output()
                .map_err(|e| e.to_string())?;
            let mut apps = BTreeMap::new();
            for path in String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter(|s| s.contains(".app/Contents/MacOS/"))
            {
                let Some(name) = Path::new(path.trim()).file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                apps.insert(
                    name.to_owned(),
                    RunningApp {
                        exe: name.to_owned(),
                        title: name.to_owned(),
                        running: true,
                        windowed: true,
                    },
                );
            }
            return Ok(apps.into_values().collect());
        }
        let mut by_name: BTreeMap<String, RunningApp> = BTreeMap::new();
        let mut add = |exe: String, title: Option<String>, running: bool| {
            if matches!(exe.as_str(), "" | "kadooberry" | "xray") {
                return;
            }
            let app = by_name.entry(exe.clone()).or_insert_with(|| RunningApp {
                title: exe.clone(),
                exe,
                windowed: false,
                running: false,
            });
            app.running |= running;
            if let Some(title) = title.filter(|_| !app.windowed) {
                app.title = title;
                app.windowed = true;
            }
        };
        for (exe, title) in installed_apps() {
            add(exe, Some(title), false);
        }
        let entries = fs::read_dir("/proc").map_err(|e| e.to_string())?;
        for entry in entries.flatten() {
            let fname = entry.file_name();
            if !fname.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            // Kernel threads have no executable.
            let Ok(path) = fs::read_link(entry.path().join("exe")) else {
                continue;
            };
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            // Marks a program that was updated while running.
            add(name.trim_end_matches(" (deleted)").to_owned(), None, true);
        }
        let mut apps: Vec<_> = by_name.into_values().collect();
        apps.sort_by_key(|app| (!app.windowed, app.title.to_lowercase()));
        Ok(apps)
    }

    /// Programs in the application menu, with the name their process will have.
    fn installed_apps() -> Vec<(String, String)> {
        let var = |name: &str, fallback: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| fallback.to_owned())
        };
        let home = var("HOME", "/root");
        let mut folders = vec![var("XDG_DATA_HOME", &format!("{home}/.local/share"))];
        let shared = var("XDG_DATA_DIRS", "/usr/local/share:/usr/share");
        folders.extend(shared.split(':').map(str::to_owned));
        let mut found = Vec::new();
        for folder in folders {
            for file in fs::read_dir(Path::new(&folder).join("applications"))
                .into_iter()
                .flatten()
                .flatten()
            {
                if let Some(app) = fs::read_to_string(file.path())
                    .ok()
                    .and_then(|text| desktop_entry(&text))
                    .and_then(|(command, title)| Some((process_name(&command)?, title)))
                {
                    found.push(app);
                }
            }
        }
        found
    }

    /// The program and name of a visible menu entry.
    pub(super) fn desktop_entry(text: &str) -> Option<(String, String)> {
        let main = text.split_once("[Desktop Entry]")?.1;
        let main = main.split("\n[").next()?;
        let value = |key: &str| {
            main.lines().find_map(|line| {
                let (name, value) = line.split_once('=')?;
                (name.trim() == key).then(|| value.trim())
            })
        };
        let hidden = |key| value(key) == Some("true");
        if value("Type") != Some("Application") || hidden("NoDisplay") || hidden("Terminal") {
            return None;
        }
        let command = value("Exec")?
            .split_whitespace()
            .map(|word| word.trim_matches('"'))
            .find(|word| *word != "env" && !word.contains('='))?;
        Some((command.to_owned(), value("Name")?.to_owned()))
    }

    /// None for scripts and app stores' launchers, as the process then has another name.
    fn process_name(command: &str) -> Option<String> {
        let path = if command.contains('/') {
            fs::canonicalize(command).ok()
        } else {
            std::env::split_paths(&std::env::var_os("PATH")?)
                .find_map(|folder| fs::canonicalize(folder.join(command)).ok())
        }?;
        let mut start = [0; 4];
        std::io::Read::read_exact(&mut fs::File::open(&path).ok()?, &mut start).ok()?;
        let name = path.file_name()?.to_str()?;
        (&start == b"\x7fELF" && !matches!(name, "flatpak" | "snap")).then(|| name.to_owned())
    }

    fn run_dialog(args_zenity: &[&str], args_kdialog: &[&str]) -> Result<Option<String>, String> {
        if let Ok(out) = Command::new("zenity").args(args_zenity).output() {
            if out.status.success() {
                let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                return Ok((!path.is_empty()).then_some(path));
            }
            return Ok(None);
        }
        if let Ok(out) = Command::new("kdialog").args(args_kdialog).output() {
            if out.status.success() {
                let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                return Ok((!path.is_empty()).then_some(path));
            }
            return Ok(None);
        }
        Err("Install zenity or kdialog to use file dialogs.".into())
    }

    pub fn save_backup_file(data: &str) -> Result<bool, String> {
        if cfg!(target_os = "macos") {
            let reply=Command::new("/usr/bin/osascript").args(["-e",r#"POSIX path of (choose file name with prompt "Save encrypted backup" default name "KadooBerry-backup.json")"#]).output().map_err(|e|e.to_string())?;
            if !reply.status.success() {
                return Ok(false);
            }
            fs::write(String::from_utf8_lossy(&reply.stdout).trim(), data)
                .map_err(|e| e.to_string())?;
            return Ok(true);
        }
        let Some(path) = run_dialog(
            &[
                "--file-selection",
                "--save",
                "--confirm-overwrite",
                "--filename=KadooBerry-backup.json",
            ],
            &["--getsavefilename", "KadooBerry-backup.json", "*.json"],
        )?
        else {
            return Ok(false);
        };
        fs::write(path, data).map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn browse_app() -> Result<Option<String>, String> {
        let Some(path) = run_dialog(
            &["--file-selection", "--title=Select application"],
            &["--getopenfilename", "/usr/bin"],
        )?
        else {
            return Ok(None);
        };
        let name = Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Could not read executable name.")?
            .to_owned();
        Ok(Some(name))
    }

    pub fn startup(enabled: bool) -> Result<(), String> {
        if cfg!(target_os = "macos") {
            let dir =
                std::path::PathBuf::from(std::env::var_os("HOME").ok_or("Missing home directory")?)
                    .join("Library/LaunchAgents");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = dir.join("com.kadooberry.login.plist");
            if enabled {
                let path = std::env::current_exe().map_err(|e| e.to_string())?;
                let status = Command::new("/usr/bin/plutil")
                    .args(["-create", "xml1"])
                    .arg(&file)
                    .status()
                    .map_err(|e| e.to_string())?;
                if !status.success() {
                    return Err("Could not create login item".into());
                }
                for args in [
                    vec!["Label", "-string", "com.kadooberry.login"],
                    vec!["ProgramArguments", "-array"],
                    vec![
                        "ProgramArguments.0",
                        "-string",
                        path.to_str().ok_or("Invalid path")?,
                    ],
                    vec!["RunAtLoad", "-bool", "true"],
                ] {
                    if !Command::new("/usr/bin/plutil")
                        .arg("-insert")
                        .args(args)
                        .arg(&file)
                        .status()
                        .map_err(|e| e.to_string())?
                        .success()
                    {
                        return Err("Could not create login item".into());
                    }
                }
            } else if file.exists() {
                fs::remove_file(file).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        let home = std::env::var("HOME").map_err(|_| "HOME not set.")?;
        let dir = Path::new(&home).join(".config/autostart");
        let file = dir.join("kadooberry.desktop");
        let legacy = dir.join("kasrang.desktop");
        if enabled {
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let exe = std::env::var_os("APPIMAGE")
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_file())
                .map(Ok)
                .unwrap_or_else(std::env::current_exe)
                .map_err(|e| e.to_string())?;
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=KadooBerry\nExec=\"{}\" --login\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            fs::write(file, content).map_err(|e| e.to_string())?;
            if legacy.exists() {
                let _ = fs::remove_file(legacy);
            }
        } else {
            if file.exists() {
                let _ = fs::remove_file(file);
            }
            if legacy.exists() {
                let _ = fs::remove_file(legacy);
            }
        }
        Ok(())
    }

    pub fn admin() -> bool {
        fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Uid:"))
                    .and_then(|l| l.split_whitespace().nth(2))
                    .map(|euid| euid == "0")
            })
            .unwrap_or(false)
    }

    /// Whether systemd-resolved can be pointed at the TUN.
    pub fn resolved() -> bool {
        Command::new("resolvectl")
            .arg("status")
            .output()
            .is_ok_and(|out| out.status.success())
    }

    fn has_command(name: &str) -> bool {
        if name.contains('/') {
            return Path::new(name).is_file();
        }
        std::env::var_os("PATH").is_some_and(|paths| {
            std::env::split_paths(&paths).any(|dir| dir.join(name).is_file())
        })
    }

    /// Copy a helper binary out of an AppImage FUSE mount so root can execute it.
    /// User-mounted FUSE filesystems without `allow_other` deny access even to uid 0.
    pub fn stage_for_root(folder: &Path, binary: &Path) -> Result<std::path::PathBuf, String> {
        let in_appimage = std::env::var_os("APPIMAGE").is_some()
            || binary.to_string_lossy().contains("/.mount_");
        if !in_appimage {
            return Ok(binary.to_path_buf());
        }
        let name = binary.file_name().ok_or("Invalid helper binary path.")?;
        let dir = folder.join("bin");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let target = dir.join(name);
        let src_meta = fs::metadata(binary).map_err(|e| e.to_string())?;
        let needs_copy = match fs::metadata(&target) {
            Ok(dst_meta) => dst_meta.len() != src_meta.len(),
            Err(_) => true,
        };
        if needs_copy {
            let temp = dir.join(format!("{}.new", uuid::Uuid::new_v4()));
            fs::copy(binary, &temp).map_err(|e| e.to_string())?;
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
            fs::rename(&temp, &target).map_err(|e| e.to_string())?;
        }
        Ok(target)
    }

    /// Locate or generate a graphical askpass helper for `sudo -A` fallback.
    pub(super) fn askpass_helper(folder: &Path) -> Option<std::path::PathBuf> {
        if let Some(existing) = std::env::var_os("SUDO_ASKPASS") {
            let path = std::path::PathBuf::from(existing);
            if path.is_file() {
                return Some(path);
            }
        }
        let script = if has_command("kdialog") {
            Some("#!/bin/sh\nexec kdialog --title KadooBerry --password \"Administrator password is required for KadooBerry:\"\n")
        } else if has_command("zenity") {
            Some("#!/bin/sh\nexec zenity --password --title=KadooBerry\n")
        } else if has_command("yad") {
            Some("#!/bin/sh\nexec yad --entry --hide-text --title=KadooBerry --text=\"Administrator password:\"\n")
        } else if has_command("wofi") && std::env::var_os("WAYLAND_DISPLAY").is_some() {
            Some("#!/bin/sh\nexec wofi --dmenu --password -p \"KadooBerry password\"\n")
        } else if has_command("rofi") {
            Some("#!/bin/sh\nexec rofi -dmenu -password -p \"KadooBerry password\"\n")
        } else {
            None
        };
        if let Some(body) = script {
            let _ = fs::create_dir_all(folder);
            let path = folder.join("askpass.sh");
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            if let Ok(mut file) = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o700)
                .open(&path)
            {
                use std::io::Write;
                if file.write_all(body.as_bytes()).is_ok()
                    && fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).is_ok()
                {
                    return Some(path);
                }
            }
        }
        for candidate in [
            "/usr/lib/ssh/ssh-askpass",
            "/usr/lib/openssh/gnome-ssh-askpass",
            "/usr/libexec/openssh/gnome-ssh-askpass",
            "/usr/bin/ksshaskpass",
            "/usr/bin/lxqt-openssh-askpass",
            "/usr/bin/x11-ssh-askpass",
        ] {
            let path = Path::new(candidate);
            if path.is_file() {
                return Some(path.to_path_buf());
            }
        }
        None
    }

    /// Build ordered root-escalation commands (`pkexec`, then `sudo -A` fallback).
    pub fn elevated_commands<I, S>(folder: &Path, program: &str, args: I) -> Result<Vec<Command>, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        let args: Vec<std::ffi::OsString> = args
            .into_iter()
            .map(|a| a.as_ref().to_os_string())
            .collect();
        let mut commands = Vec::new();
        if has_command("pkexec") {
            let mut cmd = Command::new("pkexec");
            cmd.arg(program).args(&args);
            commands.push(cmd);
        }
        if has_command("sudo") {
            if let Some(askpass) = askpass_helper(folder) {
                let mut cmd = Command::new("sudo");
                cmd.args(["-A", "--"])
                    .arg(program)
                    .args(&args)
                    .env("SUDO_ASKPASS", askpass);
                commands.push(cmd);
            } else if Command::new("sudo")
                .args(["-n", "true"])
                .status()
                .is_ok_and(|s| s.success())
            {
                let mut cmd = Command::new("sudo");
                cmd.args(["-n", "--"]).arg(program).args(&args);
                commands.push(cmd);
            }
        }
        if commands.is_empty() {
            return Err(
                "TUN mode requires root privileges. Install polkit (pkexec) or sudo with zenity/kdialog."
                    .into(),
            );
        }
        Ok(commands)
    }

    /// Run only the core as root with a config file path (DNS-only mode).
    pub fn elevated_dns_commands(
        folder: &Path,
        xray: &Path,
        config: &Path,
    ) -> Result<Vec<Command>, String> {
        let xray = stage_for_root(folder, xray)?;
        elevated_commands(
            folder,
            "/bin/sh",
            [
                std::ffi::OsStr::new("-c"),
                std::ffi::OsStr::new(CORE_WATCH),
                std::ffi::OsStr::new("kadooberry-dns"),
                xray.as_os_str(),
                config.as_os_str(),
            ],
        )
    }

    /// Run only the core as root, reading its compact JSON config from stdin line 1
    /// and stopping cleanly when the app closes stdin or exits.
    pub fn elevated_tun_commands(
        folder: &Path,
        xray: &Path,
        assets: &Path,
    ) -> Result<Vec<Command>, String> {
        let xray = stage_for_root(folder, xray)?;
        elevated_commands(
            folder,
            "/bin/sh",
            [
                std::ffi::OsStr::new("-c"),
                std::ffi::OsStr::new(CORE_WATCH_STDIN),
                std::ffi::OsStr::new("kadooberry-tun"),
                xray.as_os_str(),
                assets.as_os_str(),
            ],
        )
    }

    /// Run a root shell script (e.g. nftables Kill Switch) via pkexec or sudo -A.
    pub fn elevated_sh_commands(
        folder: &Path,
        script: &str,
        name: &str,
        arg: &str,
    ) -> Result<Vec<Command>, String> {
        elevated_commands(
            folder,
            "/bin/sh",
            [
                std::ffi::OsStr::new("-c"),
                std::ffi::OsStr::new(script),
                std::ffi::OsStr::new(name),
                std::ffi::OsStr::new(arg),
            ],
        )
    }

    /// Run a helper binary (e.g. kb-transport for TUIC TUN) as root.
    pub fn elevated_binary_commands(folder: &Path, bin: &Path) -> Result<Vec<Command>, String> {
        let bin = stage_for_root(folder, bin)?;
        elevated_commands(
            folder,
            "/bin/sh",
            [
                std::ffi::OsStr::new("-c"),
                std::ffi::OsStr::new("exec \"$1\""),
                std::ffi::OsStr::new("kadooberry-transport"),
                bin.as_os_str(),
            ],
        )
    }

    pub(super) const CORE_WATCH: &str = r#"exec 3<&0
"$1" run -format json -c "$2" 3<&- &
core=$!
{ cat <&3 >/dev/null; kill -TERM "$core" 2>/dev/null; } >/dev/null 2>&1 &
watch=$!
wait "$core"
code=$?
kill "$watch" 2>/dev/null
exit "$code""#;

    pub(super) const CORE_WATCH_STDIN: &str = r#"umask 077
exec 3<&0
dir=/dev/shm
[ -d "$dir" ] && [ -w "$dir" ] || dir=/tmp
cfg=$(mktemp "$dir/kadooberry-XXXXXX.json") || exit 1
trap 'rm -f "$cfg"' EXIT HUP INT TERM
IFS= read -r line <&3 || exit 1
printf '%s' "$line" > "$cfg"
XRAY_LOCATION_ASSET="$2" "$1" run -format json -c "$cfg" 3<&- &
core=$!
(sleep 3; rm -f "$cfg") >/dev/null 2>&1 3<&- &
{ cat <&3 >/dev/null; kill -TERM "$core" 2>/dev/null; } >/dev/null 2>&1 &
watch=$!
wait "$core"
code=$?
kill "$watch" 2>/dev/null
rm -f "$cfg"
exit "$code""#;

    #[allow(dead_code)]
    pub fn elevated_core(xray: &Path, config: &Path) -> Result<Command, String> {
        let mut cmd = Command::new("pkexec");
        cmd.args(["/bin/sh", "-c", CORE_WATCH, "kadooberry-dns"])
            .args([xray, config]);
        Ok(cmd)
    }

    pub fn elevated_start(args: &str) -> Result<(), String> {
        if cfg!(target_os = "macos") {
            return Err("Select Local proxy on macOS.".into());
        }
        let exe = std::env::var_os("APPIMAGE")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_file())
            .map(Ok)
            .unwrap_or_else(std::env::current_exe)
            .map_err(|e| e.to_string())?;
        let mut cmd = Command::new("pkexec");
        cmd.arg("env");
        for var in [
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "XAUTHORITY",
            "DBUS_SESSION_BUS_ADDRESS",
            "XDG_RUNTIME_DIR",
        ] {
            if let Ok(val) = std::env::var(var) {
                cmd.arg(format!("{var}={val}"));
            }
        }
        cmd.arg(exe).args(args.split_whitespace());
        cmd.spawn()
            .map_err(|_| "TUN requires root privileges (pkexec).".to_owned())?;
        Ok(())
    }
}

pub use crate::proxy::SystemProxy;
#[cfg(windows)]
pub use os::{elevated_core, notify_proxy_change};
#[cfg(not(target_os = "windows"))]
pub use os::{
    elevated_binary_commands, elevated_dns_commands, elevated_sh_commands, elevated_tun_commands,
    resolved,
};
pub use os::{admin, browse_app, elevated_start, running_apps, save_backup_file, startup};

/// Open a page in the default browser. The app shows the address too, in case this fails.
pub fn browse(url: &str) {
    // Explorer hands the page to the user's own session, even from an elevated app.
    #[cfg(target_os = "windows")]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("/usr/bin/open");
    #[cfg(target_os = "linux")]
    let mut command = {
        // pkexec runs the app as root for TUN, where browsers refuse to start.
        let user = std::env::var("PKEXEC_UID").ok().and_then(|uid| {
            let users = std::fs::read_to_string("/etc/passwd").ok()?;
            let fields: Vec<_> = users
                .lines()
                .map(|line| line.split(':').collect::<Vec<_>>())
                .find(|fields| fields.len() > 5 && fields[2] == uid)?;
            let mut command = std::process::Command::new("setpriv");
            command
                .args(["--reuid", &uid, "--regid", fields[3], "--init-groups"])
                .arg("xdg-open")
                .env("HOME", fields[5]);
            Some(command)
        });
        user.unwrap_or_else(|| std::process::Command::new("xdg-open"))
    };
    if let Ok(mut child) = command.arg(url).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

// Tauri exposes physical coordinates. Keep the title bar reachable after
// docking, display rotation or a change of scale, including negative origins.
fn recover_position(win: &tauri::WebviewWindow) {
    if win.is_maximized().unwrap_or(false) || win.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(pos), Ok(size), Ok(monitors)) = (
        win.outer_position(),
        win.outer_size(),
        win.available_monitors(),
    ) else {
        return;
    };
    let (x, y) = (i64::from(pos.x), i64::from(pos.y));
    if monitors.iter().any(|monitor| {
        let area = monitor.work_area();
        let (left, top) = (i64::from(area.position.x), i64::from(area.position.y));
        let grip = (48.0 * monitor.scale_factor()).round() as i64;
        y >= top
            && y + grip <= top + i64::from(area.size.height)
            && x + grip <= left + i64::from(area.size.width)
            && x + i64::from(size.width) >= left + grip
    }) {
        return;
    }
    if let Ok(Some(screen)) = win.primary_monitor() {
        let area = screen.work_area();
        let x = area.position.x + (area.size.width.saturating_sub(size.width) / 2) as i32;
        let y = area.position.y + (area.size.height.saturating_sub(size.height) / 2) as i32;
        let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        recover_position(&window);
        if let Some(mini) = app.get_webview_window("mini") {
            recover_position(&mini);
        }
        let _ = window.set_focus();
    }
}

/// Tray entries with their English text, so the menu can follow the app language.
struct TrayMenu(Vec<(MenuItem<tauri::Wry>, &'static str)>);

/// Same dictionary as the window. The English text is the key.
fn persian(text: &str) -> String {
    use std::{collections::HashMap, sync::LazyLock};
    static BOOK: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../web/i18n/fa.json")).unwrap_or_default()
    });
    BOOK.get(text).cloned().unwrap_or_else(|| text.to_owned())
}

static PERSIAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The language of the interface, for a page that opens outside it.
pub fn language() -> &'static str {
    if PERSIAN.load(std::sync::atomic::Ordering::Relaxed) {
        "fa"
    } else {
        "en"
    }
}

pub fn set_language(app: &AppHandle, use_persian: bool, choice: Option<&str>) {
    PERSIAN.store(use_persian, std::sync::atomic::Ordering::Relaxed);
    let persian_icon = match choice {
        Some("fa") => true,
        Some("en") => false,
        _ => use_persian,
    };
    let logo = if persian_icon {
        Some(tauri::include_image!("icons/icon-fa.png"))
    } else {
        app.default_window_icon().cloned()
    };
    if let Some(logo) = logo {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_icon(logo.clone());
        }
        if let Some(mini) = app.get_webview_window("mini") {
            let _ = mini.set_icon(logo.clone());
        }
        if let Some(tray) = app.tray_by_id("main") {
            let _ = tray.set_icon(Some(logo));
            let _ = tray.set_tooltip(Some(if use_persian {
                persian("KadooBerry")
            } else {
                "KadooBerry".to_owned()
            }));
        }
    }
    let Some(menu) = app.try_state::<TrayMenu>() else {
        return;
    };
    for (item, text) in &menu.0 {
        let _ = item.set_text(if use_persian {
            persian(text)
        } else {
            (*text).to_owned()
        });
    }
}

struct Picks(Submenu<tauri::Wry>);
pub(crate) static PRIVATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub(crate) fn private_session() -> bool {
    PRIVATE.load(std::sync::atomic::Ordering::Acquire)
}

#[tauri::command]
pub fn tray_privacy(hidden: bool, state: tauri::State<'_, crate::Shared>) {
    if let Ok(client) = state.lock() {
        PRIVATE.store(hidden, std::sync::atomic::Ordering::Release);
        client
            .engine
            .set_private(hidden || client.profile.preferences.no_history);
        client
            .resolver
            .set_private(hidden || client.profile.preferences.no_history);
        client.discord.sync(&client.profile, &client.engine);
    }
}

fn refresh_tray(app: &AppHandle, servers: &[(String, String)]) -> tauri::Result<()> {
    let Some(picks) = app.try_state::<Picks>() else {
        return Ok(());
    };
    let menu = &picks.0;
    for item in menu.items()? {
        menu.remove(&item)?;
    }
    menu.set_text(if language() == "fa" {
        persian("Servers")
    } else {
        "Servers".to_string()
    })?;
    for (id, name) in servers {
        let label = name
            .chars()
            .filter(|c| !c.is_control())
            .take(56)
            .collect::<String>()
            .replace('&', "&&");
        let item = MenuItem::with_id(app, format!("choose-{id}"), label, true, None::<&str>)?;
        menu.append(&item)?;
    }
    menu.set_enabled(!servers.is_empty())
}

#[cfg(windows)]
fn hotkeys(state: Shared) {
    use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
    std::thread::spawn(move || {
        let mut registered = false;
        loop {
            std::thread::sleep(Duration::from_millis(if registered { 100 } else { 750 }));
            let Ok(mut client) = state.try_lock() else {
                continue;
            };
            let enabled = client.profile.preferences.hotkeys;
            // Only reserved hotkey messages sent to this private thread are consumed.
            unsafe {
                if registered != enabled {
                    let mut ok = true;
                    for id in 1..=3 {
                        if enabled {
                            ok &= RegisterHotKey(
                                std::ptr::null_mut(),
                                id,
                                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                                VK_F9 as u32 + id as u32 - 1,
                            ) != 0;
                        } else {
                            UnregisterHotKey(std::ptr::null_mut(), id);
                        }
                    }
                    if !ok {
                        client
                            .engine
                            .report(Level::Warning, "Some keyboard shortcuts are in use".into());
                    }
                    registered = enabled;
                }
                let mut msg = MSG::default();
                while PeekMessageW(
                    &mut msg,
                    std::ptr::null_mut(),
                    WM_HOTKEY,
                    WM_HOTKEY,
                    PM_REMOVE,
                ) != 0
                {
                    if !enabled || private_session() {
                        continue;
                    }
                    let request = match msg.wParam {
                        1 if !client.engine.running() => Request::Connect,
                        2 => Request::Disconnect,
                        3 => {
                            let list = &client.profile.servers;
                            if list.len() < 2 {
                                continue;
                            }
                            let index = list
                                .iter()
                                .position(|s| Some(&s.id) == client.profile.selected.as_ref())
                                .map_or(0, |n| (n + 1) % list.len());
                            Request::Select {
                                id: list[index].id.clone(),
                            }
                        }
                        _ => continue,
                    };
                    if let Err(e) = client.execute(request) {
                        client.engine.report(Level::Error, e);
                    }
                }
            }
        }
    });
}

pub fn tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open KadooBerry", true, None::<&str>)?;
    let connect = MenuItem::with_id(app, "connect", "Connect / Resume", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Disconnect", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Quit KadooBerry", true, None::<&str>)?;
    let picks = Submenu::new(app, "Servers", false)?;
    let menu = Menu::with_items(app, &[&show, &picks, &connect, &pause, &stop, &exit])?;
    app.manage(Picks(picks));
    app.manage(TrayMenu(vec![
        (show, "Open KadooBerry"),
        (connect, "Connect / Resume"),
        (pause, "Pause"),
        (stop, "Disconnect"),
        (exit, "Quit KadooBerry"),
    ]));
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("KadooBerry")
        .menu(&menu)
        .on_menu_event(|app, event| {
            let req = match event.id.as_ref() {
                "show" => return open(app),
                "exit" => return app.exit(0),
                "connect" => Request::Connect,
                "stop" => Request::Disconnect,
                "pause" => Request::Pause,
                key if key.starts_with("choose-")
                    && !PRIVATE.load(std::sync::atomic::Ordering::Relaxed) =>
                {
                    Request::Select {
                        id: key[7..].to_owned(),
                    }
                }
                _ => return,
            };
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let state = app.state::<Shared>();
                let Ok(mut client) = state.lock() else { return };
                if matches!(req, Request::Connect) && client.engine.running() {
                    return;
                }
                if let Err(error) = client.execute(req) {
                    client.engine.report(Level::Error, error);
                    open(&app);
                }
            });
        })
        .build(app)?;
    Ok(())
}

fn is_tun_ip(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, c, d] = ip.octets();
    a == 172 && b == 19 && c == 0 && d <= 3
}

fn lan_rank(ip: std::net::Ipv4Addr) -> u8 {
    match ip.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        [172, 16..=31, ..] => 2,
        _ => 3,
    }
}

#[cfg(not(target_os = "windows"))]
fn interface_lan_ip() -> Option<std::net::Ipv4Addr> {
    use std::ffi::CStr;
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs allocates a linked list freed by freeifaddrs below.
    if unsafe { libc::getifaddrs(&mut list) } != 0 || list.is_null() {
        return None;
    }
    let mut best: Option<std::net::Ipv4Addr> = None;
    let mut cur = list;
    while !cur.is_null() {
        // SAFETY: cur is a valid node in the list returned by getifaddrs.
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        let flags = ifa.ifa_flags as i32;
        if (flags & libc::IFF_UP) == 0
            || (flags & libc::IFF_LOOPBACK) != 0
            || (flags & libc::IFF_POINTOPOINT) != 0
            || ifa.ifa_addr.is_null()
        {
            continue;
        }
        // SAFETY: ifa_addr is non-null; check sa_family before reading sockaddr_in.
        if unsafe { (*ifa.ifa_addr).sa_family as i32 } != libc::AF_INET {
            continue;
        }
        let name = if ifa.ifa_name.is_null() {
            ""
        } else {
            unsafe { CStr::from_ptr(ifa.ifa_name) }
                .to_str()
                .unwrap_or("")
        };
        if ["tun", "utun", "kasrang", "wg", "tailscale", "docker", "veth", "br-"]
            .iter()
            .any(|p| name.starts_with(p))
        {
            continue;
        }
        let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
        let ip = std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
        if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || is_tun_ip(ip) {
            continue;
        }
        if best.is_none_or(|prev| lan_rank(ip) < lan_rank(prev)) {
            best = Some(ip);
        }
    }
    unsafe { libc::freeifaddrs(list) };
    best
}

#[cfg(target_os = "windows")]
fn interface_lan_ip() -> Option<std::net::Ipv4Addr> {
    use std::net::ToSocketAddrs;
    let host = std::env::var("COMPUTERNAME").ok()?;
    let mut best: Option<std::net::Ipv4Addr> = None;
    if let Ok(addrs) = (host.as_str(), 0).to_socket_addrs() {
        for addr in addrs {
            if let std::net::IpAddr::V4(ip) = addr.ip() {
                if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || is_tun_ip(ip) {
                    continue;
                }
                if best.is_none_or(|prev| lan_rank(ip) < lan_rank(prev)) {
                    best = Some(ip);
                }
            }
        }
    }
    best
}

pub fn lan_info(port: u16) -> Value {
    let route_ip = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("1.1.1.1:80")?;
            s.local_addr()
        })
        .ok()
        .and_then(|addr| match addr.ip() {
            std::net::IpAddr::V4(ip)
                if !ip.is_loopback() && !ip.is_link_local() && !is_tun_ip(ip) =>
            {
                Some(ip)
            }
            _ => None,
        });
    let ip = route_ip
        .or_else(interface_lan_ip)
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_owned());
    let http_port = port.saturating_add(1);
    json!({
        "ip": ip,
        "socksPort": port,
        "httpPort": http_port,
        "socksUrl": format!("socks5://{ip}:{port}"),
        "httpUrl": format!("http://{ip}:{http_port}"),
    })
}

pub fn toggle_mini_window(app: &AppHandle, show: Option<bool>) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("mini") {
        let should_show = show.unwrap_or_else(|| !win.is_visible().unwrap_or(false));
        if should_show {
            recover_position(&win);
            let _ = win.show();
            let _ = win.set_focus();
        } else {
            let _ = win.hide();
        }
        return Ok(should_show);
    }
    if show == Some(false) {
        return Ok(false);
    }
    let url = tauri::WebviewUrl::App("mini.html".into());
    let mini = tauri::WebviewWindowBuilder::new(app, "mini", url)
        .title("KadooBerry Mini")
        .inner_size(324.0, 238.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .background_color(tauri::window::Color(20, 23, 40, 255))
        .build()
        .map_err(|e| e.to_string())?;
    if let Some(main) = app.get_webview_window("main") {
        if let Ok(Some(screen)) = main.current_monitor() {
            let area = screen.work_area();
            if let Ok(size) = mini.outer_size() {
                let inset = (16.0 * screen.scale_factor()).round() as u32;
                let x = area.position.x + area.size.width.saturating_sub(size.width + inset) as i32;
                let y =
                    area.position.y + area.size.height.saturating_sub(size.height + inset) as i32;
                let _ = mini.set_position(tauri::PhysicalPosition::new(x, y));
            }
        }
    }
    recover_position(&mini);
    Ok(true)
}

pub fn monitor(state: Shared, startup: bool, dns: Option<String>) {
    #[cfg(windows)]
    hotkeys(state.clone());
    std::thread::spawn(move || {
        let mut last_tray = None;
        if startup {
            if let Ok(mut client) = state.lock() {
                if client.profile.selected.is_some() {
                    client.start_unattended();
                }
            }
        }
        if let Some(id) = dns {
            if let Ok(mut client) = state.lock() {
                if let Err(e) = client.start_dns(&id) {
                    client.engine.report(Level::Error, e);
                }
            }
        }
        let mut refresh_worker: Option<std::thread::JoinHandle<()>> = None;
        let mut last_attempt = std::collections::HashMap::<String, Instant>::new();
        let mut last_tick = SystemTime::now();
        let mut ticks: u64 = 0;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            ticks = ticks.wrapping_add(1);
            let updates = state.lock().ok().and_then(|client| {
                let visible = client.profile.preferences.tray_servers
                    && !PRIVATE.load(std::sync::atomic::Ordering::Relaxed);
                let key = (client.revision, visible, language());
                if last_tray == Some(key) {
                    return None;
                }
                last_tray = Some(key);
                let mut servers = Vec::new();
                if visible {
                    for favorite in [true, false] {
                        servers.extend(
                            client
                                .profile
                                .servers
                                .iter()
                                .filter(|s| s.favorite == favorite)
                                .take(12 - servers.len())
                                .map(|s| (s.id.clone(), s.name.clone())),
                        );
                    }
                }
                Some((client.app.clone(), servers))
            });
            if let Some((app, items)) = updates {
                let _ = refresh_tray(&app, &items);
            }
            // The clock jumps ahead when the computer wakes up.
            let woke_up = last_tick
                .elapsed()
                .is_ok_and(|gap| gap > Duration::from_secs(10));
            last_tick = SystemTime::now();
            let (check, due_subs) = {
                let Ok(mut client) = state.lock() else { break };
                if client.engine.due_auto_resume() {
                    client.record_timeline("resumed", "Temporary pause ended");
                    client.start_unattended();
                }
                // Drive the timer and process checks even while the webview is hidden.
                let check = client.tick(Instant::now(), woke_up).map(|probe| {
                    let url = client.profile.preferences.ping_url.clone();
                    (probe, url)
                });
                if client.engine.running() && ticks % 2 == 0 {
                    let _ = client.sample_traffic_and_budget();
                }
                client.discord.sync(&client.profile, &client.engine);
                let prefs = &client.profile.preferences;
                let mut subs = Vec::new();
                if prefs.sub_auto_refresh_hours > 0
                    && !prefs.ultra_low_usage
                    && (ticks == 1 || ticks % 60 == 0 || woke_up)
                    && refresh_worker
                        .as_ref()
                        .is_none_or(|worker| worker.is_finished())
                {
                    let now = crate::features::now_ms();
                    last_attempt
                        .retain(|group, _| client.profile.subscriptions.contains_key(group));
                    for (group, url) in &client.profile.subscriptions {
                        if subscriptions::refresh_due(&client.profile, group, now)
                            && last_attempt
                                .get(group)
                                .is_none_or(|time| time.elapsed() >= Duration::from_secs(900))
                        {
                            last_attempt.insert(group.clone(), Instant::now());
                            subs.push((
                                group.clone(),
                                url.clone(),
                                subscriptions::checkpoint(&client.profile, group),
                            ));
                        }
                    }
                }
                (check, subs)
            };
            if let Some((probe, url)) = check {
                let state = state.clone();
                std::thread::spawn(move || {
                    let ok = probe.tunnel.works(&url);
                    if let Ok(mut client) = state.lock() {
                        client.checked(probe.session, ok, Instant::now());
                    }
                });
            }
            // A slow provider must not suspend connection health, budgets or timers.
            if !due_subs.is_empty() {
                let state = state.clone();
                refresh_worker = Some(std::thread::spawn(move || {
                    for (group, url, checkpoint) in due_subs {
                        let due = state.lock().is_ok_and(|client| {
                            client.profile.subscriptions.get(&group) == Some(&url)
                                && subscriptions::refresh_due(
                                    &client.profile,
                                    &group,
                                    crate::features::now_ms(),
                                )
                        });
                        if !due {
                            continue;
                        }
                        if let Ok(import) = subscriptions::prepare(&url, &group) {
                            if let Ok(mut client) = state.lock() {
                                if client
                                    .execute(Request::Refreshed {
                                        import,
                                        url,
                                        checkpoint,
                                    })
                                    .is_ok()
                                {
                                    client
                                        .engine
                                        .record(format!("Auto-refreshed subscription {group}"));
                                }
                            }
                        }
                    }
                }));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn elevated_core_follows_the_app_and_its_own_exit() {
        use std::process::{Command, Stdio};
        let run = |core: &str| {
            let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            std::fs::write(&path, core).unwrap();
            // sh runs this script in place of Xray, ignoring the core's own arguments.
            let mut child = Command::new("/bin/sh")
                .args(["-c", &os::CORE_WATCH.replace("\"$1\"", "sh \"$1\""), "test"])
                .args([&path, &path])
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            let stdin = child.stdin.take();
            (child, stdin, path)
        };
        let (mut child, _open, path) = run("exit 7");
        assert_eq!(child.wait().unwrap().code(), Some(7));
        let _ = std::fs::remove_file(path);
        let (mut child, stdin, path) = run("exec sleep 30");
        std::thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none());
        drop(stdin);
        let start = Instant::now();
        child.wait().unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_file(path);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn elevated_tun_core_watch_reads_stdin_config_and_stops_on_eof() {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let captured = dir.join("captured.json");
        let fake_core = dir.join("fake-xray.sh");
        // Record the config file and XRAY_LOCATION_ASSET passed by CORE_WATCH_STDIN, then wait.
        std::fs::write(
            &fake_core,
            format!(
                "#!/bin/sh\ncp \"$5\" \"{}\"\nprintf '%s' \"$XRAY_LOCATION_ASSET\" > \"{}\"\nexec sleep 30\n",
                captured.display(),
                dir.join("asset.txt").display()
            ),
        )
        .unwrap();
        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                &os::CORE_WATCH_STDIN.replace("\"$1\"", "sh \"$1\""),
                "test-tun",
            ])
            .args([&fake_core, &dir])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let payload = r#"{"secret":"p$ss`word'\"\\123","tun":true}"#;
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{payload}").unwrap();
        stdin.flush().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !captured.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(std::fs::read_to_string(&captured).unwrap(), payload);
        assert_eq!(
            std::fs::read_to_string(dir.join("asset.txt")).unwrap(),
            dir.to_string_lossy()
        );
        assert!(child.try_wait().unwrap().is_none());
        drop(stdin);
        let start = Instant::now();
        child.wait().unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn menu_entries_name_their_program() {
        let entry = "[Desktop Entry]\nType=Application\nName=Browser\nName[fa]=x\nExec=env A=1 \"/opt/b/browser\" %u\n[Desktop Action new]\nName=New\nExec=other\n";
        let expected = ("/opt/b/browser".to_owned(), "Browser".to_owned());
        assert_eq!(os::desktop_entry(entry), Some(expected));
        let hidden = entry.replace("Type=", "NoDisplay=true\nType=");
        assert_eq!(os::desktop_entry(&hidden), None);
    }

    #[test]
    fn running_apps_returns_valid_executables() {
        let apps = running_apps().unwrap();
        assert!(!apps.is_empty());
        for app in &apps {
            assert!(!app.exe.is_empty());
            #[cfg(target_os = "windows")]
            {
                assert!(app.exe.len() > 4);
                assert!(app.exe[app.exe.len() - 4..].eq_ignore_ascii_case(".exe"));
            }
            assert!(!app.title.is_empty());
        }
    }
}
