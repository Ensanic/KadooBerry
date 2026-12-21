#![windows_subsystem = "windows"]

mod engine;
mod profile;
mod storage;

use engine::Engine;
use profile::{Preferences, Profile, Server};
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
    Import { text: String },
    Select { id: String },
    Remove { id: String },
    Configure { preferences: Preferences },
    Log { clear: bool },
}

impl Desktop {
    fn commit(&mut self, next: Profile) -> Result<(), String> {
        storage::save(&self.folder, &next)?;
        self.profile = next;
        Ok(())
    }

    fn start(&mut self) -> Result<(), String> {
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
            Request::Import { text } => {
                let mut next = self.profile.clone();
                let mut seen: std::collections::HashSet<_> = next
                    .servers
                    .iter()
                    .map(|s| s.outbound.to_string())
                    .collect();
                for server in profile::parse(&text)? {
                    if !seen.insert(server.outbound.to_string()) {
                        continue;
                    }
                    if next.selected.is_none() {
                        next.selected = Some(server.id.clone());
                    }
                    next.servers.push(server);
                    added += 1;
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
                preferences.rules.validate()?;
                let mut next = self.profile.clone();
                let previous = &next.preferences;
                let restart = previous.tun != preferences.tun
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
            "id":s.id,"name":s.name,"host":s.host,"port":s.port,"protocol":s.outbound["protocol"]
        })).collect();
        Ok(json!({
            "servers":servers, "selected":profile.selected, "preferences":profile.preferences,
            "status":self.engine.status(), "added":added
        }))
    }
}

#[tauri::command]
async fn dispatch(request: Request, state: State<'_, Shared>) -> Result<Value, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        shared
            .lock()
            .map_err(|_| "Session unavailable.")?
            .execute(request)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn countries() -> Result<Value, String> {
    serde_json::from_str(profile::COUNTRIES).map_err(|e| e.to_string())
}

#[tauri::command]
async fn ping(id: String, state: State<'_, Shared>) -> Result<u64, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (host, port) = {
            let client = shared.lock().map_err(|_| "Session unavailable.")?;
            let Server { host, port, .. } = client
                .profile
                .servers
                .iter()
                .find(|s| s.id == id)
                .ok_or("Unknown server.")?;
            (host.clone(), *port)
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
            app.manage(Arc::new(Mutex::new(Desktop {
                folder,
                profile,
                engine: Engine::default(),
            })));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![dispatch, countries, ping])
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
