//! Keeps a session going: Kill Switch, connection checks and Auto Reconnect.
use crate::{
    engine::Probe,
    killswitch,
    logs::Level,
    recovery::{Health, Recovery},
    storage, system, Desktop,
};
use serde_json::{json, Value};
use std::time::Instant;

impl Desktop {
    /// Start the selected server at the user's request.
    pub fn start(&mut self) -> Result<(), String> {
        self.profile.chain_servers()?;
        let server_id = self.profile.current()?.id.clone();
        if cfg!(target_os = "windows") && self.profile.preferences.tun && !system::admin() {
            system::elevated_start("--connect")?;
            self.request_exit();
            return Ok(());
        }
        self.recovery = None;
        self.live = false;
        self.engine.ends_at = None;
        let res = self.open(false);
        if !self.profile.preferences.no_history && !crate::system::private_session() {
            self.profile
                .health
                .entry(server_id)
                .or_default()
                .record_connect(res.is_ok());
        }
        let _ = storage::save(&self.folder, &self.profile);
        match &res {
            Ok(()) => self.record_timeline("connected", "Session started"),
            Err(e) => self.record_timeline("error", e),
        }
        res
    }

    /// Start without someone at the screen, such as at sign-in before the network is up.
    pub fn start_unattended(&mut self) {
        if let Err(error) = self.start() {
            self.engine.report(Level::Error, error);
            if self.profile.preferences.auto_reconnect && self.profile.current().is_ok() {
                self.recovery = Some(Recovery::new(Instant::now(), false));
                self.engine.recovering = true;
            }
        }
    }

    fn open(&mut self, refresh: bool) -> Result<(), String> {
        let was_locked = self.lock.is_some();
        let result = self.protect(refresh).and_then(|()| {
            let chain = self.profile.chain_servers()?;
            if let Some(entry) = chain.first() {
                self.engine
                    .start_core(&self.folder, entry, &self.profile.preferences, true, &chain)
            } else {
                self.engine.start(
                    &self.folder,
                    self.profile.current()?,
                    &self.profile.preferences,
                )
            }
        });
        if result.is_ok() {
            self.live = true;
            self.health = Health::new(Instant::now());
        } else {
            self.engine.fail();
            // Someone who was never connected keeps their regular internet access.
            if !was_locked {
                self.lock = None;
            }
        }
        result
    }

    /// Prepare for a new core, holding other traffic back first if Kill Switch is on.
    fn protect(&mut self, refresh: bool) -> Result<(), String> {
        let server = self
            .profile
            .chain_servers()?
            .first()
            .copied()
            .unwrap_or(self.profile.current()?)
            .clone();
        let prefs = self.profile.preferences.clone();
        self.engine.hold_proxy = prefs.kill_switch && !prefs.tun;
        if !prefs.tun {
            self.lock = None;
            return Ok(());
        }
        // Inside the VPN, its own DNS setting takes over.
        self.stop_dns();
        if self.engine.running() && (refresh || !self.engine.knows(&server)) {
            // A dead tunnel would swallow the lookup.
            self.engine.stop(false);
        }
        if !prefs.kill_switch {
            self.lock = None;
        }
        let quick = self.engine.running() || self.lock.is_some();
        let dns = self.lock.is_some().then(|| prefs.vpn_dns());
        if refresh || !quick || !self.engine.knows(&server) {
            if let Err(err) = self.engine.resolve(&server, dns.as_deref()) {
                if cfg!(target_os = "linux") && !system::admin() && self.lock.is_some() {
                    return Err(
                        "Disconnect before switching to a new server while Kill Switch is on."
                            .into(),
                    );
                }
                return Err(err);
            }
        }
        if prefs.kill_switch {
            let tuic = server.outbound["protocol"] == "tuic";
            if cfg!(windows) && self.lock.as_ref().is_some_and(|guard| guard.1 != tuic) {
                return Err("Disconnect before changing the protected transport.".into());
            }
            if self.lock.is_none() {
                self.lock = Some(killswitch::Lock::for_transport(&self.folder, tuic)?);
            }
        }
        Ok(())
    }

    /// Whether a VPN session exists, even if it is down at the moment.
    pub fn in_session(&self) -> bool {
        self.engine.running() || self.engine.paused() || self.recovery.is_some()
    }

    /// Release what no longer belongs to a session, after any kind of change.
    pub fn settle(&mut self) {
        if !self.engine.recovering {
            // Stopping the engine for any reason also calls off the recovery.
            self.recovery = None;
        }
        let prefs = &self.profile.preferences;
        let needed = self.engine.running() || self.engine.failed() || self.recovery.is_some();
        if !(prefs.kill_switch && prefs.tun && needed) {
            self.lock = None;
        }
    }

    /// Apply the Kill Switch setting to a session that is already running.
    pub fn switch_lock(&mut self, enabled: bool) -> Result<(), String> {
        if enabled && self.profile.preferences.tun {
            killswitch::supported()?;
            if self.engine.running() && self.lock.is_none() {
                let tuic = self.profile.current()?.outbound["protocol"] == "tuic";
                self.lock = Some(killswitch::Lock::for_transport(&self.folder, tuic)?);
            }
        }
        self.engine.hold_proxy = enabled && !self.profile.preferences.tun;
        if !enabled && self.engine.holds_proxy() {
            self.engine.release_proxy();
        }
        Ok(())
    }

    pub fn session_status(&mut self) -> Value {
        let mut value = self.engine.status();
        #[cfg(target_os = "windows")]
        if let Some(lock) = &self.lock {
            value["rulesPresent"] = json!(lock.rules_present());
        }
        value["blocked"] = json!(value["phase"] != "Connected" && self.holding_back());
        value
    }

    /// Whether Kill Switch protects this session, by the firewall or the system proxy.
    pub fn holding_back(&self) -> bool {
        self.lock.is_some() || self.engine.holds_proxy()
    }

    /// Runs every second. Returns a connection check to carry out without holding the session.
    pub fn tick(&mut self, now: Instant, woke_up: bool) -> Option<Probe> {
        self.engine.status();
        self.settle();
        if self.recovery.is_some() {
            return self.recover(now);
        }
        if self.engine.failed() {
            if std::mem::take(&mut self.live) {
                self.lost(now, "The core stopped");
            }
            return None;
        }
        if !self.engine.running() || !self.can_recover() {
            return None;
        }
        if woke_up {
            self.health.check_soon(now);
        }
        let (up, down) = self.engine.bytes();
        self.engine
            .probe()
            .filter(|_| self.health.due(now, up, down))
    }

    /// The outcome of a check returned by `tick`.
    pub fn checked(&mut self, session: u64, ok: bool, now: Instant) {
        if self.engine.probe().map(|probe| probe.session) != Some(session) {
            return;
        }
        if self.recovery.as_ref().is_some_and(|r| r.confirming) {
            if ok {
                self.recovered(now, true);
            } else {
                self.attempt_failed(now);
            }
        } else if self.recovery.is_none() && self.health.result(now, ok) {
            self.lost(now, "The server stopped answering");
        }
    }

    fn failover(&self) -> bool {
        let prefs = &self.profile.preferences;
        self.profile.chain.is_empty()
            && prefs.auto_failover
            && !prefs.ultra_low_usage
            && self.profile.servers.len() > 1
    }

    fn can_recover(&self) -> bool {
        self.profile.preferences.auto_reconnect || self.failover()
    }

    fn lost(&mut self, now: Instant, reason: &str) {
        self.engine
            .report(Level::Warning, format!("Connection lost: {reason}"));
        self.record_timeline("error", &format!("Connection lost. {reason}."));
        if self.can_recover() {
            self.recovery = Some(Recovery::new(now, self.health.proven()));
            self.engine.recovering = true;
        }
    }

    fn recover(&mut self, now: Instant) -> Option<Probe> {
        let ends_at = self.engine.ends_at;
        if ends_at.is_some_and(|end| now >= end) {
            self.engine.stop(false);
            self.settle();
            self.engine.record("Disconnect timer finished".into());
            return None;
        }
        let reconnect = self.profile.preferences.auto_reconnect;
        let recovery = self.recovery.as_ref()?;
        if !recovery.due(now) {
            return None;
        }
        let (attempt, checked) = (recovery.attempt, recovery.checked);
        if recovery.other_server(reconnect) && self.failover() {
            self.next_server();
        }
        self.engine
            .record(format!("Reconnecting, attempt {}", attempt + 1));
        // Every few attempts, check whether the server has moved to another address.
        let result = self.open(attempt % 4 == 3);
        self.engine.ends_at = ends_at;
        self.engine.recovering = true;
        match result {
            Err(error) => {
                self.engine.report(Level::Error, error);
                self.attempt_failed(now);
                None
            }
            Ok(()) => {
                let probe = self.engine.probe().filter(|_| checked);
                match (&probe, &mut self.recovery) {
                    (Some(_), Some(recovery)) => recovery.confirming = true,
                    _ => self.recovered(now, false),
                }
                probe
            }
        }
    }

    fn recovered(&mut self, now: Instant, checked: bool) {
        self.recovery = None;
        self.engine.recovering = false;
        self.health = Health::new(now);
        if checked {
            self.health.result(now, true);
        }
        self.engine.record("Reconnected".into());
        self.record_timeline("connected", "Reconnected automatically");
    }

    fn attempt_failed(&mut self, now: Instant) {
        let reconnect = self.profile.preferences.auto_reconnect;
        let servers = self.profile.servers.len() as u32;
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        recovery.failed(now);
        // Failover alone tries each of the other servers once.
        if !reconnect && recovery.attempt + 1 >= servers {
            self.recovery = None;
            self.live = false;
            self.engine.fail();
            self.engine
                .report(Level::Error, "No server could be reached".into());
        }
    }

    fn next_server(&mut self) {
        let servers = &self.profile.servers;
        let index = servers
            .iter()
            .position(|s| Some(&s.id) == self.profile.selected.as_ref())
            .unwrap_or(0);
        let mut next = self.profile.clone();
        next.selected = Some(servers[(index + 1) % servers.len()].id.clone());
        if self.commit(next).is_ok() {
            self.engine.record("Auto-failover switching server".into());
            self.record_timeline("failover", "Switching to next server");
        }
    }
}
