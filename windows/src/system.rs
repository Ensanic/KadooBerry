use crate::{Request, Shared};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        UI::{
            Controls::Dialogs::{
                GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
                OPENFILENAMEW,
            },
            Shell::{IsUserAnAdmin, ShellExecuteW},
            WindowsAndMessaging::{
                EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
                IsWindowVisible,
            },
        },
    },
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

#[derive(Serialize)]
pub struct RunningApp {
    pub exe: String,
    pub title: String,
    pub windowed: bool,
}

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
                    && lower != "kasrang.exe"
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
                            let display = title.unwrap_or_else(|| exe[..exe.len() - 4].to_owned());
                            by_exe.insert(
                                lower,
                                RunningApp {
                                    exe,
                                    title: display,
                                    windowed,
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

// Only request elevation when starting device-wide routing. No user-supplied
// command, URL or configuration is passed on the command line.
pub fn elevated_start() -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let path = exe.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            windows_sys::w!("runas"),
            path.as_ptr(),
            windows_sys::w!("--connect"),
            std::ptr::null(),
            1,
        )
    };
    if result as isize <= 32 {
        Err("TUN requires administrator approval. Connection cancelled.".into())
    } else {
        Ok(())
    }
}

pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open KasraNG", true, None::<&str>)?;
    let connect = MenuItem::with_id(app, "connect", "Connect / Resume", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Disconnect", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Quit KasraNG", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &connect, &pause, &stop, &exit])?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("KasraNG")
        .menu(&menu)
        .on_menu_event(|app, event| {
            let req = match event.id.as_ref() {
                "show" => return open(app),
                "exit" => return app.exit(0),
                "connect" => Request::Connect,
                "stop" => Request::Disconnect,
                "pause" => Request::Pause,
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
                    client.engine.record(error);
                    open(&app);
                }
            });
        })
        .build(app)?;
    Ok(())
}

pub fn monitor(state: Shared, startup: bool) {
    std::thread::spawn(move || {
        if startup {
            if let Ok(mut client) = state.lock() {
                if client.profile.selected.is_some() {
                    if let Err(e) = client.start() {
                        client.engine.record(e);
                    }
                }
            }
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let Ok(mut client) = state.lock() else { break };
            // Drive the timer and process checks even while the webview is hidden.
            client.engine.status();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_apps_returns_valid_executables() {
        let apps = running_apps().unwrap();
        assert!(!apps.is_empty());
        for app in &apps {
            assert!(app.exe.len() > 4);
            assert!(app.exe[app.exe.len() - 4..].eq_ignore_ascii_case(".exe"));
            assert!(!app.title.is_empty());
        }
    }
}
