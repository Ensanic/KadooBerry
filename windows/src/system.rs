use crate::{Request, Shared};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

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
