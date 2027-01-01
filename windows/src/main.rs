#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod atlas;
mod automation;
mod deeplink;
mod dns;
mod engine;
mod features;
mod free_configs;
mod killswitch;
mod leak;
mod logs;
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
mod updates;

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

type Shared = Arc<Mutex<Desktop>>;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Request {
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
    Prepared(subscriptions::Import),
    #[serde(skip)]
    Refreshed {
        import: subscriptions::Import,
        url: String,
        checkpoint: Option<String>,
    },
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
    #[serde(skip)]
    VpnDns {
        id: String,
        verdict: Result<u64, String>,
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
            self.app.exit(0);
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
            Request::VpnDns { id, verdict } => {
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
            Request::Refreshed {
                import,
                url,
                checkpoint,
            } => {
                let group = &import.group;
                if self.profile.subscriptions.get(group) != Some(&url)
                    || subscriptions::checkpoint(&self.profile, group) != checkpoint
                {
                    return Err("Subscription changed. Refresh again.".into());
                }
                return self.execute(Request::Prepared(import));
            }
            Request::Prepared(import) => {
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
                if ["outbounds", "inbounds", "routing", "api", "dns", "policy", "stats"]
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
                if self.in_session()
                    && !next.chain.is_empty()
                    && next.chain_servers().is_err()
                {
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
                    system::startup(preferences.login)?;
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

#[tauri::command]
async fn dispatch(request: Request, state: State<'_, Shared>) -> Result<Value, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Fetch and parse off the session lock, so a slow feed never prevents disconnect.
        let request = match request {
            Request::Import {
                text,
                group,
                password,
            } => Request::Prepared(subscriptions::prepare_with_password(
                &text,
                &group,
                password.as_deref(),
            )?),
            Request::Refresh { group } => {
                let (url, checkpoint) = {
                    let client = shared.lock().map_err(|_| "Session unavailable.")?;
                    let url = client
                        .profile
                        .subscriptions
                        .get(&group)
                        .cloned()
                        .ok_or("Subscription removed.")?;
                    (url, subscriptions::checkpoint(&client.profile, &group))
                };
                let import = subscriptions::prepare(&url, &group)?;
                Request::Refreshed {
                    import,
                    url,
                    checkpoint,
                }
            }
            // Without a live TUN session there is no VPN to share the DNS with.
            Request::ConnectDns {
                id,
                leave_vpn: false,
            } => {
                let session = {
                    let client = shared.lock().map_err(|_| "Session unavailable.")?;
                    let prefs = &client.profile.preferences;
                    if client.engine.paused() && prefs.tun {
                        return Err("Resume or disconnect the VPN first.".into());
                    }
                    if client.recovery.is_some() && prefs.tun {
                        return Err("Wait for the VPN to reconnect, or disconnect it first.".into());
                    }
                    if client.engine.running() && prefs.tun {
                        let chain: Vec<profile::Server> = client
                            .profile
                            .chain_servers()?
                            .into_iter()
                            .cloned()
                            .collect();
                        Some((
                            client.folder.clone(),
                            client.profile.current()?.clone(),
                            prefs.clone(),
                            client.find_dns(&id)?,
                            chain,
                        ))
                    } else {
                        None
                    }
                };
                match session {
                    None => Request::ConnectDns {
                        id,
                        leave_vpn: false,
                    },
                    Some((folder, server, prefs, dns, chain)) => Request::VpnDns {
                        id,
                        verdict: match dns.vpn_block(prefs.ipv6) {
                            Some(reason) => Err(reason.into()),
                            None => engine::probe_dns(&folder, &server, &prefs, &dns, &chain),
                        },
                    },
                }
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

/// Returns copied text only when it is a new configuration link, so the interface
/// never sees anything else on the clipboard.
#[tauri::command]
async fn copied_config(state: State<'_, Shared>) -> Result<Option<String>, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) else {
            return Ok(None);
        };
        if !subscriptions::is_config_link(&text) {
            return Ok(None);
        }
        let client = shared.lock().map_err(|_| "Session unavailable.")?;
        Ok((!subscriptions::already_imported(&text, &client.profile)).then_some(text))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn lan_info(state: State<'_, Shared>) -> Result<Value, String> {
    let port = state
        .lock()
        .map_err(|_| "Session unavailable.")?
        .profile
        .preferences
        .port;
    Ok(system::lan_info(port))
}

#[tauri::command]
fn export_server(id: String, state: State<'_, Shared>) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    let server = client
        .profile
        .servers
        .iter()
        .find(|s| s.id == id)
        .ok_or("Unknown server.")?;
    if server.locked {
        return Err("Protected servers cannot be shared or exported.".into());
    }
    let link = server.export_share_link();
    let qr = qrcode::QrCode::new(link.as_bytes()).ok().map(|code| {
        use base64::Engine as _;
        let svg = code
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(480, 480)
            .build();
        format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(svg)
        )
    });
    Ok(json!({
        "qr":qr,
        "id": server.id,
        "name": server.name,
        "outbound": server.outbound,
        "shareLink": link,
        "qrPayload": link,
    }))
}

#[tauri::command]
fn seal_peek(link: String) -> Result<Value, String> {
    seal::peek(&link).map(|p| json!(p))
}

#[tauri::command]
async fn seal_create(
    kind: String,
    payload: String,
    name: Option<String>,
    provider: Option<String>,
    user_password: Option<String>,
    creator_password: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        seal::create(
            &kind,
            &payload,
            name.as_deref().unwrap_or(""),
            provider.as_deref().unwrap_or(""),
            user_password.as_deref(),
            creator_password.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn seal_inspect(link: String, creator_password: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        seal::inspect(&link, &creator_password).map(|c| json!(c))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn free_scan(
    sources: Option<Vec<String>>,
    state: State<'_, Shared>,
) -> Result<Value, String> {
    let (folder, prefs) = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        (client.folder.clone(), client.profile.preferences.clone())
    };
    tauri::async_runtime::spawn_blocking(move || {
        free_configs::scan(&folder, &prefs, sources).map(|r| json!(r))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn free_dead_count(state: State<'_, Shared>) -> Result<usize, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(free_configs::dead_count(&client.folder))
}

#[tauri::command]
fn free_clear_dead(state: State<'_, Shared>) -> Result<usize, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(free_configs::clear_dead_db(&client.folder))
}

#[tauri::command]
fn free_sources() -> Vec<&'static str> {
    free_configs::DEFAULT_SOURCES.to_vec()
}

#[tauri::command]
async fn traffic(state: State<'_, Shared>) -> Result<Value, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut client = shared.lock().map_err(|_| "Session unavailable.")?;
        Ok(client.sample_traffic_and_budget())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn traffic_history(range: Option<String>, state: State<'_, Shared>) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(client
        .engine
        .traffic_history(range.as_deref().unwrap_or("session")))
}

#[tauri::command]
fn simulate_route(target: String, state: State<'_, Shared>) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    features::simulate_route(&target, &client.profile.preferences)
}

#[tauri::command]
fn list_profiles(state: State<'_, Shared>) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(json!({
        "presets": features::ConnectionProfile::builtin_presets(),
        "custom": client.profile.profiles,
    }))
}

#[tauri::command]
fn list_budgets(state: State<'_, Shared>) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(json!(client.profile.budgets))
}

#[tauri::command]
fn widget_state(state: State<'_, Shared>) -> Result<Value, String> {
    let mut client = state.lock().map_err(|_| "Session unavailable.")?;
    let status = client.session_status();
    let (up_bps, down_bps) = client.engine.last_bps();
    let server = client.profile.current().ok().cloned();
    let budget_pct = server
        .as_ref()
        .and_then(|s| client.profile.budgets.get(&s.id))
        .filter(|b| b.enabled && b.limit_bytes > 0)
        .map(|b| b.percent());
    Ok(json!({
        "phase": status["phase"],
        "blocked": status["blocked"],
        "elapsed": status["elapsed"],
        "resumeAtMs": status["resumeAtMs"],
        "pauseRemainingSec": status["pauseRemainingSec"],
        "serverId": server.as_ref().map(|s| &s.id),
        "serverName": server.as_ref().map(|s| s.name.as_str()).unwrap_or(""),
        "upBps": up_bps,
        "downBps": down_bps,
        "ultraLowUsage": client.profile.preferences.ultra_low_usage,
        "budgetPercent": budget_pct,
    }))
}

// Creating a window from a synchronous command deadlocks WebView2 on Windows and
// leaves the new window blank, so this command must stay async.
#[tauri::command]
async fn toggle_mini_window(show: Option<bool>, app: tauri::AppHandle) -> Result<bool, String> {
    system::toggle_mini_window(&app, show)
}

#[tauri::command]
fn timeline(limit: Option<usize>, state: State<'_, Shared>) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(json!(client.timeline.list(limit.unwrap_or(50))))
}

#[tauri::command]
fn clear_timeline(state: State<'_, Shared>) -> Result<(), String> {
    let mut client = state.lock().map_err(|_| "Session unavailable.")?;
    client.timeline.clear();
    Ok(())
}

#[tauri::command]
fn server_health(id: Option<String>, state: State<'_, Shared>) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    if let Some(sid) = id {
        let server = client
            .profile
            .servers
            .iter()
            .find(|s| s.id == sid)
            .ok_or("Unknown server.")?;
        let h = client.profile.health.get(&sid).cloned().unwrap_or_default();
        return Ok(h.summary(&server.id, &server.name));
    }
    let list: Vec<Value> = client
        .profile
        .servers
        .iter()
        .map(|s| {
            let h = client
                .profile
                .health
                .get(&s.id)
                .cloned()
                .unwrap_or_default();
            h.summary(&s.id, &s.name)
        })
        .collect();
    Ok(json!(list))
}

#[tauri::command]
fn clear_server_health(id: Option<String>, state: State<'_, Shared>) -> Result<(), String> {
    let mut client = state.lock().map_err(|_| "Session unavailable.")?;
    if let Some(sid) = id {
        client.profile.health.remove(&sid);
    } else {
        client.profile.health.clear();
    }
    let _ = storage::save(&client.folder, &client.profile);
    Ok(())
}

#[tauri::command]
async fn save_backup(password: String, state: State<'_, Shared>) -> Result<bool, String> {
    let profile = state
        .lock()
        .map_err(|_| "Session unavailable.")?
        .profile
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let data = features::export_backup(&password, &profile)?;
        system::save_backup_file(&data)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn export_backup(password: String, state: State<'_, Shared>) -> Result<String, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    features::export_backup(&password, &client.profile)
}

#[tauri::command]
async fn check_update(state: State<'_, Shared>, beta: Option<bool>) -> Result<Value, String> {
    let route = updates::direct_route(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        updates::check(route.as_ref(), beta.unwrap_or(false)).map(|info| json!(info))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn quality_check(state: State<'_, Shared>, service: String) -> Result<Value, String> {
    let error = "Test unavailable";
    let tunnel = {
        let client = state.lock().map_err(|_| error)?;
        if client.profile.preferences.ultra_low_usage || system::private_session() {
            return Err(error.into());
        }
        client.engine.tunnel().ok_or(error)?
    };
    tauri::async_runtime::spawn_blocking(move || -> Result<Value,String> {
        if service=="quality" {
            let mut samples=Vec::new();
            let mut exits=Vec::new();
            let mut country=None;
            for _ in 0..3 {
                let start=std::time::Instant::now();
                let answer=leak::public_ip(Some(&tunnel)).map_err(|_|error)?;
                samples.push(start.elapsed().as_millis() as u64);
                exits.push(answer.ip);
                country=answer.country;
            }
            let stable=exits.windows(2).all(|pair|pair[0]==pair[1]);
            let variation=(samples[1].abs_diff(samples[0])+samples[2].abs_diff(samples[1]))/2;
            samples.sort_unstable();
            return Ok(json!({"country":country,"median":samples[1],"variation":variation,"stable":stable}));
        }
        let (url,expected)=match service.as_str() {
            "Telegram"=>("https://web.telegram.org/",200),
            "X"=>("https://x.com/",200),
            "Instagram"=>("https://www.instagram.com/",200),
            "YouTube"=>("https://www.youtube.com/generate_204",204),
            _=>return Err(error.into())
        };
        let status=reqwest::blocking::Client::builder().proxy(tunnel.proxy()?)
            .redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(10))
            .build().map_err(|_|error)?.get(url).send().map_err(|_|error)?.status();
        if status.as_u16()!=expected && !(expected==200 && matches!(status.as_u16(),301|302|303|307|308)){return Err(error.into());}
        Ok(json!({"reachable":true}))
    }).await.map_err(|_|error)?
}

#[tauri::command]
async fn path_test(state: State<'_, Shared>) -> Result<[Option<u64>; 3], String> {
    let tunnel = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        if client.profile.preferences.ultra_low_usage {
            return Err("Disabled in Ultra Low Usage mode.".into());
        }
        client.engine.tunnel().ok_or("Connect to a server first.")?
    };
    tauri::async_runtime::spawn_blocking(move || tunnel.path_test())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn speed_sample(upload: bool, state: State<'_, Shared>) -> Result<f64, String> {
    let tunnel = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        if client.profile.preferences.ultra_low_usage {
            return Err("Disabled in Ultra Low Usage mode.".into());
        }
        client.engine.tunnel().ok_or("Connect to a server first.")?
    };
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::Read;
        let client = reqwest::blocking::Client::builder()
            .proxy(tunnel.proxy()?)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|_| "Test unavailable")?;
        let size = if upload { 1_000_000 } else { 4_000_000 };
        let request = if upload {
            client
                .post("https://speed.cloudflare.com/__up")
                .body(vec![0u8; size])
        } else {
            client.get("https://speed.cloudflare.com/__down?bytes=4000000")
        };
        let start = Instant::now();
        let response = request.send().map_err(|_| "Speed test failed")?;
        if !response.status().is_success() {
            return Err("Speed test failed".to_string());
        }
        if !upload {
            let copied = std::io::copy(&mut response.take(size as u64 + 1), &mut std::io::sink())
                .map_err(|_| "Download interrupted.")?;
            if copied != size as u64 {
                return Err("Download interrupted.".into());
            }
        }
        Ok(size as f64 * 8.0 / start.elapsed().as_secs_f64().max(0.001) / 1e6)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn map_origin(state: State<'_, Shared>) -> Result<Value, String> {
    let (live_route, cached) = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        let prefs = &client.profile.preferences;
        let cached = client.regular_ips.first().cloned();
        if !client.engine.running() || client.engine.recovering || prefs.ultra_low_usage {
            return Err("Origin unavailable.".into());
        }
        if prefs.kill_switch || client.holding_back() {
            (None, cached)
        } else if prefs.tun {
            (Some(client.engine.origin_route.clone()), cached)
        } else {
            (Some(None), cached)
        }
    };
    tauri::async_runtime::spawn_blocking(move || {
        let found = match live_route {
            Some(Some(route)) => leak::origin(Some(&route)).ok().or(cached),
            Some(None) => leak::origin(None).ok().or(cached),
            None => cached,
        }
        .ok_or("Origin unavailable.")?;
        let place = atlas::lookup(found.ip);
        let country = found
            .country
            .or_else(|| Some(place.as_ref()?["code"].as_str()?.to_owned()));
        // The source IP itself stays out of the webview.
        Ok(json!({"country":country,"place":place}))
    })
    .await
    .map_err(|e| e.to_string())?
}

// A UDP connect only asks the OS for the route. No datagrams are sent.
// Report a change counter, never a LAN address.
#[tauri::command]
fn network_epoch() -> u64 {
    use std::{net::UdpSocket, sync::Mutex};
    static LAST: Mutex<(Option<std::net::IpAddr>, u64)> = Mutex::new((None, 0));
    let local = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("1.1.1.1:443")?;
            s.local_addr()
        })
        .ok()
        .map(|addr| addr.ip());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != local {
        last.0 = local;
        last.1 = last.1.wrapping_add(1);
    }
    last.1
}

#[tauri::command]
async fn public_ip(state: State<'_, Shared>) -> Result<Value, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let tunnel = {
            let client = shared.lock().map_err(|_| "Session unavailable.")?;
            let tunnel = client.engine.tunnel();
            // Asking directly would go around the Kill Switch, or fail because of it.
            if tunnel.is_none() && (client.engine.recovering || client.holding_back()) {
                return Err("The VPN is down at the moment.".into());
            }
            tunnel
        };
        let found = leak::public_ip(tunnel.as_ref())?;
        if tunnel.is_none() {
            if let Ok(mut client) = shared.lock() {
                if !client.engine.running() && client.regular_ips.is_empty() {
                    client.regular_ips.push(found.clone());
                }
            }
            std::thread::spawn(move || {
                let regular = leak::public_ips(None);
                if !regular.is_empty() {
                    if let Ok(mut client) = shared.lock() {
                        // The session may have changed during the lookup.
                        if !client.engine.running() {
                            client.regular_ips = regular;
                        }
                    }
                }
            });
        }
        let place = atlas::lookup(found.ip);
        let country = found
            .country
            .or_else(|| Some(place.as_ref()?["code"].as_str()?.to_owned()));
        Ok(json!({"ip":found.ip,"country":country,"vpn":tunnel.is_some(),"place":place}))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Prepare the test and open its page. Returns the page's address for a browser that did not open.
#[tauri::command]
async fn start_leak_test(state: State<'_, Shared>) -> Result<String, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (tunnel, mut regular, tun) = {
            let client = shared.lock().map_err(|_| "Session unavailable.")?;
            (
                client.engine.tunnel().ok_or("Connect to a server first.")?,
                client.regular_ips.clone(),
                client.profile.preferences.tun,
            )
        };
        // Beside a local proxy the regular connection is still there to ask.
        if !tun {
            regular = leak::public_ips(None);
        }
        let test = leak::Test::new(tunnel, regular)?;
        let url = test.url();
        shared.lock().map_err(|_| "Session unavailable.")?.leak_test = Some(test);
        system::browse(&url);
        Ok(url)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn finish_leak_test(state: State<'_, Shared>) -> Result<leak::Report, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let test = shared
            .lock()
            .map_err(|_| "Session unavailable.")?
            .leak_test
            .take();
        test.ok_or("Start the test again.")?.run()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn core_version() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(engine::version)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ping(id: String, state: State<'_, Shared>) -> Result<u64, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = (|| {
            let (host, port) = {
                let client = shared.lock().map_err(|_| "Session unavailable.")?;
                if client.profile.preferences.ultra_low_usage {
                    return Err("Disabled in Ultra Low Usage mode.".into());
                }
                let server = client
                    .profile
                    .servers
                    .iter()
                    .find(|s| s.id == id)
                    .ok_or("Unknown server.")?;
                if client.profile.preferences.url_test || server.outbound["protocol"] == "tuic" {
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
                .map_err(|_| "Address lookup failed.".to_owned())?;
            let start = Instant::now();
            for addr in endpoints.take(4) {
                if TcpStream::connect_timeout(&addr, Duration::from_secs(3)).is_ok() {
                    return Ok(start.elapsed().as_millis() as u64);
                }
            }
            Err("Timeout".to_owned())
        })();
        if let Ok(mut client) = shared.lock() {
            if client.profile.preferences.no_history || system::private_session() {
                return result;
            }
            client
                .profile
                .health
                .entry(id)
                .or_default()
                .record_ping(result.as_ref().ok().copied());
            let _ = storage::save(&client.folder, &client.profile);
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_language(app: tauri::AppHandle, persian: bool, logo: Option<String>) {
    system::set_language(&app, persian, logo.as_deref());
}

fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join("portable.flag")
        .is_file()
        .then(|| dir.join("KadooBerryData"))
}

fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--watch-system-proxy")) {
        proxy::SystemProxy::watch();
        return;
    }
    // A protocol launch hands its link to the running window instead of
    // opening a second copy of the app.
    if let Some(link) = deeplink::from_args() {
        if deeplink::forward_if_running(&link) {
            return;
        }
        deeplink::set_pending(link);
    }
    deeplink::register_scheme();
    tauri::Builder::default()
        .setup(|app| {
            let folder = match portable_dir() {
                Some(dir) => {
                    std::fs::create_dir_all(&dir)?;
                    dir
                }
                None => app.path().app_local_data_dir()?,
            };
            let engine = Engine::default();
            match proxy::SystemProxy::recover(&folder) {
                Ok(true) => {
                    engine.record("Checked system proxy after an interrupted session".into())
                }
                Err(e) if e.kind() != std::io::ErrorKind::WouldBlock => {
                    engine.report(logs::Level::Warning, format!("Proxy recovery pending: {e}"))
                }
                _ => {}
            }
            let profile = storage::load(&folder).map_err(std::io::Error::other)?;
            // Refresh saved login commands after an executable rename or move.
            if profile.preferences.login {
                let _ = system::startup(true);
            }
            let dns = std::env::args().find_map(|a| a.strip_prefix("--dns=").map(str::to_owned));
            // A restart for DNS alone must not bring up the VPN instead.
            let startup = (profile.preferences.auto_connect && dns.is_none())
                || std::env::args().any(|a| a == "--connect");
            let client = Arc::new(Mutex::new(Desktop {
                app: app.handle().clone(),
                folder: folder.clone(),
                profile,
                engine,
                resolver: Engine::default(),
                resolver_id: None,
                discord: presence::Presence::new(),
                timeline: features::Timeline::default(),
                lock: None,
                health: recovery::Health::new(Instant::now()),
                recovery: None,
                live: false,
                revision: 0,
                regular_ips: Vec::new(),
                leak_test: None,
            }));
            client.lock().unwrap().pause_history();
            app.manage(client.clone());
            deeplink::start_server(&folder, app.handle().clone());
            if let Err(err) = system::tray(app.handle()) {
                if let Ok(c) = client.lock() {
                    c.engine.report(
                        logs::Level::Warning,
                        format!("System tray unavailable: {err}"),
                    );
                }
            }
            system::monitor(client, startup, dns);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                if window.app_handle().tray_by_id("main").is_some()
                    && window
                        .state::<Shared>()
                        .lock()
                        .is_ok_and(|c| c.profile.preferences.tray)
                {
                    api.prevent_close();
                    let _ = window.hide();
                } else if let Some(mini) = window.get_webview_window("mini") {
                    let _ = mini.destroy();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            dispatch,
            deeplink::take_pending_import,
            countries,
            ping,
            validate_routes,
            running_apps,
            browse_app,
            copied_config,
            lan_info,
            export_server,
            traffic,
            traffic_history,
            simulate_route,
            list_profiles,
            list_budgets,
            widget_state,
            toggle_mini_window,
            timeline,
            clear_timeline,
            server_health,
            clear_server_health,
            export_backup,
            save_backup,
            set_language,
            system::tray_privacy,
            check_update,
            public_ip,
            map_origin,
            network_epoch,
            remote_backup::webdav_backup,
            probe::network_echo,
            automation::local_control,
            path_test,
            quality_check,
            speed_sample,
            start_leak_test,
            finish_leak_test,
            core_version,
            updates::install_update,
            seal_peek,
            seal_create,
            seal_inspect,
            free_scan,
            free_dead_count,
            free_clear_dead,
            free_sources
        ])
        .build(tauri::generate_context!())
        .expect("KadooBerry could not load its profile")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &event {
                for url in urls {
                    deeplink::deliver(app, deeplink::unwrap(url.as_str()));
                }
            }
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<Shared>();
                if let Ok(mut client) = state.lock() {
                    client.resolver.stop(false);
                    client.engine.stop(false);
                    client.lock = None;
                };
            }
        });
}
