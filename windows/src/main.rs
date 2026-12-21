#![windows_subsystem = "windows"]

mod engine;
mod profile;
mod storage;
mod subscriptions;
mod system;

use engine::Engine;
use profile::{Preferences, Profile};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    net::{TcpStream, ToSocketAddrs},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{Manager, State};

struct Desktop {
    app: tauri::AppHandle,
    folder: PathBuf,
    profile: Profile,
    engine: Engine,
}

type Shared = Arc<Mutex<Desktop>>;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Request {
    Load,
    Status,
    Connect,
    Disconnect,
    Pause,
    Resume,
    Import {
        text: String,
        group: String,
    },
    Refresh {
        group: String,
    },
    Unsubscribe {
        group: String,
    },
    Favorite {
        id: String,
    },
    #[serde(skip)]
    Prepared(subscriptions::Import),
    Select {
        id: String,
    },
    Remove {
        id: String,
    },
    Configure {
        preferences: Preferences,
    },
    Log {
        clear: bool,
    },
}

impl Desktop {
    fn commit(&mut self, next: Profile) -> Result<(), String> {
        storage::save(&self.folder, &next)?;
        self.profile = next;
        Ok(())
    }

    fn start(&mut self) -> Result<(), String> {
        self.profile.current()?;
        if self.profile.preferences.tun && !system::admin() {
            system::elevated_start()?;
            self.app.exit(0);
            return Ok(());
        }
        self.engine.start(
            &self.folder,
            self.profile.current()?,
            &self.profile.preferences,
        )
    }

    fn execute(&mut self, request: Request) -> Result<Value, String> {
        let status = self.engine.status();
        let mut added = 0;
        match request {
            Request::Status => return Ok(status),
            Request::Log { clear } => return Ok(json!(self.engine.log(clear))),
            Request::Load => {}
            Request::Connect | Request::Resume => self.start()?,
            Request::Disconnect => self.engine.stop(false),
            Request::Pause => {
                if !self.engine.running() {
                    return Err("No active connection.".into());
                }
                self.engine.stop(true);
            }
            Request::Import { .. } | Request::Refresh { .. } => {
                return Err("Invalid import state.".into())
            }
            Request::Prepared(import) => {
                let mut next = self.profile.clone();
                added = import.apply(&mut next)?;
                if self.profile.selected.is_some()
                    && self.profile.selected != next.selected
                    && (self.engine.running() || status["phase"] == "Paused")
                {
                    return Err("Disconnect before replacing the active server.".into());
                }
                self.commit(next)?;
            }
            Request::Favorite { id } => {
                let mut next = self.profile.clone();
                let server = next
                    .servers
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or("Unknown server.")?;
                server.favorite = !server.favorite;
                self.commit(next)?;
            }
            Request::Unsubscribe { group } => {
                let mut next = self.profile.clone();
                next.subscriptions
                    .remove(&group)
                    .ok_or("Unknown subscription.")?;
                next.servers.retain(|s| s.group != group);
                if next.current().is_err() {
                    if self.engine.running() || status["phase"] == "Paused" {
                        return Err("Disconnect before removing the active server.".into());
                    }
                    next.selected = next.servers.first().map(|s| s.id.clone());
                }
                self.commit(next)?;
            }
            Request::Select { id } => {
                if !self.profile.servers.iter().any(|s| s.id == id) {
                    return Err("Server no longer exists.".into());
                }
                if self.profile.selected.as_ref() != Some(&id) {
                    let mut next = self.profile.clone();
                    next.selected = Some(id);
                    self.commit(next)?;
                    if self.engine.running() {
                        self.engine.stop(false);
                        self.start()?;
                    }
                }
            }
            Request::Remove { id } => {
                let mut next = self.profile.clone();
                if next.selected.as_ref() == Some(&id)
                    && (self.engine.running() || status["phase"] == "Paused")
                {
                    return Err("Disconnect before deleting the active server.".into());
                }
                next.servers.retain(|s| s.id != id);
                if next.selected.as_ref() == Some(&id) {
                    next.selected = next.servers.first().map(|s| s.id.clone());
                }
                self.commit(next)?;
            }
            Request::Configure { mut preferences } => {
                if !(1024..=65534).contains(&preferences.port) {
                    return Err("Use a port from 1024 to 65534.".into());
                }
                if !matches!(preferences.theme.as_str(), "system" | "dark" | "light") {
                    return Err("Unknown theme.".into());
                }
                if preferences.dns.parse::<std::net::IpAddr>().is_err() {
                    return Err("Enter a DNS server IP address.".into());
                }
                if !matches!(preferences.timer, 0 | 15 | 30 | 60) {
                    return Err("Invalid timer duration.".into());
                }
                if !url::Url::parse(&preferences.ping_url)
                    .is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
                {
                    return Err("Use an HTTPS test URL.".into());
                }
                preferences.rules.validate()?;
                let mut next = self.profile.clone();
                let previous = &next.preferences;
                if previous.login != preferences.login {
                    system::startup(preferences.login)?;
                }
                let restart = previous.tun != preferences.tun
                    || previous.ipv6 != preferences.ipv6
                    || previous.block_quic != preferences.block_quic
                    || previous.verbose != preferences.verbose
                    || previous.dns != preferences.dns
                    || previous.port != preferences.port
                    || previous.rules != preferences.rules;
                next.preferences = preferences;
                self.commit(next)?;
                if restart && self.engine.running() {
                    self.engine.stop(false);
                    self.start()?;
                }
            }
        }
        let profile = &self.profile;
        let servers: Vec<_> = profile.servers.iter().map(|s| json!({
            "id":s.id,"name":s.name,"favorite":s.favorite,"group":s.group,"host":s.host,"port":s.port,"protocol":s.outbound["protocol"]
        })).collect();
        Ok(json!({
            "subscriptions":profile.subscriptions.keys().collect::<Vec<_>>(),
            "servers":servers, "selected":profile.selected, "preferences":profile.preferences,
            "status":self.engine.status(), "added":added
        }))
    }
}

#[tauri::command]
async fn dispatch(request: Request, state: State<'_, Shared>) -> Result<Value, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Fetch and parse off the session lock, so a slow feed never prevents disconnect.
        let request = match request {
            Request::Import { text, group } => {
                Request::Prepared(subscriptions::prepare(&text, &group)?)
            }
            Request::Refresh { group } => {
                let url = shared
                    .lock()
                    .map_err(|_| "Session unavailable.")?
                    .profile
                    .subscriptions
                    .get(&group)
                    .cloned()
                    .ok_or("Subscription removed.")?;
                Request::Prepared(subscriptions::prepare(&url, &group)?)
            }
            other => other,
        };
        shared
            .lock()
            .map_err(|_| "Session unavailable.")?
            .execute(request)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn validate_routes(mut rules: profile::Rules) -> Result<profile::Rules, String> {
    rules.validate()?;
    Ok(rules)
}

#[tauri::command]
fn countries() -> Result<Value, String> {
    serde_json::from_str(profile::COUNTRIES).map_err(|e| e.to_string())
}

#[tauri::command]
async fn running_apps() -> Result<Vec<system::RunningApp>, String> {
    tauri::async_runtime::spawn_blocking(system::running_apps)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn browse_app() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(system::browse_app)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ping(id: String, state: State<'_, Shared>) -> Result<u64, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (host, port) = {
            let client = shared.lock().map_err(|_| "Session unavailable.")?;
            let server = client
                .profile
                .servers
                .iter()
                .find(|s| s.id == id)
                .ok_or("Unknown server.")?;
            if client.profile.preferences.url_test {
                let (folder, server, prefs) = (
                    client.folder.clone(),
                    server.clone(),
                    client.profile.preferences.clone(),
                );
                drop(client);
                return engine::delay(&folder, &server, &prefs);
            }
            (server.host.clone(), server.port)
        };
        let endpoints = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|_| "Address lookup failed.")?;
        let start = Instant::now();
        for addr in endpoints.take(4) {
            if TcpStream::connect_timeout(&addr, Duration::from_secs(3)).is_ok() {
                return Ok(start.elapsed().as_millis() as u64);
            }
        }
        Err("Timeout".to_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let folder = app.path().app_local_data_dir()?;
            let profile = storage::load(&folder).map_err(std::io::Error::other)?;
            let startup =
                profile.preferences.auto_connect || std::env::args().any(|a| a == "--connect");
            let client = Arc::new(Mutex::new(Desktop {
                app: app.handle().clone(),
                folder,
                profile,
                engine: Engine::default(),
            }));
            app.manage(client.clone());
            system::tray(app.handle())?;
            system::monitor(client, startup);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window
                    .state::<Shared>()
                    .lock()
                    .is_ok_and(|c| c.profile.preferences.tray)
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            dispatch,
            countries,
            ping,
            validate_routes,
            running_apps,
            browse_app
        ])
        .build(tauri::generate_context!())
        .expect("KasraNG could not load its profile")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<Shared>();
                if let Ok(mut client) = state.lock() {
                    client.engine.stop(false);
                };
            }
        });
}
