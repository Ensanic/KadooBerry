use crate::{
    logs::Level,
    system::{language, private_session},
    Request, Shared,
};
use tauri::{
    menu::{Menu, MenuItem, Submenu},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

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

pub fn set_language(app: &AppHandle, use_persian: bool, choice: Option<&str>) {
    crate::commands::set_language(use_persian);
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
                key if key.starts_with("choose-") && !private_session() => Request::Select {
                    id: key[7..].to_owned(),
                },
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
                state.wake();
            });
        })
        .build(app)?;
    Ok(())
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

pub(crate) fn tray_update(app: AppHandle) -> crate::monitor::TrayUpdate {
    let last = std::sync::Mutex::new(None);
    Box::new(move |state| {
        let updates = state.lock().ok().and_then(|client| {
            let visible = client.profile.preferences.tray_servers && !private_session();
            let key = (client.revision, visible, language());
            let mut last = last.lock().ok()?;
            if *last == Some(key) {
                return None;
            }
            *last = Some(key);
            let mut servers = Vec::new();
            if visible {
                for favorite in [true, false] {
                    servers.extend(
                        client
                            .profile
                            .servers
                            .iter()
                            .filter(|server| server.favorite == favorite)
                            .take(12 - servers.len())
                            .map(|server| (server.id.clone(), server.name.clone())),
                    );
                }
            }
            Some(servers)
        });
        if let Some(items) = updates {
            let _ = refresh_tray(&app, &items);
        }
    })
}
