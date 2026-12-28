mod atlas;
mod automation;
mod backend;
pub mod commands;
mod dns;
mod engine;
mod features;
mod free_configs;
mod killswitch;
mod leak;
mod logs;
mod monitor;
mod presence;
mod probe;
mod profile;
mod proxy;
#[cfg(windows)]
mod qos;
mod recovery;
mod remote_backup;
mod seal;
mod session;
mod storage;
mod subscriptions;
mod system;
#[cfg(feature = "tauri-host")]
pub mod tauri_host;
#[cfg(feature = "tauri-host")]
mod tauri_system;
use backend::Host;
#[cfg(any(windows, target_os = "linux"))]
pub use updates::preview;
pub use backend::{Backend, Client, NativeTrayAction, NativeTrayState, Snapshot, ThemePreference};
pub use dns::DnsServer;
pub use leak::Report as LeakReport;
pub use presence::Settings as DiscordSettings;
pub use profile::{Preferences, Rules, ServerEdit};
pub use system::RunningApp;
mod updates;

use engine::Engine;
use profile::Profile;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;

struct Desktop {
    host: Host,
    exit_requested: bool,
    changes: tokio::sync::watch::Sender<Snapshot>,
    follow_log: std::sync::Arc<std::sync::atomic::AtomicBool>,
    folder: PathBuf,
    profile: Profile,
    engine: Engine,
    // Separate from the VPN session, so it can run next to a local proxy.
    resolver: Engine,
    resolver_id: Option<String>,
    discord: presence::Presence,
    timeline: features::Timeline,
    /// Holds back everything but the tunnel while Kill Switch protects a session.
    lock: Option<killswitch::Lock>,
    health: recovery::Health,
    recovery: Option<recovery::Recovery>,
    /// The session has been up since the user started it, so losing it is worth acting on.
    live: bool,
    revision: u64,
    /// The addresses last seen without the VPN, to recognize them in a leak test.
    regular_ips: Vec<leak::PublicIp>,
    leak_test: Option<leak::Test>,
}

type Shared = Client;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Request {
    Load,
    Status,
    SetChain {
        ids: Vec<String>,
    },
    CleanFailed {
        ids: Vec<String>,
    },
    Connect,
    Disconnect,
    Pause,
    PauseFor {
        minutes: u16,
    },
    Resume,
    SaveProfile {
        name: String,
        #[serde(rename = "profileKind", default)]
        profile_kind: String,
    },
    ApplyProfile {
        id: String,
    },
    DeleteProfile {
        id: String,
    },
    SetDataBudget {
        #[serde(rename = "serverId")]
        server_id: String,
        #[serde(rename = "limitMb")]
        limit_mb: u64,
        enabled: bool,
    },
    ResetDataBudget {
        #[serde(rename = "serverId")]
        server_id: String,
    },
    ImportBackup {
        password: String,
        data: String,
    },
    Import {
        text: String,
        group: String,
        #[serde(default)]
        password: Option<String>,
    },
    Refresh {
        group: String,
    },
    RestoreSubscription {
        group: String,
        id: String,
    },
    Unsubscribe {
        group: String,
    },
    Favorite {
        id: String,
    },
    EditOutbound {
        id: String,
        data: String,
    },
    EditServer {
        edit: profile::ServerEdit,
    },
    DuplicateServer {
        id: String,
    },
    #[serde(skip)]
    Prepared(PreparedRequest),
    Select {
        id: String,
    },
    Remove {
        id: String,
    },
    SaveDns {
        dns: dns::DnsServer,
    },
    DeleteDns {
        id: String,
    },
    ConnectDns {
        id: String,
        #[serde(rename = "leaveVpn", default)]
        leave_vpn: bool,
    },
    DisconnectDns,
    Discord {
        settings: presence::Settings,
    },
    DiscordPreview,
    Configure {
        preferences: Preferences,
    },
    Log {
        clear: bool,
    },
}

/// Constructed only by the backend after preparing a user or monitor request.
pub struct PreparedRequest(Prepared);

enum Prepared {
    Import(subscriptions::Import),
    Refreshed {
        import: subscriptions::Import,
        url: String,
        checkpoint: Option<String>,
    },
    VpnDns {
        id: String,
        verdict: Result<u64, String>,
    },
}

impl Desktop {
    // Check before persisting a selection or stopping the protected session.
    fn check_transport_change(&self, next: &Profile) -> Result<(), String> {
        if cfg!(windows) && next.preferences.kill_switch && next.preferences.tun {
            if let Some(guard) = &self.lock {
                let chain = next.chain_servers()?;
                let entry = chain.first().copied().unwrap_or(next.current()?);
                if guard.1 != (entry.outbound["protocol"] == "tuic") {
                    return Err("Disconnect before changing the protected transport.".into());
                }
            }
        }
        Ok(())
    }

    fn commit(&mut self, mut next: Profile) -> Result<(), String> {
        if next.preferences.no_history {
            next.health.clear();
        }
        storage::save(&self.folder, &next)?;
        self.profile = next;
        self.pause_history();
        self.revision += 1;
        Ok(())
    }

    fn pause_history(&mut self) {
        let paused = self.profile.preferences.no_history;
        self.engine.pause_log(paused);
        self.resolver.pause_log(paused);
        if paused {
            self.timeline.clear();
            self.profile.health.clear();
        }
    }

    pub fn record_timeline(&mut self, kind: &str, detail: &str) {
        if self.profile.preferences.no_history || system::private_session() {
            return;
        }
        let (sid, sname) = self
            .profile
            .current()
            .map(|s| (Some(s.id.clone()), s.name.clone()))
            .unwrap_or((None, String::new()));
        self.timeline.record(kind, sid.as_deref(), &sname, detail);
    }

    pub fn sample_traffic_and_budget(&mut self) -> Value {
        let (val, delta) = self.engine.traffic();
        if delta > 0 && !self.profile.preferences.ultra_low_usage {
            if let Some(sid) = self.profile.selected.clone() {
                if let Some(budget) = self.profile.budgets.get_mut(&sid) {
                    let event = budget.record_delta(delta);
                    self.revision += 1;
                    let _ = storage::save(&self.folder, &self.profile);
                    match event {
                        features::BudgetEvent::Warn80 => {
                            self.engine.report(
                                logs::Level::Warning,
                                "Data budget warning: 80% reached".into(),
                            );
                            self.record_timeline("budget_warn", "80% of server data budget used");
                        }
                        features::BudgetEvent::Limit100 => {
                            self.engine.report(
                                logs::Level::Warning,
                                "Data budget 100% reached — disconnecting".into(),
                            );
                            self.record_timeline(
                                "budget_limit",
                                "100% of server data budget reached; disconnected",
                            );
                            self.engine.stop(false);
                        }
                        features::BudgetEvent::None => {}
                    }
                }
            }
        }
        val
    }

    /// A TUN session handles the whole device's DNS. A local proxy leaves it alone.
    fn vpn_owns_dns(&self) -> bool {
        self.profile.preferences.tun && (self.in_session() || self.lock.is_some())
    }

    fn find_dns(&self, id: &str) -> Result<dns::DnsServer, String> {
        self.profile
            .preferences
            .dns_servers
            .iter()
            .find(|dns| dns.id == id)
            .cloned()
            .ok_or_else(|| "This DNS no longer exists.".into())
    }

    fn check_dns_unused(&self, id: &str) -> Result<(), String> {
        let address = self.find_dns(id)?.address;
        if self.resolver_id.as_deref() == Some(id)
            || (self.vpn_owns_dns() && self.profile.preferences.dns == address)
        {
            return Err("Disconnect before changing the DNS in use.".into());
        }
        Ok(())
    }

    fn stop_dns(&mut self) {
        if self.resolver_id.take().is_some() {
            self.record_timeline("dns", "Stopped using DNS on its own");
        }
        self.resolver.stop(false);
    }

    pub fn start_dns(&mut self, id: &str) -> Result<(), String> {
        let dns = self.find_dns(id)?;
        if self.vpn_owns_dns() {
            return Err("Disconnect the VPN to use this DNS on its own.".into());
        }
        if cfg!(target_os = "windows") && !system::admin() {
            let proxy = if self.engine.running() {
                " --connect"
            } else {
                ""
            };
            system::elevated_start(&format!("--dns={id}{proxy}"))?;
            self.request_exit();
            return Ok(());
        }
        #[cfg(not(target_os = "windows"))]
        if !system::resolved() {
            return Err("Changing DNS on Linux needs systemd-resolved.".into());
        }
        // Another DNS session would keep this check off the network.
        self.stop_dns();
        if !dns.addresses().into_iter().any(dns::responds) {
            return Err(format!("{} did not answer on this network.", dns.name));
        }
        let result = self.resolver.start_dns(&self.folder, &dns);
        self.engine.absorb(&self.resolver);
        result?;
        self.resolver_id = Some(dns.id);
        self.record_timeline("dns", &format!("Using {} without the VPN", dns.name));
        Ok(())
    }

    fn dns_state(&mut self) -> Value {
        if self.resolver_id.is_some() && self.resolver.status()["phase"] != "Connected" {
            self.resolver_id = None;
            self.engine.absorb(&self.resolver);
            self.record_timeline("error", "DNS stopped unexpectedly");
        }
        let prefs = &self.profile.preferences;
        let blocked: std::collections::BTreeMap<_, _> = prefs
            .dns_servers
            .iter()
            .filter_map(|dns| Some((dns.id.as_str(), dns.vpn_block(prefs.ipv6)?)))
            .collect();
        json!({"active":self.resolver_id,"vpn":self.vpn_owns_dns(),"blocked":blocked})
    }

    fn execute(&mut self, request: Request) -> Result<Value, String> {
        let result = self.apply(request);
        self.publish();
        result
    }

    fn apply(&mut self, request: Request) -> Result<Value, String> {
        let status = self.session_status();
        let mut added = 0;
        match request {
            Request::Status => {
                let mut value = status;
                value["selected"] = json!(self.profile.selected);
                value["budget"] = json!(self
                    .profile
                    .selected
                    .as_ref()
                    .and_then(|id| self.profile.budgets.get(id)));
                value["revision"] = json!(self.revision);
                value["dns"] = self.dns_state();
                return Ok(value);
            }
            Request::Log { clear } => return Ok(json!(self.engine.log(clear))),
            Request::Load => {}
            Request::DiscordPreview => {
                return Ok(self.discord.preview(&self.profile, &self.engine))
            }
            Request::SaveDns { dns } => {
                let mut next = self.profile.clone();
                let address = dns.address.trim().to_owned();
                let previous = if dns.id.is_empty() {
                    None
                } else {
                    self.check_dns_unused(&dns.id)?;
                    Some(self.find_dns(&dns.id)?.address)
                };
                let id = dns.id.clone();
                dns::upsert(&mut next.preferences.dns_servers, dns)?;
                // Keep the VPN on the entry it was set to, if the new address allows that.
                if previous.as_ref() == Some(&next.preferences.dns)
                    && next.preferences.dns != address
                {
                    if let Some(edited) = next.preferences.dns_servers.iter().find(|d| d.id == id) {
                        if edited.vpn_block(next.preferences.ipv6).is_none() {
                            next.preferences.dns = edited.address.clone();
                        }
                    }
                }
                self.commit(next)?;
            }
            Request::DeleteDns { id } => {
                self.check_dns_unused(&id)?;
                let mut next = self.profile.clone();
                next.preferences.dns_servers.retain(|dns| dns.id != id);
                self.commit(next)?;
            }
            Request::ConnectDns { id, leave_vpn } => {
                if leave_vpn && self.vpn_owns_dns() {
                    self.engine.stop(false);
                    self.settle();
                    self.record_timeline("disconnected", "Disconnected to use DNS on its own");
                }
                self.start_dns(&id)?;
            }
            Request::Prepared(PreparedRequest(Prepared::VpnDns { id, verdict })) => {
                let dns = self.find_dns(&id)?;
                if !self.engine.running() || !self.profile.preferences.tun {
                    return Err("The connection changed. Try again.".into());
                }
                if let Err(reason) = verdict {
                    let mut value = self.execute(Request::Load)?;
                    value["dnsConflict"] = json!({"id":id,"reason":reason});
                    return Ok(value);
                }
                if self.profile.preferences.dns != dns.address {
                    let mut next = self.profile.clone();
                    next.preferences.dns = dns.address;
                    self.commit(next)?;
                    self.record_timeline("dns", &format!("Using {} inside the VPN", dns.name));
                    self.engine.stop(false);
                    self.start()?;
                }
            }
            Request::DisconnectDns => self.stop_dns(),
            Request::Discord { settings } => {
                let mut next = self.profile.clone();
                next.discord = settings;
                self.commit(next)?;
            }
            Request::Connect | Request::Resume => {
                self.start()?;
                if status["phase"] == "Paused" {
                    self.record_timeline("resumed", "Resumed by user");
                }
            }
            Request::Disconnect => {
                self.engine.stop(false);
                self.record_timeline("disconnected", "Disconnected by user");
            }
            Request::Pause => {
                if !self.engine.running() {
                    return Err("No active connection.".into());
                }
                self.engine.stop(true);
                self.record_timeline("paused", "Paused by user");
            }
            Request::PauseFor { minutes } => {
                if !matches!(minutes, 5 | 15 | 30) {
                    return Err("Choose 5, 15, or 30 minutes.".into());
                }
                if !self.engine.running() {
                    return Err("No active connection.".into());
                }
                self.engine.pause_for(minutes);
                self.record_timeline("paused", &format!("Paused for {minutes} minutes"));
            }
            Request::SaveProfile { name, profile_kind } => {
                let name = name.trim();
                if name.is_empty() || name.len() > 64 {
                    return Err("Profile name must be 1 to 64 characters.".into());
                }
                let mut next = self.profile.clone();
                let item = features::ConnectionProfile::from_current(
                    name.to_owned(),
                    profile_kind.trim().to_owned(),
                    &next,
                );
                next.profiles.push(item);
                self.commit(next)?;
            }
            Request::ApplyProfile { id } => {
                let mut next = self.profile.clone();
                let preset = features::ConnectionProfile::builtin_presets()
                    .into_iter()
                    .chain(next.profiles.iter().cloned())
                    .find(|p| p.id == id)
                    .ok_or("Unknown profile.")?;
                if let Some(sid) = &preset.server_id {
                    if next.servers.iter().any(|s| &s.id == sid)
                        && (next.chain.is_empty() || next.chain.last() == Some(sid))
                    {
                        next.selected = Some(sid.clone());
                    }
                }
                next.preferences.tun = preset.tun;
                next.preferences.vpn_bridge = false;
                if preset.tun {
                    next.preferences.system_proxy = false;
                }
                next.preferences.ultra_low_usage = preset.ultra_low_usage;
                next.preferences.block_quic = preset.block_quic;
                next.preferences.udp_priority = preset.id == "preset-gaming";
                next.preferences.ipv6 = preset.ipv6;
                next.preferences.dns = preset.dns;
                next.preferences.vpn_doq = false;
                next.preferences.vpn_doh = false;
                next.preferences.timer = preset.timer;
                next.preferences.rules = preset.rules;
                next.preferences.rules.block_ads = preset.block_ads;
                next.preferences.rules.validate()?;
                self.check_transport_change(&next)?;
                self.commit(next)?;
                if self.engine.running() {
                    self.engine.stop(false);
                    self.start()?;
                }
            }
            Request::DeleteProfile { id } => {
                let mut next = self.profile.clone();
                next.profiles.retain(|p| p.id != id);
                self.commit(next)?;
            }
            Request::SetDataBudget {
                server_id,
                limit_mb,
                enabled,
            } => {
                let mut next = self.profile.clone();
                let entry = next.budgets.entry(server_id.clone()).or_default();
                entry.server_id = server_id;
                entry.limit_bytes = limit_mb.saturating_mul(1024 * 1024);
                entry.enabled = enabled;
                if entry.used_bytes < entry.limit_bytes {
                    entry.reached100 = false;
                }
                self.commit(next)?;
            }
            Request::ResetDataBudget { server_id } => {
                let mut next = self.profile.clone();
                if let Some(entry) = next.budgets.get_mut(&server_id) {
                    entry.used_bytes = 0;
                    entry.warned80 = false;
                    entry.reached100 = false;
                }
                self.commit(next)?;
            }
            Request::ImportBackup { password, data } => {
                if self.in_session() || self.holding_back() {
                    return Err("Disconnect before restoring.".into());
                }
                let mut payload = features::import_backup(&password, &data)?;
                let mut next = self.profile.clone();
                let local = &self.profile.preferences;
                next.health.clear();
                next.chain.clear();
                next.subscriptions = payload.subscriptions;
                next.subscription_history.clear();
                next.usage.clear();
                next.subscription_fetched_at.clear();
                next.servers = payload.servers;
                next.selected = payload.selected;
                // Keep device-local security and startup preferences instead of
                // letting another device's backup overwrite them silently.
                payload.preferences.kill_switch = local.kill_switch;
                payload.preferences.login = local.login;
                payload.preferences.hotkeys = local.hotkeys;
                payload.preferences.no_history = local.no_history;
                payload.preferences.log_level = local.log_level.clone();
                payload.preferences.system_proxy = local.system_proxy;
                payload.preferences.vpn_bridge = local.vpn_bridge;
                payload.preferences.auto_connect = local.auto_connect;
                payload.preferences.vpn_doh = local.vpn_doh;
                payload.preferences.tray = local.tray;
                payload.preferences.tray_servers = local.tray_servers;
                payload.preferences.vpn_doq = false;
                payload.preferences.udp_priority = false;
                payload.preferences.tun_proxy = false;
                payload.preferences.tun_lan = false;
                payload.preferences.local_lan = false;
                if payload.preferences.tun {
                    payload.preferences.vpn_bridge = false;
                }
                if payload.preferences.vpn_bridge {
                    payload.preferences.system_proxy = false;
                }
                next.preferences = payload.preferences;
                next.profiles = payload.profiles;
                next.budgets = payload.budgets;
                if next.current().is_err() {
                    next.selected = next.servers.first().map(|s| s.id.clone());
                }
                self.commit(next)?;
                self.stop_dns();
            }
            Request::Import { .. } | Request::Refresh { .. } => {
                return Err("Invalid import state.".into())
            }
            Request::Prepared(PreparedRequest(Prepared::Refreshed {
                import,
                url,
                checkpoint,
            })) => {
                let group = &import.group;
                if self.profile.subscriptions.get(group) != Some(&url)
                    || subscriptions::checkpoint(&self.profile, group) != checkpoint
                {
                    return Err("Subscription changed. Refresh again.".into());
                }
                return self.execute(Request::Prepared(PreparedRequest(Prepared::Import(import))));
            }
            Request::Prepared(PreparedRequest(Prepared::Import(import))) => {
                let mut next = self.profile.clone();
                added = import.apply(&mut next)?;
                if self.in_session() {
                    if self.profile.selected.is_some() && self.profile.selected != next.selected {
                        return Err("Disconnect before replacing the active server.".into());
                    }
                    if !self.profile.chain.is_empty() {
                        let old_hops = self.profile.chain_servers()?;
                        let new_hops = next.chain_servers()?;
                        if old_hops.len() != new_hops.len()
                            || old_hops
                                .iter()
                                .zip(new_hops.iter())
                                .any(|(a, b)| a.id != b.id || a.outbound != b.outbound)
                        {
                            return Err("Disconnect before replacing a chain hop.".into());
                        }
                    }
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
            Request::EditOutbound { id, data } => {
                if self.in_session()
                    && (self.profile.selected.as_ref() == Some(&id)
                        || self.profile.chain.contains(&id))
                {
                    return Err("Disconnect before editing this server.".into());
                }
                if data.len() > 131072 {
                    return Err("Invalid outbound".into());
                }
                let mut next = self.profile.clone();
                let old = next
                    .servers
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or("Unknown server.")?;
                if old.locked {
                    return Err("Protected servers cannot be edited.".into());
                }
                let raw: Value = serde_json::from_str(&data).map_err(|_| "Invalid outbound")?;
                if [
                    "outbounds",
                    "inbounds",
                    "routing",
                    "api",
                    "dns",
                    "policy",
                    "stats",
                ]
                .iter()
                .any(|key| raw.get(*key).is_some())
                {
                    return Err("Edit a single outbound object only.".into());
                }
                let parsed = profile::outbound(raw, &old.name)?;
                old.outbound = parsed.outbound;
                old.host = parsed.host;
                old.port = parsed.port;
                self.commit(next)?;
            }
            Request::EditServer { edit } => {
                let mut next = self.profile.clone();
                let is_active = next.selected.as_deref() == Some(edit.id.as_str())
                    || next.chain.iter().any(|id| id == &edit.id);
                let server = next
                    .servers
                    .iter_mut()
                    .find(|s| s.id == edit.id)
                    .ok_or("Unknown server.")?;
                server.apply_edit(&edit)?;
                self.commit(next)?;
                if is_active && self.engine.running() {
                    self.engine.stop(false);
                    self.start()?;
                }
            }
            Request::DuplicateServer { id } => {
                let mut next = self.profile.clone();
                let source = next
                    .servers
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .ok_or("Unknown server.")?;
                if source.locked {
                    return Err("Protected servers cannot be duplicated.".into());
                }
                let mut copy = source;
                copy.id = uuid::Uuid::new_v4().to_string();
                copy.name = format!("{} (Copy)", copy.name);
                copy.group.clear();
                next.servers.push(copy);
                self.commit(next)?;
            }
            Request::RestoreSubscription { group, id } => {
                let mut next = self.profile.clone();
                subscriptions::restore(&mut next, &group, &id)?;
                if self.in_session() {
                    let active = self.profile.current().ok();
                    let retained = next.current().ok();
                    if !active
                        .zip(retained)
                        .is_some_and(|(a, b)| a.id == b.id && a.outbound == b.outbound)
                    {
                        return Err("Disconnect before replacing the active server.".into());
                    }
                    if !self.profile.chain.is_empty() {
                        let old_hops = self.profile.chain_servers()?;
                        let new_hops = next.chain_servers()?;
                        if old_hops.len() != new_hops.len()
                            || old_hops
                                .iter()
                                .zip(new_hops.iter())
                                .any(|(a, b)| a.id != b.id || a.outbound != b.outbound)
                        {
                            return Err("Disconnect before replacing a chain hop.".into());
                        }
                    }
                }
                self.commit(next)?;
            }
            Request::Unsubscribe { group } => {
                let mut next = self.profile.clone();
                next.subscriptions
                    .remove(&group)
                    .ok_or("Unknown subscription.")?;
                next.locked_subscriptions.remove(&group);
                next.usage.remove(&group);
                next.subscription_fetched_at.remove(&group);
                next.subscription_history.remove(&group);
                next.servers.retain(|s| s.group != group);
                if self.in_session() && !next.chain.is_empty() && next.chain_servers().is_err() {
                    return Err("Disconnect before removing a chain hop.".into());
                }
                if next.current().is_err() {
                    if self.in_session() {
                        return Err("Disconnect before removing the active server.".into());
                    }
                    next.selected = next.servers.first().map(|s| s.id.clone());
                }
                self.commit(next)?;
            }
            Request::SetChain { ids } => {
                if self.in_session() || self.holding_back() {
                    return Err("Disconnect before editing the chain.".into());
                }
                let mut next = self.profile.clone();
                if let Some(last) = ids.last() {
                    next.selected = Some(last.clone());
                }
                next.chain = ids;
                next.chain_servers()?;
                self.commit(next)?;
            }
            Request::Select { id } => {
                if !self.profile.chain.is_empty() && self.profile.chain.last() != Some(&id) {
                    return Err("Turn off Chain Tunnel before switching servers.".into());
                }
                if !self.profile.servers.iter().any(|s| s.id == id) {
                    return Err("Server no longer exists.".into());
                }
                if self.profile.selected.as_ref() != Some(&id) {
                    let mut next = self.profile.clone();
                    next.selected = Some(id);
                    self.check_transport_change(&next)?;
                    self.commit(next)?;
                    if self.engine.running() {
                        self.record_timeline("switched", "Switched active server");
                        self.engine.stop(false);
                        self.start()?;
                    }
                }
            }
            Request::CleanFailed { ids } => {
                let mut next = self.profile.clone();
                let ids: std::collections::HashSet<_> = ids.into_iter().collect();
                let selected = next.selected.clone();
                let chain: std::collections::HashSet<_> = next.chain.iter().cloned().collect();
                next.servers.retain(|s| {
                    s.favorite
                        || !s.group.is_empty()
                        || selected.as_ref() == Some(&s.id)
                        || chain.contains(&s.id)
                        || !ids.contains(&s.id)
                });
                self.commit(next)?;
            }
            Request::Remove { id } => {
                let mut next = self.profile.clone();
                if self.in_session()
                    && (next.selected.as_ref() == Some(&id) || next.chain.contains(&id))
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
                if preferences.vpn_doq {
                    preferences.vpn_doh = false;
                }
                if preferences.tun {
                    preferences.vpn_bridge = false;
                }
                if preferences.vpn_bridge {
                    preferences.local_lan = false;
                    preferences.system_proxy = false;
                }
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
                if !matches!(preferences.sub_auto_refresh_hours, 0 | 6 | 12 | 24) {
                    return Err("Invalid subscription refresh interval.".into());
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
                    system::startup(preferences.login, self.host.is_native())?;
                }
                dns::clean(&mut preferences.dns_servers);
                let restart = previous.tun != preferences.tun
                    || previous.ipv6 != preferences.ipv6
                    || previous.vpn_doh != preferences.vpn_doh
                    || previous.vpn_doq != preferences.vpn_doq
                    || previous.block_quic != preferences.block_quic
                    || previous.udp_priority != preferences.udp_priority
                    || previous.log_level != preferences.log_level
                    || previous.vpn_dns() != preferences.vpn_dns()
                    || previous.proxy_address() != preferences.proxy_address()
                    || previous.port != preferences.port
                    || previous.ultra_low_usage != preferences.ultra_low_usage
                    || previous.vpn_bridge != preferences.vpn_bridge
                    || previous.system_proxy != preferences.system_proxy
                    || previous.rules != preferences.rules;
                if previous.kill_switch != preferences.kill_switch {
                    self.switch_lock(preferences.kill_switch)?;
                }
                next.preferences = preferences;
                self.commit(next)?;
                if restart && self.engine.running() {
                    self.engine.stop(false);
                    self.start()?;
                }
            }
        }
        self.settle();
        self.discord.sync(&self.profile, &self.engine);
        let status = self.session_status();
        let dns = self.dns_state();
        let profile = &self.profile;
        let servers: Vec<_> = profile
            .servers
            .iter()
            .map(|s| {
                if s.locked {
                    json!({
                        "chainCompatible": profile::chain_compatible(&s.outbound),
                        "username": "",
                        "password": "",
                        "id": s.id,
                        "name": s.name,
                        "notes": s.notes,
                        "tags": s.tags,
                        "favorite": s.favorite,
                        "group": s.group,
                        "host": if s.provider.is_empty() { "Protected" } else { s.provider.as_str() },
                        "port": 0,
                        "sni": "",
                        "fingerprint": "",
                        "protocol": s.outbound["protocol"],
                        "locked": true,
                        "provider": s.provider,
                    })
                } else {
                    let (username, password) = s.account();
                    json!({
                        "chainCompatible": profile::chain_compatible(&s.outbound),
                        "username": username,
                        "password": password,
                        "id": s.id,
                        "name": s.name,
                        "notes": s.notes,
                        "tags": s.tags,
                        "favorite": s.favorite,
                        "group": s.group,
                        "host": s.host,
                        "port": s.port,
                        "sni": s.sni(),
                        "fingerprint": s.fingerprint(),
                        "protocol": s.outbound["protocol"],
                        "locked": false,
                        "provider": s.provider,
                    })
                }
            })
            .collect();
        Ok(json!({
            "subscriptions":profile.subscriptions.keys().collect::<Vec<_>>(),
            "lockedSubscriptions":profile.locked_subscriptions,
            "subscriptionHistory":profile.subscription_history.iter().map(|(name, entries)| {
                (name, entries.iter().map(|entry| json!({"id":entry.id,"at":entry.at,
                    "restored":entry.restored,"added":entry.added,"removed":entry.removed,"changed":entry.changed}))
                    .collect::<Vec<_>>())
            }).collect::<std::collections::BTreeMap<_, _>>(),
            "usage":profile.usage,
            "subscriptionFetchedAt":profile.subscription_fetched_at,
            "servers":servers, "chain":profile.chain, "selected":profile.selected, "preferences":profile.preferences,
            "discord":profile.discord, "dns":dns,
            "status":status, "added":added, "revision":self.revision,
            "budget":profile.selected.as_ref().and_then(|id|profile.budgets.get(id))
        }))
    }
}

fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join("portable.flag")
        .is_file()
        .then(|| dir.join("KadooBerryData"))
}
