use crate::{
    dns::{self, DnsServer},
    features::{now_ms, TrafficHistory, TrafficPoint},
    leak::Tunnel,
    logs::{Entry, Level, Log},
    profile::{Preferences, Server, AD_BLOCK_DOMAINS, GEOIP},
    system,
};
use serde_json::{json, Value};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::{IpAddr, Ipv4Addr, TcpListener, ToSocketAddrs},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
#[cfg(target_os = "windows")]
use windows_sys::Win32::System::{
    Console::{AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, CTRL_BREAK_EVENT},
    Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW},
};

#[cfg(target_os = "windows")]
const XRAY_BIN: &str = "xray.exe";
#[cfg(not(target_os = "windows"))]
const XRAY_BIN: &str = "xray";

fn configure_hidden(cmd: &mut Command, new_group: bool) -> &mut Command {
    #[cfg(target_os = "windows")]
    {
        let flags = if new_group {
            CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
        } else {
            CREATE_NO_WINDOW
        };
        cmd.creation_flags(flags);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = new_group;
    cmd
}

/// HTTP proxies cannot carry UDP and many SOCKS proxies refuse it, so names are
/// looked up over TCP. DNS over HTTPS covers proxies that only allow port 443.
fn dns_without_udp(dns: &mut Value) {
    let servers: Vec<String> = dns["servers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .flat_map(|address| {
            let host = if address.contains(':') {
                format!("[{address}]")
            } else {
                address.to_owned()
            };
            [format!("tcp://{host}"), format!("https://{host}/dns-query")]
        })
        .collect();
    dns["servers"] = json!(servers);
    dns["enableParallelQuery"] = json!(true);
}

fn server_hosts(server: &Server) -> Vec<(String, u16)> {
    let mut hosts = vec![(server.host.clone(), server.port)];
    if server.outbound["protocol"] == "wireguard" {
        if let Some(peers) = server.outbound["settings"]["peers"].as_array() {
            for peer in peers {
                if let Some(ep) = peer["endpoint"].as_str() {
                    if let Some((h, p)) = ep.rsplit_once(':') {
                        let host = h.trim_matches(|c| c == '[' || c == ']').to_string();
                        let port = p.parse::<u16>().unwrap_or(server.port);
                        if !host.is_empty() && !hosts.iter().any(|(eh, _)| eh == &host) {
                            hosts.push((host, port));
                        }
                    }
                }
            }
        }
    }
    hosts
}

fn server_addresses(host: &str, port: u16) -> Vec<IpAddr> {
    let mut found: Vec<IpAddr> = (host, port)
        .to_socket_addrs()
        .map(|list| list.map(|a| a.ip()).collect())
        .unwrap_or_default();
    found.dedup();
    found
}

// Preserve saved links and backup data. Only the runtime copy is adapted
// to the flat outbound format of Xray 26.12.22.
fn runtime_outbound(source: &Value) -> Value {
    let mut outbound = source.clone();
    let key = match source["protocol"].as_str() {
        Some("vless" | "vmess") => "vnext",
        Some("socks" | "http" | "trojan" | "shadowsocks") => "servers",
        _ => return outbound,
    };
    if let Some(settings) = outbound["settings"].as_object_mut() {
        if let Some(rows) = settings.remove(key) {
            if let Some(server) = rows[0].as_object() {
                settings.extend(server.clone());
            }
        }
        if let Some(users) = settings.remove("users") {
            if let Some(user) = users[0].as_object() {
                settings.extend(user.clone());
            }
        }
    }
    outbound
}

fn config(
    server: &Server,
    prefs: &Preferences,
    stats_port: Option<u16>,
    addresses: &[IpAddr],
) -> Value {
    let p = prefs.port;
    let mut inbounds = Vec::new();
    if let Some(listen) = prefs.proxy_address() {
        inbounds.push(json!({"tag":"socks","listen":listen,"port":p,"protocol":"socks","settings":{"udp":true}}));
        inbounds
            .push(json!({"tag":"http","listen":listen,"port":p+1,"protocol":"http","settings":{}}));
    }
    if let Some(api_port) = stats_port {
        inbounds.push(json!({
            "tag":"api-in","listen":"127.0.0.1","port":api_port,
            "protocol":"dokodemo-door","settings":{"address":"127.0.0.1"}
        }));
    }
    if prefs.tun {
        #[cfg(target_os = "windows")]
        inbounds.push(json!({"tag":"tun","protocol":"tun","settings":{
            "name":"KadooBerry", "mtu":1500, "gateway":["172.19.0.1/30","fd00:ac13::1/126"],
            "dns":prefs.vpn_dns(),"autoSystemRoutingTable":["0.0.0.0/0","::/0"], "autoSystemWfpBlockLeak":["dns"],
            "autoOutboundsInterface":"auto"
        }}));
        #[cfg(not(target_os = "windows"))]
        inbounds.push(json!({"tag":"tun","protocol":"tun","settings":{
            "name":"kasrang0", "mtu":1500, "gateway":["172.19.0.1/30","fd00:ac13::1/126"],
            "dns":prefs.vpn_dns(),"autoSystemRoutingTable":["0.0.0.0/0","::/0"],
            "autoSystemDnsToGateway":system::resolved(),"autoOutboundsInterface":"auto"
        }}));
    }
    let rules = &prefs.rules;
    let ads_active = rules.domains_enabled && rules.block_ads;
    if rules.domains_enabled
        && (!rules.direct.is_empty() || !rules.blocked.is_empty() || ads_active)
    {
        for inbound in &mut inbounds {
            if inbound["tag"] != "api-in" {
                inbound["sniffing"] =
                    json!({"enabled":true,"routeOnly":true,"destOverride":["http","tls","quic"]});
            }
        }
    }
    let mut destinations: Vec<String> = Vec::new();
    if rules.ip_enabled && (prefs.tun || !prefs.vpn_bridge) {
        destinations.extend(
            rules
                .countries
                .iter()
                .map(|code| format!("geoip:{}", code.to_ascii_lowercase())),
        );
        destinations.extend(rules.networks.iter().cloned());
    }
    let mut routes = vec![
        json!({"type":"field","inboundTag":["dns-in"],"outboundTag":"proxy"}),
        json!({"type":"field","port":53,"outboundTag":"dns-out"}),
    ];
    if stats_port.is_some() {
        routes.insert(
            0,
            json!({"type":"field","inboundTag":["api-in"],"outboundTag":"api"}),
        );
    }
    if ads_active {
        let ad_domains: Vec<_> = AD_BLOCK_DOMAINS
            .iter()
            .map(|d| format!("domain:{d}"))
            .collect();
        routes.push(json!({"type":"field","domain":ad_domains,"outboundTag":"block"}));
    }
    if rules.domains_enabled {
        for (domains, target) in [(&rules.blocked, "block"), (&rules.direct, "direct")] {
            if target == "direct" && !prefs.tun && prefs.vpn_bridge {
                continue;
            }
            if !domains.is_empty() {
                let names = domains
                    .iter()
                    .map(|name| format!("domain:{name}"))
                    .collect::<Vec<_>>();
                routes.push(json!({"type":"field","domain":names,"outboundTag":target}));
            }
        }
    }
    if !destinations.is_empty() {
        routes.push(json!({"type":"field","ip":destinations,"outboundTag":"direct"}));
    }
    if !prefs.ipv6 {
        routes.push(json!({"type":"field","ip":["::/0"],"outboundTag":"block"}));
    }
    if prefs.block_quic {
        routes.push(json!({"type":"field","network":"udp","port":443,"outboundTag":"block"}));
    }
    if !prefs.tun && prefs.vpn_bridge {
        routes.push(json!({"type":"field","ip":["geoip:private"],"outboundTag":"block"}));
    } else {
        routes.push(json!({"type":"field","ip":["geoip:private"],"outboundTag":"direct"}));
    }
    let active_apps = rules.active_apps();
    if prefs.tun && rules.apps_enabled && !active_apps.is_empty() {
        let apps: Vec<&str> = active_apps
            .iter()
            .map(|name| {
                #[cfg(target_os = "windows")]
                {
                    &name[..name.len() - 4]
                }
                #[cfg(not(target_os = "windows"))]
                {
                    name.as_str()
                }
            })
            .collect();
        let matched = if rules.only_listed { "proxy" } else { "direct" };
        routes.push(
            json!({"type":"field","inboundTag":["tun"],"process":apps,"outboundTag":matched}),
        );
        if rules.only_listed {
            routes.push(json!({"type":"field","inboundTag":["tun"],"outboundTag":"direct"}));
        }
    }
    routes.push(json!({"type":"field","network":"tcp,udp","outboundTag":"proxy"}));
    let mut cfg = json!({
        "log":{"loglevel":prefs.log_level.for_core(),"access":"none"},
        "dns":{"tag":"dns-in","servers":prefs.vpn_dns(),"queryStrategy":if prefs.ipv6 {"UseIP"} else {"UseIPv4"}},
        "inbounds":inbounds,
        "outbounds":[runtime_outbound(&server.outbound),{"tag":"direct","protocol":"freedom","streamSettings":{"sockopt":{"domainStrategy":"UseIP"}}},
            {"tag":"dns-out","protocol":"dns"},{"tag":"block","protocol":"freedom","settings":{"firewall":[{"action":"block"}]}}],
        "routing":{"domainStrategy":if destinations.is_empty() {"IPIfNonMatch"} else {"IPOnDemand"},"rules":routes}
    });
    if rules.domains_enabled {
        let mut hosts = serde_json::Map::new();
        for name in &rules.blocked {
            hosts.insert(format!("domain:{name}"), json!(["0.0.0.0", "::"]));
        }
        if ads_active {
            for name in AD_BLOCK_DOMAINS {
                hosts.insert(format!("domain:{name}"), json!(["0.0.0.0", "::"]));
            }
        }
        if !hosts.is_empty() {
            cfg["dns"]["hosts"] = serde_json::Value::Object(hosts);
        }
    }
    if prefs.vpn_doh {
        let resolvers: Vec<_> = prefs
            .vpn_dns()
            .iter()
            .map(|ip| {
                if ip.contains(':') {
                    format!("https://[{ip}]/dns-query")
                } else {
                    format!("https://{ip}/dns-query")
                }
            })
            .collect();
        cfg["dns"]["servers"] = json!(resolvers);
    } else if server.is_proxy() {
        dns_without_udp(&mut cfg["dns"]);
    }
    if !addresses.is_empty() {
        cfg["dns"]["hosts"][format!("full:{}", server.host)] = json!(addresses);
    }
    if stats_port.is_some() {
        cfg["stats"] = json!({});
        cfg["api"] = json!({"tag":"api","services":["StatsService"]});
        cfg["policy"] = json!({
            "system":{
                "statsOutboundUplink":true,
                "statsOutboundDownlink":true
            }
        });
    }
    cfg
}

/// A connection check for one launch of the core.
#[derive(Clone)]
pub struct Probe {
    pub tunnel: Tunnel,
    pub session: u64,
}

/// Let the Kill Switch recognise the core's own connections.
#[cfg(not(target_os = "windows"))]
fn mark_outbounds(cfg: &mut Value) {
    for outbound in cfg["outbounds"].as_array_mut().into_iter().flatten() {
        if matches!(outbound["protocol"].as_str(), Some("dns" | "blackhole"))
            || outbound["tag"] == "block"
        {
            continue;
        }
        for key in ["streamSettings", "sockopt"] {
            // Imported configurations may leave either one out, or set it to null.
            let parent = if key == "sockopt" {
                &mut outbound["streamSettings"]
            } else {
                &mut *outbound
            };
            if !parent[key].is_object() {
                parent[key] = json!({});
            }
        }
        outbound["streamSettings"]["sockopt"]["mark"] = json!(crate::killswitch::MARK);
    }
}

pub fn transport_exe() -> Result<PathBuf, String> {
    let path = xray()?.with_file_name(if cfg!(windows) {
        "kb-transport.exe"
    } else {
        "kb-transport"
    });
    path.is_file()
        .then_some(path)
        .ok_or_else(|| "TUIC transport unavailable.".into())
}

struct Transport(Child);
impl Drop for Transport {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Transport {
    fn open(
        folder: &Path,
        server: &Server,
        tun: bool,
        addresses: &[IpAddr],
    ) -> Result<(Self, Value), String> {
        let error = "TUIC transport unavailable.";
        let mut options = server.outbound["settings"].clone();
        if !options.is_object() {
            return Err(error.into());
        }
        options["tun"] = json!(tun);
        if let Some(address) = addresses.first() {
            if options["sni"].as_str().unwrap_or_default().is_empty() {
                options["sni"] = json!(server.host);
            }
            options["address"] = json!(address);
        }
        options["doqPort"] = json!(0);
        let elevate = cfg!(target_os = "linux") && tun && !system::admin();
        let (transport, port, secret) = Self::spawn(folder, &options, elevate)?;
        if secret.len() != 64 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(error.into());
        }
        Ok((
            transport,
            json!({"tag":"proxy","protocol":"socks","settings":{
            "address":"127.0.0.1","port":port,"user":"kb","pass":secret}}),
        ))
    }
    fn dns(folder: &Path, config: &mut Value) -> Result<Self, String> {
        let port = std::net::UdpSocket::bind("127.0.0.1:0")
            .and_then(|s| s.local_addr())
            .map_err(|_| "DNS port unavailable.")?
            .port();
        let (process, local, kind) = Self::spawn(folder, &json!({"doqPort":port}), false)
            .map_err(|_| "DNS over QUIC unavailable.")?;
        if kind != "dns" {
            return Err("DNS over QUIC unavailable.".into());
        }
        config["dns"]["servers"] = json!([format!("tcp+local://127.0.0.1:{local}")]);
        config["inbounds"]
            .as_array_mut()
            .ok_or("Missing inbounds.")?
            .push(json!({
                "tag":"encrypted-dns","listen":"127.0.0.1","port":port,"protocol":"dokodemo-door",
                "settings":{"network":"udp","address":"94.140.14.14","port":853}
            }));
        config["routing"]["rules"]
            .as_array_mut()
            .ok_or("Missing routes.")?
            .insert(
                0,
                json!({"type":"field","inboundTag":["encrypted-dns"],"outboundTag":"proxy"}),
            );
        Ok(process)
    }
    fn spawn(folder: &Path, options: &Value, elevate: bool) -> Result<(Self, u16, String), String> {
        let error = "Transport helper unavailable.";
        let bin = transport_exe()?;
        #[cfg(not(target_os = "windows"))]
        let commands = if elevate {
            system::elevated_binary_commands(folder, &bin)?
        } else {
            vec![Command::new(&bin)]
        };
        #[cfg(target_os = "windows")]
        let commands = {
            let _ = (folder, elevate);
            vec![Command::new(&bin)]
        };
        let timeout = if elevate {
            Duration::from_secs(90)
        } else {
            Duration::from_secs(10)
        };
        let total = commands.len();
        let mut last_err = error.to_owned();
        for (index, mut cmd) in commands.into_iter().enumerate() {
            configure_hidden(&mut cmd, false);
            let mut transport = match cmd
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => Self(child),
                Err(_) => continue,
            };
            let Some(pipe) = transport.0.stdout.take() else {
                continue;
            };
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            std::thread::spawn(move || {
                let mut line = String::new();
                if BufReader::new(pipe).read_line(&mut line).is_ok() {
                    let _ = tx.send(line);
                }
            });
            if transport
                .0
                .stdin
                .as_mut()
                .is_none_or(|stdin| writeln!(stdin, "{options}").is_err())
            {
                continue;
            }
            if let Ok(response) = rx.recv_timeout(timeout) {
                if let Some((port, secret)) = response.trim().split_once(' ') {
                    if let Ok(port) = port.parse::<u16>() {
                        if port != 0 {
                            return Ok((transport, port, secret.to_owned()));
                        }
                    }
                }
            }
            let code = transport.0.try_wait().ok().flatten().and_then(|s| s.code());
            if elevate && code == Some(126) {
                return Err("This needs administrator approval. Connection cancelled.".into());
            }
            last_err = error.to_owned();
            if !(elevate && index + 1 < total) {
                break;
            }
        }
        Err(last_err)
    }
}

#[derive(Default)]
pub struct Engine {
    transport: Option<Transport>,
    doq: Option<Transport>,
    #[cfg(windows)]
    qos: Option<crate::qos::Session>,
    child: Option<Child>,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
    exe: Option<PathBuf>,
    stats_port: Option<u16>,
    ultra_low_usage: bool,
    system_proxy: Option<system::SystemProxy>,
    last_sample: Option<(Instant, u64, u64)>,
    last_bps: (u64, u64),
    history: TrafficHistory,
    since: Option<Instant>,
    pub(crate) started_at: u64,
    /// When the disconnect timer runs out. Kept if the connection is lost before that.
    pub ends_at: Option<Instant>,
    resume_at: Option<Instant>,
    resume_at_ms: Option<u64>,
    paused: bool,
    failed: bool,
    /// Set while a lost connection is being brought back.
    pub recovering: bool,
    /// Keep the system proxy in place if the core dies, so apps fail instead of going direct.
    pub hold_proxy: bool,
    launches: u64,
    resolved: HashMap<String, Vec<IpAddr>>,
    logs: Arc<Mutex<Log>>,
    tunnel: Option<Tunnel>,
    update_route: Option<Tunnel>,
    pub(crate) origin_route: Option<Tunnel>,
}

impl Engine {
    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn status(&mut self) -> Value {
        #[cfg(windows)]
        if self.qos.as_mut().is_some_and(|q| q.ended()) {
            self.qos = None;
            self.record("UDP priority unavailable".into());
        }
        if self.running() && self.ends_at.is_some_and(|end| Instant::now() >= end) {
            self.stop(false);
            self.record("Disconnect timer finished".into());
        }
        if self
            .doq
            .as_mut()
            .is_some_and(|t| t.0.try_wait().ok().flatten().is_some())
            || self
                .transport
                .as_mut()
                .is_some_and(|t| t.0.try_wait().ok().flatten().is_some())
        {
            if let Some(child) = self.child.as_mut() {
                let _ = child.kill();
            }
        }
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(exit)) = child.try_wait() {
                self.child = None;
                let proxy = self.system_proxy.take().filter(|_| self.hold_proxy);
                self.stop(false);
                self.system_proxy = proxy;
                self.failed = true;
                self.report(Level::Error, format!("Core stopped ({exit})"));
            }
        }
        let phase = if self.recovering {
            "Reconnecting"
        } else if self.running() {
            "Connected"
        } else if self.paused {
            "Paused"
        } else if self.failed {
            "Connection failed"
        } else {
            "Disconnected"
        };
        let pause_remaining = self
            .resume_at
            .map(|at| at.saturating_duration_since(Instant::now()).as_secs())
            .unwrap_or(0);
        json!({
            "phase": phase,
            "startedAt": self.started_at,
            "connectionId": self.launches,
            "elapsed": self.since.filter(|_| !self.recovering).map_or(0, |time| time.elapsed().as_secs()),
            "resumeAtMs": self.resume_at_ms,
            "pauseRemainingSec": pause_remaining,
        })
    }

    pub fn pause_for(&mut self, minutes: u16) {
        self.stop(true);
        let dur = Duration::from_secs(u64::from(minutes) * 60);
        self.resume_at = Some(Instant::now() + dur);
        self.resume_at_ms = Some(now_ms() + u64::from(minutes) * 60_000);
        self.record(format!("Paused for {minutes} minutes"));
    }

    pub fn due_auto_resume(&mut self) -> bool {
        if self.paused && self.resume_at.is_some_and(|at| Instant::now() >= at) {
            self.resume_at = None;
            self.resume_at_ms = None;
            return true;
        }
        false
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Whether the system proxy still points at a core that is gone.
    pub fn holds_proxy(&self) -> bool {
        self.system_proxy.is_some() && !self.running()
    }

    pub fn release_proxy(&mut self) {
        self.system_proxy = None;
    }

    pub fn probe(&self) -> Option<Probe> {
        let tunnel = self.tunnel().filter(|_| !self.ultra_low_usage)?;
        Some(Probe {
            tunnel,
            session: self.launches,
        })
    }

    /// Total traffic of this session, as of the last sample.
    pub fn bytes(&self) -> (u64, u64) {
        self.last_sample.map_or((0, 0), |(_, up, down)| (up, down))
    }

    /// Find the server before TUN captures DNS, or the Kill Switch holds it back.
    /// Otherwise that would need a lookup through that same server.
    pub fn resolve(&mut self, server: &Server, locked: Option<&[String]>) -> Result<(), String> {
        for (host, port) in server_hosts(server) {
            if host.parse::<IpAddr>().is_ok() {
                continue;
            }
            let found = match locked {
                Some(dns) => dns::lookup(&host, dns),
                None => server_addresses(&host, port),
            };
            if !found.is_empty() {
                self.resolved.insert(host, found);
            } else if host == server.host && !self.knows(server) {
                return Err("Could not find the server’s address. Check your network.".into());
            }
        }
        Ok(())
    }

    /// Whether the server can be reached without another lookup.
    pub fn knows(&self, server: &Server) -> bool {
        self.resolved.contains_key(&server.host) || server.host.parse::<IpAddr>().is_ok()
    }

    /// Record a session that could not even begin.
    pub fn fail(&mut self) {
        let proxy = self.system_proxy.take().filter(|_| self.hold_proxy);
        self.stop(false);
        self.system_proxy = proxy;
        self.failed = true;
    }

    pub fn last_bps(&self) -> (u64, u64) {
        self.last_bps
    }

    pub fn traffic_history(&self, range: &str) -> Value {
        self.history.query(range, self.ultra_low_usage)
    }

    pub fn set_private(&self, paused: bool) {
        self.logs.lock().unwrap().paused = paused;
    }

    pub fn pause_log(&self, paused: bool) {
        let mut log = self.logs.lock().unwrap();
        log.paused = paused || crate::system::private_session();
        if paused {
            log.clear();
        }
    }

    pub fn log(&self, clear: bool) -> Vec<Entry> {
        let mut log = self.logs.lock().unwrap();
        if clear {
            log.clear();
        }
        log.entries()
    }

    pub fn record(&self, message: String) {
        self.report(Level::Info, message);
    }

    pub fn report(&self, level: Level, message: String) {
        self.logs.lock().unwrap().app(level, message);
    }

    /// Move everything another engine logged into this log.
    pub fn absorb(&self, other: &Engine) {
        let entries = other.log(false);
        other.log(true);
        let mut log = self.logs.lock().unwrap();
        entries.into_iter().for_each(|entry| log.push(entry));
    }

    /// The way into the running VPN for the app's own checks.
    pub fn tunnel(&self) -> Option<Tunnel> {
        self.tunnel.clone().filter(|_| self.running())
    }

    pub fn update_route(&self) -> Option<Tunnel> {
        self.update_route.clone().filter(|_| self.running())
    }

    pub fn traffic(&mut self) -> (Value, u64) {
        if self.ultra_low_usage || !self.running() {
            self.last_bps = (0, 0);
            return (
                json!({
                    "enabled": !self.ultra_low_usage,
                    "ultraLowUsage": self.ultra_low_usage,
                    "upBytes": 0,
                    "downBytes": 0,
                    "upBps": 0,
                    "downBps": 0,
                }),
                0,
            );
        }
        let (Some(exe), Some(port)) = (&self.exe, self.stats_port) else {
            return (
                json!({
                    "enabled": false,
                    "ultraLowUsage": self.ultra_low_usage,
                    "upBytes": 0,
                    "downBytes": 0,
                    "upBps": 0,
                    "downBps": 0,
                }),
                0,
            );
        };
        let mut cmd = Command::new(exe);
        cmd.args([
            "api",
            "statsquery",
            "--server",
            &format!("127.0.0.1:{port}"),
            "-pattern",
            "outbound>>>proxy>>>traffic>>>",
        ]);
        let output = configure_hidden(&mut cmd, false).output();
        let mut up_bytes = 0u64;
        let mut down_bytes = 0u64;
        if let Ok(out) = output {
            if let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) {
                if let Some(items) = val["stat"].as_array() {
                    for item in items {
                        let name = item["name"].as_str().unwrap_or("");
                        let value = item["value"]
                            .as_u64()
                            .or_else(|| item["value"].as_str().and_then(|s| s.parse().ok()))
                            .unwrap_or(0);
                        if name.ends_with("uplink") {
                            up_bytes = value;
                        } else if name.ends_with("downlink") {
                            down_bytes = value;
                        }
                    }
                }
            }
        }
        let now = Instant::now();
        let (up_bps, down_bps, delta) = match self.last_sample {
            Some((prev, prev_up, prev_down)) => {
                let dt = now.duration_since(prev).as_secs_f64().max(0.1);
                let du = up_bytes.saturating_sub(prev_up);
                let dd = down_bytes.saturating_sub(prev_down);
                (
                    (du as f64 / dt) as u64,
                    (dd as f64 / dt) as u64,
                    du.saturating_add(dd),
                )
            }
            None => (0, 0, up_bytes.saturating_add(down_bytes)),
        };
        self.last_sample = Some((now, up_bytes, down_bytes));
        self.last_bps = (up_bps, down_bps);
        if !crate::system::private_session() {
            self.history.push(TrafficPoint {
                ts_ms: now_ms(),
                up_bps,
                down_bps,
                up_bytes,
                down_bytes,
            });
        }
        (
            json!({
                "enabled": true,
                "ultraLowUsage": false,
                "upBytes": up_bytes,
                "downBytes": down_bytes,
                "upBps": up_bps,
                "downBps": down_bps,
            }),
            delta,
        )
    }

    pub fn start(
        &mut self,
        folder: &Path,
        server: &Server,
        prefs: &Preferences,
    ) -> Result<(), String> {
        self.start_core(folder, server, prefs, true, &[])
    }

    pub(crate) fn start_core(
        &mut self,
        folder: &Path,
        server: &Server,
        prefs: &Preferences,
        regular_session: bool,
        chain: &[&Server],
    ) -> Result<(), String> {
        if cfg!(target_os = "macos") && prefs.tun {
            return Err("Select Local proxy on macOS.".into());
        }
        let held = self.system_proxy.take().filter(|_| self.hold_proxy);
        self.stop(false);
        self.system_proxy = held;
        self.failed = true;
        let exe = xray()?;
        let snapshot = include_str!("../../app/src/main/assets/geoip.version");
        let assets = folder.join(format!(
            "geoip-{}",
            snapshot.split_whitespace().last().unwrap()
        ));
        fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
        let path = assets.join("geoip.dat");
        if fs::metadata(&path).map(|m| m.len()).ok() != Some(GEOIP.len() as u64) {
            let temp = assets.join(uuid::Uuid::new_v4().to_string());
            fs::write(&temp, GEOIP).map_err(|e| e.to_string())?;
            fs::rename(temp, path).map_err(|e| e.to_string())?;
        }
        let guards = if let Some(bind_ip) = prefs.proxy_address() {
            let bind = |port| {
                TcpListener::bind((bind_ip, port))
                    .map_err(|_| format!("Port {port} is already in use."))
            };
            Some((bind(prefs.port)?, bind(prefs.port + 1)?))
        } else {
            None
        };
        let spare = (regular_session && !prefs.ultra_low_usage)
            .then(|| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok())
            .flatten();
        let stats_port = spare
            .as_ref()
            .and_then(|s| s.local_addr().ok())
            .map(|a| a.port());
        // Hold the other ports meanwhile, so this gets one of its own.
        let tunnel = regular_session.then(Tunnel::new).transpose()?;
        let update_route = if regular_session && prefs.tun {
            // Reserve the health-check port while picking the updater's port.
            let guard = tunnel
                .as_ref()
                .and_then(|entry| TcpListener::bind((Ipv4Addr::LOCALHOST, entry.port())).ok());
            let entry = Tunnel::new()?;
            drop(guard);
            Some(entry)
        } else {
            None
        };
        let origin_route =
            if regular_session && prefs.tun && !prefs.kill_switch && !prefs.ultra_low_usage {
                Tunnel::new().ok().filter(|candidate| {
                    [tunnel.as_ref(), update_route.as_ref()]
                        .into_iter()
                        .flatten()
                        .all(|other| other.port() != candidate.port())
                })
            } else {
                None
            };
        drop((guards, spare));
        let addresses = self
            .resolved
            .get(&server.host)
            .filter(|_| prefs.tun)
            .cloned()
            .unwrap_or_default();
        let mut settings = config(server, prefs, stats_port, &addresses);
        if prefs.tun && server.outbound["protocol"] == "wireguard" {
            for (host, _) in server_hosts(server) {
                if host != server.host {
                    if let Some(addrs) = self.resolved.get(&host) {
                        if !addrs.is_empty() {
                            settings["dns"]["hosts"][format!("full:{host}")] = json!(addrs);
                        }
                    }
                }
            }
        }
        let transport = if server.outbound["protocol"] == "tuic" {
            let (process, outbound) = Transport::open(folder, server, prefs.tun, &addresses)?;
            settings["outbounds"][0] = outbound;
            Some(process)
        } else {
            None
        };
        if !chain.is_empty() {
            // The first dial is physical. Every later outbound dials through its predecessor.
            let outs = settings["outbounds"]
                .as_array_mut()
                .ok_or("Missing outbounds.")?;
            for (index, hop) in chain.iter().enumerate() {
                let mut out = runtime_outbound(&hop.outbound);
                if index > 0 {
                    for key in ["streamSettings", "sockopt"] {
                        let parent = if key == "streamSettings" {
                            &mut out
                        } else {
                            &mut out["streamSettings"]
                        };
                        if parent[key].is_null() {
                            parent[key] = json!({});
                        }
                        if !parent[key].is_object() {
                            return Err("Invalid chain transport.".into());
                        }
                    }
                    out["streamSettings"]["sockopt"]["dialerProxy"] = json!(format!("hop-{index}"));
                }
                if index + 1 == chain.len() {
                    out["tag"] = json!("proxy");
                    outs[0] = out;
                } else {
                    out["tag"] = json!(format!("hop-{}", index + 1));
                    outs.push(out);
                }
            }
            if chain.iter().any(|s| s.is_proxy()) && !prefs.vpn_doh && !server.is_proxy() {
                dns_without_udp(&mut settings["dns"]);
            }
        }
        let doq = if prefs.vpn_doq && regular_session {
            Some(Transport::dns(folder, &mut settings)?)
        } else {
            None
        };
        if let Some(tunnel) = &tunnel {
            tunnel.add_to(&mut settings);
        }
        if let Some(entry) = &update_route {
            entry.add_update_route(&mut settings);
        }
        if let Some(entry) = &origin_route {
            entry.add_origin_route(&mut settings);
        }
        #[cfg(not(target_os = "windows"))]
        if prefs.tun {
            mark_outbounds(&mut settings);
        }
        #[cfg(target_os = "linux")]
        if regular_session && prefs.udp_priority {
            let physical = if chain.len() >= 2 { 4 } else { 0 };
            if let Some(out) = settings["outbounds"].get_mut(physical) {
                for key in ["streamSettings", "sockopt"] {
                    let parent = if key == "streamSettings" {
                        &mut *out
                    } else {
                        &mut out["streamSettings"]
                    };
                    if parent[key].is_null() {
                        parent[key] = json!({});
                    }
                    if !parent[key].is_object() {
                        return Err("Invalid chain transport.".into());
                    }
                }
                let custom = &mut out["streamSettings"]["sockopt"]["customSockopt"];
                if custom.is_null() {
                    *custom = json!([]);
                }
                if let Some(opts) = custom.as_array_mut() {
                    opts.push(
                        json!({"network":"udp","level":"1","opt":"12","type":"int","value":"6"}),
                    );
                }
            }
        }
        self.logs.lock().unwrap().level = prefs.log_level;
        let mut bytes = serde_json::to_vec(&settings).map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        let child_res = if prefs.tun && !system::admin() {
            system::elevated_tun_commands(folder, &exe, &assets)
                .and_then(|cmds| self.launch_elevated(cmds, Some(&bytes), Duration::from_secs(90)))
        } else {
            let mut cmd = Command::new(&exe);
            cmd.current_dir(exe.parent().unwrap())
                .env("XRAY_LOCATION_ASSET", &assets)
                .args(["run", "-format", "json", "-c", "stdin:"]);
            self.launch(cmd, Some(&bytes), Duration::from_secs(12))
        };
        #[cfg(not(target_os = "linux"))]
        let child_res = {
            let mut cmd = Command::new(&exe);
            cmd.current_dir(exe.parent().unwrap())
                .env("XRAY_LOCATION_ASSET", &assets)
                .args(["run", "-format", "json", "-c", "stdin:"]);
            self.launch(cmd, Some(&bytes), Duration::from_secs(25))
        };
        crate::seal::zeroize_bytes(&mut bytes);
        let child = child_res?;
        #[cfg(windows)]
        if regular_session && prefs.udp_priority {
            let path = if transport.is_some() {
                exe.with_file_name("kb-transport.exe")
            } else {
                exe.clone()
            };
            self.qos = crate::qos::Session::start(&path);
            if self.qos.is_none() {
                self.record("UDP priority unavailable".into());
            }
        }
        self.doq = doq;
        self.transport = transport;
        self.child = Some(child);
        self.exe = Some(exe);
        self.stats_port = stats_port;
        self.tunnel = tunnel;
        self.update_route = update_route;
        self.origin_route = origin_route;
        self.launches += 1;
        self.ultra_low_usage = prefs.ultra_low_usage;
        self.last_sample = None;
        self.last_bps = (0, 0);
        self.history.clear();
        self.resume_at = None;
        self.resume_at_ms = None;
        self.since = Some(Instant::now());
        self.started_at = now_ms() / 1000;
        self.ends_at = (prefs.timer > 0)
            .then(|| Instant::now() + Duration::from_secs(u64::from(prefs.timer) * 60));
        self.failed = false;
        self.system_proxy = None;
        if regular_session && prefs.system_proxy && !prefs.tun && !prefs.vpn_bridge {
            match system::SystemProxy::enable(folder, prefs.port + 1) {
                Ok(proxy) => self.system_proxy = Some(proxy),
                Err(e) => self.report(Level::Error, format!("System proxy error: {e}")),
            }
        }
        self.record(format!("Started {}", server.name));
        Ok(())
    }

    /// Start Xray and wait until it is ready. Without input, stdin stays open for the child.
    fn launch(
        &mut self,
        cmd: Command,
        input: Option<&[u8]>,
        limit: Duration,
    ) -> Result<Child, String> {
        self.launch_inner(cmd, input, false, limit)
            .map_err(|(_, msg)| msg)
    }

    #[cfg(not(target_os = "windows"))]
    fn launch_elevated(
        &mut self,
        commands: Vec<Command>,
        input: Option<&[u8]>,
        limit: Duration,
    ) -> Result<Child, String> {
        let total = commands.len();
        let mut last_error = "Xray exited during startup. Check the log.".to_owned();
        for (index, cmd) in commands.into_iter().enumerate() {
            match self.launch_inner(cmd, input, true, limit) {
                Ok(child) => return Ok(child),
                Err((Some(126), _)) => {
                    return Err("This needs administrator approval. Connection cancelled.".into());
                }
                Err((Some(127) | None, msg)) if index + 1 < total => {
                    last_error = msg;
                }
                Err((_, msg)) => return Err(msg),
            }
        }
        Err(last_error)
    }

    fn launch_inner(
        &mut self,
        mut cmd: Command,
        input: Option<&[u8]>,
        keep_stdin: bool,
        limit: Duration,
    ) -> Result<Child, (Option<i32>, String)> {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_hidden(&mut cmd, true);
        #[cfg(windows)]
        let mut child = {
            let mut child = cmd
                .spawn()
                .map_err(|e| (None, format!("Xray could not start. {e}")))?;
            match bind_core(&child) {
                Ok(job) => self.job = Some(job),
                Err(e) => {
                    terminate(&mut child);
                    return Err((
                        None,
                        format!("Could not supervise the network process. {e}"),
                    ));
                }
            }
            child
        };
        #[cfg(not(windows))]
        let mut child =
            spawn_core(cmd).map_err(|e| (None, format!("Xray could not start. {e}")))?;
        // Each launch gets its own signal. A TUN-only session has no proxy port to probe.
        let (ready, started) = std::sync::mpsc::channel();
        read_log(
            child.stdout.take().unwrap(),
            self.logs.clone(),
            ready.clone(),
        );
        read_log(child.stderr.take().unwrap(), self.logs.clone(), ready);
        // Write the configuration to the child's private pipe, never a command-line argument.
        if let Some(bytes) = input {
            let write_ok = if keep_stdin {
                // Keep stdin open after the single-line config so EOF signals the root watcher.
                child.stdin.as_mut().is_some_and(|stdin| {
                    stdin.write_all(bytes).is_ok()
                        && stdin.write_all(b"\n").is_ok()
                        && stdin.flush().is_ok()
                })
            } else {
                child.stdin.take().unwrap().write_all(bytes).is_ok()
            };
            if !write_ok {
                let code = child.try_wait().ok().flatten().and_then(|s| s.code());
                terminate(&mut child);
                return Err((
                    code,
                    "Xray did not accept the configuration. Check the log.".into(),
                ));
            }
        }
        let deadline = Instant::now() + limit;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return Err((
                        status.code(),
                        "Xray exited during startup. Check the log.".into(),
                    ))
                }
                Err(err) => {
                    terminate(&mut child);
                    return Err((None, err.to_string()));
                }
                Ok(None) => {}
            }
            if started.try_recv().is_ok() {
                break;
            }
            if Instant::now() >= deadline {
                terminate(&mut child);
                return Err((
                    None,
                    "Xray did not finish starting. Check the log.".into(),
                ));
            }
            thread::sleep(Duration::from_millis(80));
        }
        Ok(child)
    }

    /// Send the system's DNS to one server, without a VPN.
    pub fn start_dns(&mut self, folder: &Path, dns: &DnsServer) -> Result<(), String> {
        let exe = xray()?;
        self.stop(false);
        self.failed = true;
        let bytes = serde_json::to_vec(&dns::config(dns, cfg!(target_os = "windows")))
            .map_err(|e| e.to_string())?;
        let child = if system::admin() {
            let mut cmd = Command::new(&exe);
            cmd.current_dir(exe.parent().unwrap())
                .args(["run", "-format", "json", "-c", "stdin:"]);
            self.launch(cmd, Some(&bytes), Duration::from_secs(20))?
        } else {
            // The file holds DNS addresses only, never server credentials.
            let path = folder.join("dns-session.json");
            fs::write(&path, bytes).map_err(|e| e.to_string())?;
            // Leave time to answer the system's password prompt.
            #[cfg(not(target_os = "windows"))]
            let res = self.launch_elevated(
                system::elevated_dns_commands(folder, &exe, &path)?,
                None,
                Duration::from_secs(90),
            );
            #[cfg(target_os = "windows")]
            let res = self.launch(
                system::elevated_core(&exe, &path)?,
                None,
                Duration::from_secs(90),
            );
            res.map_err(|_| {
                "DNS could not start. It needs administrator approval. Check the log."
            })?
        };
        self.child = Some(child);
        self.exe = Some(exe);
        self.ultra_low_usage = true;
        self.since = Some(Instant::now());
        self.failed = false;
        self.record(format!("DNS started: {}", dns.name));
        Ok(())
    }

    pub fn stop(&mut self, pause: bool) {
        #[cfg(windows)]
        {
            self.qos = None;
        }
        self.doq = None;
        self.transport = None;
        self.system_proxy = None;
        if let Some(mut child) = self.child.take() {
            terminate(&mut child);
            self.record(if pause { "Paused" } else { "Disconnected" }.into());
        }
        #[cfg(windows)]
        {
            self.job = None;
        }
        self.stats_port = None;
        self.tunnel = None;
        self.update_route = None;
        self.origin_route = None;
        self.recovering = false;
        self.last_sample = None;
        self.last_bps = (0, 0);
        self.resume_at = None;
        self.resume_at_ms = None;
        self.since = None;
        self.paused = pause;
        self.failed = false;
    }
}

pub fn xray() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(XRAY_BIN);
    #[cfg(test)]
    let exe = std::env::var_os("KASRANG_TEST_XRAY")
        .map(std::path::PathBuf::from)
        .unwrap_or(exe);
    if !exe.is_file() {
        return Err("Xray is missing. Reinstall KadooBerry to restore it.".into());
    }
    Ok(exe)
}

/// The version of the core that ships with this app, such as "26.11.9".
pub fn version() -> Result<String, String> {
    let mut cmd = Command::new(xray()?);
    let output = configure_hidden(cmd.arg("version"), false)
        .output()
        .map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .nth(1)
        .map(str::to_owned)
        .ok_or_else(|| "Unknown core version.".into())
}

fn read_log(
    input: impl std::io::Read + Send + 'static,
    logs: Arc<Mutex<Log>>,
    ready: std::sync::mpsc::Sender<()>,
) {
    thread::spawn(move || {
        for line in BufReader::new(input).lines().map_while(Result::ok) {
            if line.contains("core: Xray ") && line.trim_end().ends_with(" started") {
                let _ = ready.send(());
            }
            logs.lock().unwrap().core(&line);
        }
    });
}

// A crash closes our last job handle. Only this engine's child belongs to it.
#[cfg(windows)]
fn bind_core(child: &Child) -> std::io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    // SAFETY: the handle is owned once. Both arguments remain live for the Win32 calls.
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(job)
    }
}

// Parent-death signals track the spawning thread. Keep that thread alive
// independently of Tokio's short-lived blocking workers.
#[cfg(target_os = "macos")]
fn spawn_core(mut command: Command) -> std::io::Result<Child> {
    command.spawn()
}

#[cfg(target_os = "linux")]
fn spawn_core(mut command: Command) -> std::io::Result<Child> {
    use std::{
        io,
        os::unix::process::CommandExt,
        sync::{mpsc, LazyLock},
    };
    type Launch = (Command, mpsc::Sender<io::Result<Child>>);
    static SPAWNER: LazyLock<mpsc::Sender<Launch>> = LazyLock::new(|| {
        let (send, recv) = mpsc::channel::<Launch>();
        thread::spawn(move || {
            for (mut cmd, result) in recv {
                if let Err(mpsc::SendError(Ok(mut child))) = result.send(cmd.spawn()) {
                    terminate(&mut child);
                }
            }
        });
        send
    });
    let parent = std::process::id();
    // SAFETY: only syscalls before exec. Checking getppid closes the fork race.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    let (tx, rx) = mpsc::channel();
    SPAWNER
        .send((command, tx))
        .map_err(|_| io::Error::other("Core spawner stopped"))?;
    rx.recv().map_err(io::Error::other)?
}

fn terminate(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    // An elevated core watches this pipe, as its process cannot be signalled from here.
    drop(child.stdin.take());
    // Ask only our private process group to release the TUN interface before exiting.
    #[cfg(target_os = "windows")]
    unsafe {
        if AttachConsole(child.id()) != 0 {
            GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id());
            FreeConsole();
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status();
    }
    for _ in 0..40 {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proxy_access_requires_explicit_consent_for_each_mode() {
        let server = crate::profile::parse("socks5://example.invalid:1080")
            .unwrap()
            .remove(0);
        // Migrating profiles created before the proxy switches must close LAN ports.
        let mut prefs: Preferences =
            serde_json::from_str(r#"{"tun":true,"accent":"teal"}"#).unwrap();
        assert!(prefs.proxy_address().is_none());
        prefs.tun = false;
        assert_eq!(prefs.proxy_address(), Some(Ipv4Addr::LOCALHOST));
        for tun in [false, true] {
            for tun_proxy in [false, true] {
                for tun_lan in [false, true] {
                    for local_lan in [false, true] {
                        let prefs = Preferences {
                            tun,
                            tun_proxy,
                            tun_lan,
                            local_lan,
                            ..Default::default()
                        };
                        let cfg = config(&server, &prefs, Some(18080), &[]);
                        let inputs = cfg["inbounds"].as_array().unwrap();
                        let lookup = |tag: &str| inputs.iter().find(|item| item["tag"] == tag);
                        assert_eq!(lookup("tun").is_some(), tun);
                        assert_eq!(lookup("api-in").unwrap()["listen"], "127.0.0.1");
                        assert!(cfg.get("stats").is_some());
                        let shared = if tun { tun_lan } else { local_lan };
                        for (tag, port) in [("socks", 10808), ("http", 10809)] {
                            if tun && !tun_proxy {
                                assert!(lookup(tag).is_none());
                            } else {
                                let input = lookup(tag).unwrap();
                                assert_eq!(
                                    input["listen"],
                                    if shared { "0.0.0.0" } else { "127.0.0.1" }
                                );
                                assert_eq!(input["port"], port);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn runtime_copy_preserves_legacy_credentials_and_leaves_profile_intact() {
        let old = json!({"protocol":"socks","settings":{"servers":[{"address":"example.org","port":1080,
            "users":[{"user":"tester","pass":"test-value"}]}]}});
        let flat = runtime_outbound(&old);
        assert_eq!(
            flat["settings"],
            json!({"address":"example.org","port":1080,"user":"tester","pass":"test-value"})
        );
        assert_eq!(flat, runtime_outbound(&flat));
        assert!(old["settings"]["servers"].is_array());
    }

    #[test]
    fn encrypted_resolvers_do_not_add_plain_fallbacks() {
        let server = crate::profile::parse("http://example.invalid:8080")
            .unwrap()
            .remove(0);
        let prefs = Preferences {
            vpn_doh: true,
            dns: "2001:db8::1".into(),
            ..Default::default()
        };
        let settings = config(&server, &prefs, None, &["192.0.2.1".parse().unwrap()]);
        assert_eq!(
            settings["dns"]["servers"],
            json!(["https://[2001:db8::1]/dns-query"])
        );
    }

    #[test]
    fn proxies_resolve_names_without_udp() {
        let dns = |link: &str, dns: &str| {
            let server = crate::profile::parse(link).unwrap().remove(0);
            let prefs = Preferences {
                tun: true,
                dns: dns.into(),
                ..Default::default()
            };
            config(&server, &prefs, None, &["192.0.2.1".parse().unwrap()])["dns"].clone()
        };
        for link in ["http://example.invalid:8080", "socks5://example.invalid"] {
            let value = dns(link, "1.1.1.1");
            assert_eq!(value["servers"][0], "tcp://1.1.1.1");
            assert_eq!(value["servers"][1], "https://1.1.1.1/dns-query");
            assert_eq!(value["enableParallelQuery"], true);
            assert_eq!(
                value["hosts"],
                json!({"full:example.invalid":["192.0.2.1"]})
            );
            assert_eq!(
                dns(link, "2001:db8::1")["servers"][0],
                "tcp://[2001:db8::1]"
            );
        }
        assert_eq!(
            dns("trojan://x@example.invalid:443", "1.1.1.1")["servers"][0],
            "1.1.1.1"
        );
    }

    #[test]
    fn bypass_precedes_proxy_and_includes_both_families() {
        let server = crate::profile::parse("socks5://example.invalid:1080")
            .unwrap()
            .remove(0);
        let mut prefs = Preferences::default();
        prefs.rules.countries.insert("DE".into());
        prefs.rules.networks.insert("2001:db8::/32".into());
        let cfg = config(&server, &prefs, None, &[]);
        let rules = cfg["routing"]["rules"].as_array().unwrap();
        assert_eq!(cfg["routing"]["domainStrategy"], "IPOnDemand");
        assert_eq!(rules[2]["ip"], json!(["geoip:de", "2001:db8::/32"]));
        assert_eq!(rules[2]["outboundTag"], "direct");
        assert_eq!(rules.last().unwrap()["outboundTag"], "proxy");

        // Section toggles disable IP/domain/app rules without losing saved lists,
        // and bypass_apps vs only_apps stay completely separate.
        let mut separate = Preferences {
            tun: true,
            ..Default::default()
        };
        separate.rules.countries.insert("DE".into());
        separate.rules.direct.insert("example.com".into());
        separate.rules.block_ads = true;
        separate.rules.bypass_apps.insert("chrome.exe".into());
        separate.rules.only_apps.insert("discord.exe".into());
        separate.rules.only_listed = false;
        let bypass_cfg = config(&server, &separate, None, &[]).to_string();
        assert!(bypass_cfg.contains("chrome"));
        assert!(!bypass_cfg.contains("discord"));
        assert!(bypass_cfg.contains("doubleclick.net"));
        separate.rules.only_listed = true;
        let only_cfg = config(&server, &separate, None, &[]).to_string();
        assert!(only_cfg.contains("discord"));
        assert!(!only_cfg.contains("chrome"));
        separate.rules.ip_enabled = false;
        separate.rules.domains_enabled = false;
        separate.rules.apps_enabled = false;
        let off_cfg = config(&server, &separate, None, &[]).to_string();
        assert!(!off_cfg.contains("geoip:de"));
        assert!(!off_cfg.contains("domain:example.com"));
        assert!(!off_cfg.contains("doubleclick.net"));
        assert!(!off_cfg.contains("discord"));
    }
}
/// Probe a URL through a disposable proxy. Never change OS routes or user settings.
pub fn delay(folder: &Path, server: &Server, prefs: &Preferences) -> Result<u64, String> {
    if prefs.ultra_low_usage {
        return Err("Disabled in Ultra Low Usage mode.".into());
    }
    let port = probe_port()?;
    let mut engine = Engine::default();
    let test = Preferences {
        port,
        dns: prefs.dns.clone(),
        ipv6: prefs.ipv6,
        ..Default::default()
    };
    engine.start_core(folder, server, &test, false, &[])?;
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{}", port + 1))
        .map_err(|_| "Invalid proxy port.")?;
    let client = reqwest::blocking::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| "TLS unavailable.")?;
    let start = Instant::now();
    client
        .get(&prefs.ping_url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "URL test failed.")?;
    Ok(start.elapsed().as_millis() as u64)
}

/// Check that a DNS server answers from the VPN server's side, on a disposable core.
pub fn probe_dns(
    folder: &Path,
    server: &Server,
    prefs: &Preferences,
    dns: &DnsServer,
    chain: &[Server],
) -> Result<u64, String> {
    let port = probe_port()?;
    let mut engine = Engine::default();
    let test = Preferences {
        port,
        dns: dns.address.clone(),
        dns_servers: vec![dns.clone()],
        ipv6: prefs.ipv6,
        ..Default::default()
    };
    let refs: Vec<&Server> = chain.iter().collect();
    engine.start_core(folder, server, &test, false, &refs)?;
    dns::responds_through(port)
}

fn probe_port() -> Result<u16, String> {
    for _ in 0..15 {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        let port = socket.local_addr().map_err(|e| e.to_string())?.port();
        if port < u16::MAX && TcpListener::bind((Ipv4Addr::LOCALHOST, port + 1)).is_ok() {
            return Ok(port);
        }
    }
    Err("No free local port pair.".into())
}

#[cfg(test)]
mod integration {
    use super::*;
    use std::io::Read;

    // Each test looks for free ports before Xray binds them, so they must not overlap.
    static PORTS: Mutex<()> = Mutex::new(());

    #[test]
    fn dns_check_reports_a_silent_vpn_server() {
        if std::env::var_os("KASRANG_TEST_XRAY").is_none() {
            return;
        }
        let _ports = PORTS.lock().unwrap_or_else(|e| e.into_inner());
        let closed = probe_port().unwrap();
        let server = crate::profile::parse(&format!("socks5://127.0.0.1:{closed}"))
            .unwrap()
            .remove(0);
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dns = &dns::defaults()[0];
        assert!(probe_dns(&dir, &server, &Preferences::default(), dns, &[]).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    /// A new core must still accept everything that this app can write.
    #[test]
    fn packaged_core_accepts_every_kind_of_config() {
        let Some(exe) = std::env::var_os("KASRANG_TEST_XRAY") else {
            return;
        };
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("geoip.dat"), GEOIP).unwrap();
        let id = "b831381d-6324-4d53-ad4f-8cda48b30811";
        let key = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";
        let reality = "jNXHt1yRo0vDuchQlIP6Z0ZvjT3KtzVI-T4E7RoLJS0";
        let servers = [
            format!("vless://{id}@example.com:443?security=reality&sni=example.org&fp=chrome&pbk={reality}&sid=01&flow=xtls-rprx-vision&type=tcp"),
            format!("vless://{id}@example.com:443?security=tls&sni=example.org&type=ws&path=%2Fws&host=example.org"),
            format!("vless://{id}@example.com:443?security=tls&type=grpc&serviceName=grpc"),
            format!("vless://{id}@example.com:443?security=tls&type=xhttp&path=%2Fx"),
            "trojan://secret@example.com:443?sni=example.org".into(),
            "ss://YWVzLTI1Ni1nY206c2VjcmV0@example.com:8388".into(),
            "hysteria2://secret@example.com:443?sni=example.org".into(),
            format!("wireguard://{}@example.com:51820?publickey={}&address=10.0.0.2%2F32", key.replace('=', "%3D"), key.replace('=', "%3D")),
            "socks5://user:pass@example.com:1080".into(),
            "https://user:pass@example.com:443#Proxy".into(),
        ];
        let mut full = Preferences {
            tun: true,
            tun_proxy: true,
            vpn_doh: true,
            log_level: Level::Debug,
            ..Default::default()
        };
        full.rules.countries.insert("DE".into());
        full.rules.direct.insert("direct.invalid".into());
        full.rules.block_ads = true;
        full.rules.bypass_apps.insert("example.exe".into());
        for link in &servers {
            let server = crate::profile::parse(link)
                .unwrap_or_else(|e| panic!("{link}: {e}"))
                .remove(0);
            for prefs in [&Preferences::default(), &full] {
                let mut settings = config(&server, prefs, Some(18080), &[]);
                Tunnel::new().unwrap().add_to(&mut settings);
                Tunnel::new().unwrap().add_origin_route(&mut settings);
                let mut cmd = Command::new(&exe);
                let mut child = configure_hidden(&mut cmd, true)
                    .env("XRAY_LOCATION_ASSET", &dir)
                    .args(["run", "-test", "-format", "json", "-c", "stdin:"])
                    .stderr(Stdio::piped())
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut input = child.stdin.take().unwrap();
                input.write_all(settings.to_string().as_bytes()).unwrap();
                drop(input);
                let output = child.wait_with_output().unwrap();
                assert!(
                    output.status.success(),
                    "{link} (DoH={}, status={}): {} {}",
                    prefs.vpn_doh,
                    output.status,
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn own_checks_use_the_vpn_and_need_the_password() {
        if std::env::var_os("KASRANG_TEST_XRAY").is_none() {
            return;
        }
        let _ports = PORTS.lock().unwrap_or_else(|e| e.into_inner());
        let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let server = crate::profile::parse(&format!("socks5://{}", upstream.local_addr().unwrap()))
            .unwrap()
            .remove(0);
        for level in [Level::Error, Level::Debug] {
            let mut prefs = Preferences {
                port: probe_port().unwrap(),
                log_level: level,
                ..Default::default()
            };
            // A bypass rule must not make a check show the regular address.
            prefs.rules.networks.insert("203.0.113.0/24".into());
            let mut engine = Engine::default();
            let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            assert!(engine.tunnel().is_none());
            engine
                .start(&dir, &server, &prefs)
                .unwrap_or_else(|e| panic!("{e}: {:?}", engine.log(false)));
            let tunnel = engine.tunnel().unwrap();
            assert!(tunnel.reaches("203.0.113.9:80"));
            assert!(!tunnel.with_password("wrong").reaches("203.0.113.9:80"));
            let (mut client, _) = upstream.accept().unwrap();
            let mut hello = [0; 2];
            client.read_exact(&mut hello).unwrap();
            assert_eq!(hello[0], 5);
            let detailed = engine.log(false).iter().any(|e| e.level == Level::Debug);
            assert_eq!(detailed, level == Level::Debug, "{:?}", engine.log(false));
            engine.stop(false);
            assert!(engine.tunnel().is_none());
            let _ = fs::remove_dir_all(dir);
        }
        assert!(version().unwrap().contains('.'));
    }

    #[test]
    fn packaged_core_routes_local_request_and_shuts_down() {
        if std::env::var_os("KASRANG_TEST_XRAY").is_none() {
            return;
        }
        let _ports = PORTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::system::PRIVATE.store(false, std::sync::atomic::Ordering::Release);
        // This is a real SOCKS upstream with no internet or adapter changes.
        let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let server = crate::profile::parse(&format!("socks5://{}", upstream.local_addr().unwrap()))
            .unwrap()
            .remove(0);
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut engine = Engine::default();
        let mut port = 0;
        let mut prefs = Preferences::default();
        prefs.rules.countries.insert("DE".into());
        prefs.rules.blocked.insert("blocked.invalid".into());
        prefs.rules.direct.insert("direct.invalid".into());
        for attempt in 0..3 {
            port = probe_port().unwrap();
            prefs.port = port;
            match engine.start(&dir, &server, &prefs) {
                Ok(()) => break,
                Err(e) if attempt < 2 && e.contains("already in use") => continue,
                Err(e) => panic!("{e}: {:?}", engine.log(false)),
            }
        }
        assert_eq!(engine.status()["phase"], "Connected");
        let peer = thread::spawn(move || {
            let (mut client, _) = upstream.accept().unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut hello = [0; 2];
            client.read_exact(&mut hello).unwrap();
            assert_eq!(hello[0], 5);
            client.read_exact(&mut vec![0; hello[1] as usize]).unwrap();
            client.write_all(&[5, 0]).unwrap();
            let mut dest = [0; 10];
            client.read_exact(&mut dest).unwrap();
            assert_eq!(dest, [5, 1, 0, 1, 8, 8, 8, 8, 0, 80]);
            client
                .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 80])
                .unwrap();
            let mut data = [0; 2048];
            let n = client.read(&mut data).unwrap();
            assert!(data[..n].starts_with(b"GET "));
            client
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\npassed",
                )
                .unwrap();
        });
        let mut sock = std::net::TcpStream::connect(("127.0.0.1", port + 1)).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
        sock.write_all(
            b"GET http://8.8.8.8/check HTTP/1.1\r\nHost: 8.8.8.8\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
        let mut reply = String::new();
        sock.read_to_string(&mut reply).unwrap();
        assert!(reply.contains("passed"), "{reply} {:?}", engine.log(false));
        peer.join().unwrap();
        let (traffic, delta) = engine.traffic();
        assert!(
            delta > 0 && traffic["downBytes"].as_u64().unwrap_or(0) > 0,
            "No traffic recorded {traffic:?}"
        );
        assert_eq!(
            engine.traffic_history("1m")["totalDownBytes"],
            traffic["downBytes"]
        );
        engine.stop(true);
        assert_eq!(engine.status()["phase"], "Paused");
        engine.start(&dir, &server, &prefs).unwrap();
        engine.ends_at = Some(Instant::now());
        assert_eq!(engine.status()["phase"], "Disconnected");
        assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
        let _ = fs::remove_dir_all(dir);
    }
}
