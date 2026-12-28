use crate::{automation, logs, portable_dir, storage, system, Desktop, Engine};
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock,
    },
    thread::{self, JoinHandle, Thread},
    time::Instant,
};
use tokio::{runtime::Handle, sync::watch};

const NATIVE_ID: &str = "ir.kasra.kasrang.gpui";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub phase: String,
    pub blocked: bool,
    pub dns_active: bool,
    pub ultra_low_usage: bool,
    pub theme: ThemePreference,
    pub revision: u64,
    pub log_generation: Option<u64>,
    pub exit_requested: bool,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct NativeTrayState {
    pub close_to_tray: bool,
    pub servers: Vec<(String, String)>,
}

pub enum NativeTrayAction {
    Connect,
    Pause,
    Disconnect,
    Select(String),
}

pub(crate) enum Host {
    Native,
    #[cfg(feature = "tauri-host")]
    Reference(Box<dyn Fn() + Send + Sync>),
}

impl Host {
    pub(crate) fn is_native(&self) -> bool {
        matches!(self, Self::Native)
    }
}

struct Shared {
    desktop: Mutex<Desktop>,
    stopping: AtomicBool,
    follow_log: Arc<AtomicBool>,
    monitor: OnceLock<Thread>,
    #[cfg(windows)]
    hotkeys: OnceLock<Thread>,
}

/// In-process command and state subscription handle. It never owns application shutdown.
#[derive(Clone)]
pub struct Client {
    shared: Arc<Shared>,
    changes: watch::Receiver<Snapshot>,
    runtime: Handle,
}

impl Client {
    /// Run the same command implementation that backs the Tauri IPC adapter.
    /// Callers await completion without blocking their event loop.
    pub async fn run<T: Send + 'static>(
        &self,
        command: impl FnOnce(&Self) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let client = self.clone();
        self.runtime
            .spawn_blocking(move || {
                if client.stopping() {
                    return Err("Session unavailable.".into());
                }
                command(&client)
            })
            .await
            .map_err(|error| error.to_string())?
    }

    pub fn snapshots(&self) -> watch::Receiver<Snapshot> {
        self.changes.clone()
    }

    /// Deliver log revisions through the existing monitor only while a native view follows them.
    pub fn follow_log(&self, follow: bool) {
        self.shared.follow_log.store(follow, Ordering::Relaxed);
    }

    pub(crate) fn stopping(&self) -> bool {
        self.shared.stopping.load(Ordering::Acquire)
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Desktop>, &'static str> {
        if self.stopping() {
            return Err("Session unavailable.");
        }
        let guard = self
            .shared
            .desktop
            .lock()
            .map_err(|_| "Session unavailable.")?;
        if self.stopping() {
            return Err("Session unavailable.");
        }
        Ok(guard)
    }

    pub(crate) fn wake_monitor(&self) {
        if let Some(thread) = self.shared.monitor.get() {
            thread.unpark();
        }
    }

    pub(crate) fn wake(&self) {
        self.wake_monitor();
        #[cfg(windows)]
        if let Some(thread) = self.shared.hotkeys.get() {
            thread.unpark();
        }
    }

    pub fn native_tray_state(&self) -> Result<NativeTrayState, String> {
        let desktop = self.lock()?;
        if !desktop.host.is_native() {
            return Err("The native tray is unavailable in the reference host.".into());
        }
        let profile = &desktop.profile;
        let mut state = NativeTrayState {
            close_to_tray: profile.preferences.tray,
            ..Default::default()
        };
        if profile.preferences.tray_servers && !system::private_session() {
            state.servers = [true, false]
                .into_iter()
                .flat_map(|favorite| {
                    profile
                        .servers
                        .iter()
                        .filter(move |server| server.favorite == favorite)
                })
                .take(12)
                .map(|server| {
                    (
                        server.id.clone(),
                        server
                            .name
                            .chars()
                            .filter(|ch| !ch.is_control())
                            .take(56)
                            .collect(),
                    )
                })
                .collect();
        }
        Ok(state)
    }

    pub fn apply_native_tray(&self, action: NativeTrayAction) -> Result<(), String> {
        let mut desktop = self.lock()?;
        if !desktop.host.is_native() {
            return Err("The native tray is unavailable in the reference host.".into());
        }
        let request = match action {
            NativeTrayAction::Connect if desktop.engine.running() => return Ok(()),
            NativeTrayAction::Connect => crate::Request::Connect,
            NativeTrayAction::Pause => crate::Request::Pause,
            NativeTrayAction::Disconnect => crate::Request::Disconnect,
            NativeTrayAction::Select(_)
                if system::private_session() || !desktop.profile.preferences.tray_servers =>
            {
                return Ok(())
            }
            NativeTrayAction::Select(id) => crate::Request::Select { id },
        };
        let result = desktop.execute(request).map(|_| ());
        if let Err(error) = &result {
            desktop.engine.report(logs::Level::Error, error.clone());
        }
        drop(desktop);
        self.wake();
        result
    }

    /// Recheck the phase while holding the same session lock as interactive requests.
    pub fn apply_native_schedule(&self, connect: bool, enabled: &AtomicBool) -> Result<(), String> {
        let mut desktop = self.lock()?;
        if !enabled.load(Ordering::Acquire) {
            return Ok(());
        }
        if !desktop.host.is_native() {
            return Err("The connection schedule belongs to the native host.".into());
        }
        let status = desktop.session_status();
        let action = match (connect, status["phase"].as_str()) {
            (true, Some("Disconnected" | "Connection failed"))
                if desktop.profile.selected.is_some() =>
            {
                crate::Request::Connect
            }
            (false, Some("Connected" | "Paused" | "Reconnecting" | "Blocked")) => {
                crate::Request::Disconnect
            }
            (false, _) if status["blocked"] == true => crate::Request::Disconnect,
            _ => return Ok(()),
        };
        let result = desktop.execute(action).map(|_| ());
        drop(desktop);
        self.wake();
        result
    }

    /// Build the same local-only summary as the reference desktop.
    /// Only connection state, counts and flags leave the shared session lock.
    pub fn diagnostics_summary(&self) -> Result<String, String> {
        let mut desktop = self.lock()?;
        let status = desktop.session_status();
        let profile = &desktop.profile;
        let prefs = &profile.preferences;
        Ok(format!(
            "KadooBerry {} / Desktop\nMode = {}\nPhase = {}\nServers = {}\nSubscriptions = {}\nKill switch = {}\nLow usage = {}\nHistory paused = {}",
            env!("CARGO_PKG_VERSION"),
            if prefs.tun { "TUN" } else { "Proxy" },
            status["phase"].as_str().unwrap_or(""),
            profile.servers.len(),
            profile.subscriptions.len(),
            prefs.kill_switch,
            prefs.ultra_low_usage,
            prefs.no_history,
        ))
    }

    /// Return the isolated native host directory for desktop UI preferences.
    pub fn native_ui_directory(&self) -> Result<PathBuf, String> {
        let desktop = self.lock()?;
        if !desktop.host.is_native() {
            return Err("Native UI preferences are unavailable in the reference host.".into());
        }
        Ok(desktop.folder.clone())
    }

    pub(crate) fn require_reference_updates(&self) -> Result<(), String> {
        if self.lock()?.host.is_native() {
            return Err("The GPUI preview does not use the stable or beta update channels.".into());
        }
        Ok(())
    }
}

/// Owns the monitor, Windows shortcuts, and privileged session cleanup.
/// Open and drop on a worker or outside the UI event loop.
pub struct Backend {
    client: Client,
    monitor: Option<JoinHandle<()>>,
    #[cfg(windows)]
    hotkeys: Option<JoinHandle<()>>,
    _profile_lock: Option<File>,
}

impl Backend {
    pub fn open_native(runtime: &Handle) -> Result<Self, String> {
        let portable = portable_dir().map(|folder| folder.with_file_name("KadooBerryGpuiData"));
        let folder = portable.map_or_else(native_data_dir, Ok)?;
        let mut backend = Self::open(folder, runtime, Host::Native)?;
        backend.start(None)?;
        Ok(backend)
    }

    pub(crate) fn open(folder: PathBuf, runtime: &Handle, host: Host) -> Result<Self, String> {
        let profile_lock = if host.is_native() {
            fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let lock = OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(folder.join("session.lock"))
                .map_err(|e| e.to_string())?;
            // An elevated replacement can arrive just before its parent finishes shutting down.
            let handoff = system::admin()
                && std::env::args().any(|arg| arg == "--connect" || arg.starts_with("--dns="));
            let deadline = Instant::now() + std::time::Duration::from_secs(u64::from(handoff) * 5);
            loop {
                match lock.try_lock() {
                    Ok(()) => break,
                    Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                        thread::sleep(std::time::Duration::from_millis(50));
                    }
                    Err(std::fs::TryLockError::WouldBlock) => {
                        return Err("KadooBerry GPUI is already using this profile.".into());
                    }
                    Err(std::fs::TryLockError::Error(error)) => return Err(error.to_string()),
                }
            }
            Some(lock)
        } else {
            None
        };
        let engine = Engine::default();
        match system::SystemProxy::recover(&folder) {
            Ok(true) => engine.record("Checked system proxy after an interrupted session".into()),
            Err(e) if e.kind() != io::ErrorKind::WouldBlock => {
                engine.report(logs::Level::Warning, format!("Proxy recovery pending: {e}"));
            }
            _ => {}
        }
        let profile = storage::load(&folder)?;
        if profile.preferences.login {
            let _ = system::startup(true, host.is_native());
        }
        let (changes, receiver) = watch::channel(Snapshot::default());
        let follow_log = Arc::new(AtomicBool::new(false));
        let mut desktop = Desktop {
            host,
            exit_requested: false,
            changes,
            follow_log: follow_log.clone(),
            folder,
            profile,
            engine,
            resolver: Engine::default(),
            resolver_id: None,
            discord: crate::presence::Presence::new(runtime),
            timeline: crate::features::Timeline::default(),
            lock: None,
            health: crate::recovery::Health::new(Instant::now()),
            recovery: None,
            live: false,
            revision: 0,
            regular_ips: Vec::new(),
            leak_test: None,
        };
        desktop.pause_history();
        desktop.publish();
        let client = Client {
            shared: Arc::new(Shared {
                desktop: Mutex::new(desktop),
                stopping: AtomicBool::new(false),
                follow_log,
                monitor: OnceLock::new(),
                #[cfg(windows)]
                hotkeys: OnceLock::new(),
            }),
            changes: receiver,
            runtime: runtime.clone(),
        };
        Ok(Self {
            client,
            monitor: None,
            #[cfg(windows)]
            hotkeys: None,
            _profile_lock: profile_lock,
        })
    }

    pub fn client(&self) -> Client {
        self.client.clone()
    }

    pub(crate) fn start(&mut self, tray: Option<crate::monitor::TrayUpdate>) -> Result<(), String> {
        let dns = std::env::args().find_map(|arg| arg.strip_prefix("--dns=").map(str::to_owned));
        let startup = (self.client.lock()?.profile.preferences.auto_connect && dns.is_none())
            || std::env::args().any(|arg| arg == "--connect");
        let worker = crate::monitor::start(self.client(), startup, dns, tray)?;
        let _ = self.client.shared.monitor.set(worker.thread().clone());
        self.monitor = Some(worker);
        #[cfg(windows)]
        {
            let worker = crate::monitor::hotkeys(self.client())?;
            let _ = self.client.shared.hotkeys.set(worker.thread().clone());
            self.hotkeys = Some(worker);
        }
        Ok(())
    }

    pub fn run_proxy_watcher_if_requested() -> bool {
        if std::env::args_os().nth(1).as_deref()
            == Some(std::ffi::OsStr::new("--watch-system-proxy"))
        {
            system::SystemProxy::watch();
            true
        } else {
            false
        }
    }

    pub fn shutdown(&mut self) {
        if self.client.shared.stopping.swap(true, Ordering::AcqRel) {
            return;
        }
        self.client.wake();
        automation::stop();
        if let Some(worker) = self.monitor.take() {
            let _ = worker.join();
        }
        #[cfg(windows)]
        if let Some(worker) = self.hotkeys.take() {
            let _ = worker.join();
        }
        let mut desktop = self
            .client
            .shared
            .desktop
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        desktop.leak_test = None;
        desktop.resolver.stop(false);
        desktop.engine.stop(false);
        desktop.lock = None;
        desktop.discord.clear();
        self._profile_lock = None;
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl Desktop {
    pub(crate) fn request_exit(&mut self) {
        self.exit_requested = true;
        #[cfg(feature = "tauri-host")]
        if let Host::Reference(exit) = &self.host {
            exit();
        }
    }

    pub(crate) fn publish(&mut self) {
        // The legacy frontend still owns its IPC polling. The native view gets a
        // small, coalesced snapshot without elapsed-time churn or any server data.
        if !self.host.is_native() {
            return;
        }
        let status = self.session_status();
        let snapshot = Snapshot {
            phase: status["phase"]
                .as_str()
                .unwrap_or("Disconnected")
                .to_owned(),
            blocked: self.holding_back() && status["phase"] != "Connected",
            dns_active: self.resolver_id.is_some(),
            ultra_low_usage: self.profile.preferences.ultra_low_usage,
            theme: match self.profile.preferences.theme.as_str() {
                "light" => ThemePreference::Light,
                "dark" => ThemePreference::Dark,
                _ => ThemePreference::System,
            },
            revision: self.revision,
            log_generation: (self.follow_log.load(Ordering::Relaxed) && !system::private_session())
                .then(|| self.engine.log_generation()),
            exit_requested: self.exit_requested,
        };
        self.changes.send_if_modified(|current| {
            if *current == snapshot {
                return false;
            }
            *current = snapshot;
            true
        });
    }
}

fn native_data_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    base.map(|path| path.join(NATIVE_ID))
        .ok_or_else(|| "Application data folder unavailable.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{commands, profile, Request};
    use std::time::Duration;

    struct TestProfile(PathBuf);

    impl TestProfile {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("kadooberry-backend-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestProfile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn diagnostics_only_exposes_counts_phase_and_flags() {
        let folder = TestProfile::new();
        let runtime = runtime();
        let backend = Backend::open(folder.0.clone(), runtime.handle(), Host::Native).unwrap();
        let client = backend.client();
        commands::dispatch(
            Request::Import {
                text: "socks://fixture-user:fixture-password@192.0.2.10:1080#PrivateName".into(),
                group: String::new(),
                password: None,
            },
            &client,
        )
        .unwrap();
        let report = client.diagnostics_summary().unwrap();
        assert_eq!(report.lines().count(), 8);
        assert!(report.contains("Phase = Disconnected"));
        assert!(report.contains("Servers = 1"));
        assert!(report.contains("Subscriptions = 0"));
        for secret in [
            "fixture-user",
            "fixture-password",
            "192.0.2.10",
            "PrivateName",
        ] {
            assert!(!report.contains(secret), "{secret}");
        }
    }

    #[test]
    fn shared_commands_load_and_persist_the_legacy_profile_and_coalesce_snapshots() {
        let folder = TestProfile::new();
        let runtime = runtime();
        let legacy =
            br#"{"preferences":{"theme":"dark","port":17890,"rules":{"apps":["legacy.exe"]}}}"#;
        let encrypted = storage::protect(&folder.0, legacy, true).unwrap();
        fs::write(folder.0.join("profile.bin"), encrypted).unwrap();
        let mut profile = storage::load(&folder.0).unwrap();
        let mut backend = Backend::open(folder.0.clone(), runtime.handle(), Host::Native).unwrap();
        backend.start(None).unwrap();
        let client = backend.client();
        let mut snapshots = client.snapshots();
        assert_eq!(snapshots.borrow_and_update().theme, ThemePreference::Dark);

        let snapshot = runtime
            .block_on(client.run(|client| commands::dispatch(Request::Load, client)))
            .unwrap();
        assert_eq!(snapshot["preferences"]["port"], 17890);
        assert_eq!(
            snapshot["preferences"]["rules"]["bypassApps"][0],
            "legacy.exe"
        );
        assert!(!snapshots.has_changed().unwrap());

        let mut invalid = profile.preferences.clone();
        invalid.port = 80;
        assert_eq!(
            runtime
                .block_on(client.run(move |client| commands::dispatch(
                    Request::Configure {
                        preferences: invalid
                    },
                    client,
                )))
                .unwrap_err(),
            "Use a port from 1024 to 65534."
        );
        assert!(!snapshots.has_changed().unwrap());

        profile.preferences.theme = "light".into();
        runtime
            .block_on(client.run(move |client| {
                commands::dispatch(
                    Request::Configure {
                        preferences: profile.preferences,
                    },
                    client,
                )
            }))
            .unwrap();
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(2), snapshots.changed())
                .await
                .unwrap()
                .unwrap();
        });
        assert_eq!(snapshots.borrow_and_update().theme, ThemePreference::Light);
        assert_eq!(snapshots.borrow().revision, 1);
        assert_eq!(storage::load(&folder.0).unwrap().preferences.theme, "light");
        backend.shutdown();
        assert_eq!(
            runtime
                .block_on(client.run(|client| commands::dispatch(Request::Load, client)))
                .unwrap_err(),
            "Session unavailable."
        );
        assert!(Backend::open(folder.0.clone(), runtime.handle(), Host::Native).is_ok());
    }

    #[test]
    fn shutdown_stops_the_real_local_core_and_releases_the_profile() {
        use std::net::{TcpListener, TcpStream};

        if std::env::var_os("KASRANG_TEST_XRAY").is_none() {
            return;
        }
        let folder = TestProfile::new();
        let runtime = runtime();
        let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let server = profile::parse(&format!("socks5://{}", upstream.local_addr().unwrap()))
            .unwrap()
            .remove(0);
        let port = loop {
            let first = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = first.local_addr().unwrap().port();
            if port < 65535 && TcpListener::bind(("127.0.0.1", port + 1)).is_ok() {
                break port;
            }
        };
        let mut profile = profile::Profile {
            selected: Some(server.id.clone()),
            servers: vec![server],
            ..Default::default()
        };
        profile.preferences.port = port;
        profile.preferences.tun = false;
        profile.preferences.system_proxy = false;
        profile.preferences.kill_switch = false;
        profile.preferences.auto_reconnect = false;
        profile.preferences.local_lan = false;
        storage::save(&folder.0, &profile).unwrap();

        let mut backend = Backend::open(folder.0.clone(), runtime.handle(), Host::Native).unwrap();
        backend.start(None).unwrap();
        let client = backend.client();
        runtime
            .block_on(client.run(|client| commands::dispatch(Request::Connect, client)))
            .unwrap();
        assert_eq!(client.snapshots().borrow().phase, "Connected");
        assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
        backend.shutdown();
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
        assert!(Backend::open(folder.0.clone(), runtime.handle(), Host::Native).is_ok());
    }

    #[test]
    fn native_profile_has_a_single_writer_and_no_reference_updater() {
        let folder = TestProfile::new();
        let runtime = runtime();
        let backend = Backend::open(folder.0.clone(), runtime.handle(), Host::Native).unwrap();
        let client = backend.client();
        assert!(Backend::open(folder.0.clone(), runtime.handle(), Host::Native).is_err());
        let error = commands::check_update(&client, Some(false)).unwrap_err();
        assert!(error.contains("does not use the stable or beta update channels"));
        let stage = commands::install_update(
            &client,
            folder.0.clone(),
            "2.6.0".into(),
            Some(true),
            None,
            |_| panic!("experimental build must not download a reference update"),
            || panic!("experimental build must not launch a reference update"),
        );
        assert_eq!(stage.unwrap_err(), error);
        assert!(!folder.0.join("updates").exists());
    }

    #[test]
    fn ipc_cannot_deserialize_internal_requests_and_shared_export_respects_protection() {
        for name in ["prepared", "refreshed", "vpnDns"] {
            assert!(serde_json::from_value::<Request>(serde_json::json!({"kind": name})).is_err());
        }

        let folder = TestProfile::new();
        let runtime = runtime();
        let mut profile = profile::Profile::default();
        let mut server = profile::parse("socks5://example.invalid:1080")
            .unwrap()
            .remove(0);
        server.locked = true;
        let id = server.id.clone();
        profile.servers.push(server);
        storage::save(&folder.0, &profile).unwrap();
        let backend = Backend::open(folder.0.clone(), runtime.handle(), Host::Native).unwrap();
        let client = backend.client();
        assert_eq!(
            commands::export_server(id, &client).unwrap_err(),
            "Protected servers cannot be shared or exported."
        );
        let loaded = commands::dispatch(Request::Load, &client).unwrap();
        assert_eq!(loaded["servers"][0]["locked"], true);
        assert!(loaded["servers"][0].get("outbound").is_none());
    }
}
