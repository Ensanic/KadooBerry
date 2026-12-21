use crate::profile::{Preferences, Server, GEOIP};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{
    Console::{AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, CTRL_BREAK_EVENT},
    Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW},
};

fn config(server: &Server, prefs: &Preferences, lan: bool) -> Value {
    let p = prefs.port;
    let listen = if lan { "0.0.0.0" } else { "127.0.0.1" };
    let mut inbounds = vec![
        json!({"tag":"socks","listen":listen,"port":p,"protocol":"socks","settings":{"udp":true}}),
        json!({"tag":"http","listen":listen,"port":p+1,"protocol":"http","settings":{}}),
    ];
    if prefs.tun {
        inbounds.push(json!({"tag":"tun","protocol":"tun","settings":{
            "name":"KasraNG", "mtu":1500, "gateway":["172.19.0.1/30","fd00:ac13::1/126"],
            "dns":[prefs.dns],"autoSystemRoutingTable":["0.0.0.0/0","::/0"], "autoSystemWfpBlockLeak":["dns"],
            "autoOutboundsInterface":"auto"
        }}));
    }
    let rules = &prefs.rules;
    if rules.domains_enabled && (!rules.direct.is_empty() || !rules.blocked.is_empty()) {
        for inbound in &mut inbounds {
            inbound["sniffing"] =
                json!({"enabled":true,"routeOnly":true,"destOverride":["http","tls","quic"]});
        }
    }
    let mut destinations: Vec<String> = Vec::new();
    if rules.ip_enabled {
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
    if rules.domains_enabled {
        for (domains, target) in [(&rules.blocked, "block"), (&rules.direct, "direct")] {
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
    routes.push(json!({"type":"field","ip":["geoip:private"],"outboundTag":"direct"}));
    let active_apps = rules.active_apps();
    if prefs.tun && rules.apps_enabled && !active_apps.is_empty() {
        let apps: Vec<_> = active_apps
            .iter()
            .map(|name| &name[..name.len() - 4])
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
    json!({
        "log":{"loglevel":if prefs.verbose {"debug"} else {"warning"},"access":"none"},
        "dns":{"tag":"dns-in","servers":[prefs.dns],"queryStrategy":if prefs.ipv6 {"UseIP"} else {"UseIPv4"}},
        "inbounds":inbounds,
        "outbounds":[server.outbound,{"tag":"direct","protocol":"freedom","settings":{"domainStrategy":"UseIP"}},
            {"tag":"dns-out","protocol":"dns"},{"tag":"block","protocol":"blackhole"}],
        "routing":{"domainStrategy":if destinations.is_empty() {"IPIfNonMatch"} else {"IPOnDemand"},"rules":routes}
    })
}

#[derive(Default)]
pub struct Engine {
    child: Option<Child>,
    since: Option<Instant>,
    timeout: Option<Duration>,
    paused: bool,
    failed: bool,
    logs: Arc<Mutex<VecDeque<String>>>,
}

impl Engine {
    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn status(&mut self) -> Value {
        if self
            .since
            .zip(self.timeout)
            .is_some_and(|(start, max)| start.elapsed() >= max)
        {
            self.stop(false);
            self.record("Disconnect timer finished".into());
        }
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(exit)) = child.try_wait() {
                self.child = None;
                self.since = None;
                self.failed = true;
                self.record(format!("Core stopped ({exit})"));
            }
        }
        let phase = if self.running() {
            "Connected"
        } else if self.paused {
            "Paused"
        } else if self.failed {
            "Connection failed"
        } else {
            "Disconnected"
        };
        json!({"phase":phase, "elapsed":self.since.map_or(0, |time| time.elapsed().as_secs())})
    }

    pub fn log(&self, clear: bool) -> Vec<String> {
        let mut lines = self.logs.lock().unwrap();
        if clear {
            lines.clear();
        }
        lines.iter().cloned().collect()
    }

    pub fn record(&self, message: String) {
        append(&self.logs, message);
    }

    pub fn start(
        &mut self,
        folder: &Path,
        server: &Server,
        prefs: &Preferences,
    ) -> Result<(), String> {
        self.start_with_listen(folder, server, prefs, true)
    }

    fn start_with_listen(
        &mut self,
        folder: &Path,
        server: &Server,
        prefs: &Preferences,
        lan: bool,
    ) -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("xray.exe");
        #[cfg(test)]
        let exe = std::env::var_os("KASRANG_TEST_XRAY")
            .map(std::path::PathBuf::from)
            .unwrap_or(exe);
        if !exe.is_file() {
            return Err("Xray is missing. Reinstall KasraNG to restore it.".into());
        }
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
        let bytes = serde_json::to_vec(&config(server, prefs, lan)).map_err(|e| e.to_string())?;
        self.stop(false);
        self.failed = true;
        let bind_ip = if lan {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, prefs.port));
        for port in [prefs.port, prefs.port + 1] {
            TcpListener::bind((bind_ip, port))
                .map_err(|_| format!("Port {port} is already in use."))?;
        }
        let mut child = Command::new(&exe)
            .current_dir(exe.parent().unwrap())
            .env("XRAY_LOCATION_ASSET", &assets)
            .args(["run", "-format", "json", "-c", "stdin:"])
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Xray could not start. {e}"))?;
        read_log(child.stdout.take().unwrap(), self.logs.clone());
        read_log(child.stderr.take().unwrap(), self.logs.clone());
        // Write the configuration to the child's private pipe, never a command-line argument.
        if child.stdin.take().unwrap().write_all(&bytes).is_err() {
            terminate(&mut child);
            return Err("Xray did not accept the configuration. Check the log.".into());
        }
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return Err("Xray exited during startup. Check the log.".into()),
                Err(err) => {
                    terminate(&mut child);
                    return Err(err.to_string());
                }
                Ok(None) => {}
            }
            if TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_ok() {
                break;
            }
            if Instant::now() >= deadline {
                terminate(&mut child);
                return Err("Xray did not open the local port. Check the log.".into());
            }
            thread::sleep(Duration::from_millis(80));
        }
        self.child = Some(child);
        self.since = Some(Instant::now());
        self.timeout = (prefs.timer > 0).then(|| Duration::from_secs(u64::from(prefs.timer) * 60));
        self.failed = false;
        self.record(format!("Started {}", server.name));
        Ok(())
    }

    pub fn stop(&mut self, pause: bool) {
        if let Some(mut child) = self.child.take() {
            terminate(&mut child);
            self.record(if pause { "Paused" } else { "Disconnected" }.into());
        }
        self.since = None;
        self.paused = pause;
        self.failed = false;
    }
}

fn append(logs: &Mutex<VecDeque<String>>, line: String) {
    let mut lines = logs.lock().unwrap();
    if lines.len() == 500 {
        lines.pop_front();
    }
    lines.push_back(line);
}

fn read_log(input: impl std::io::Read + Send + 'static, logs: Arc<Mutex<VecDeque<String>>>) {
    thread::spawn(move || {
        for line in BufReader::new(input).lines().map_while(Result::ok) {
            append(&logs, line.chars().take(1000).collect());
        }
    });
}

fn terminate(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    // Ask only our private process group to release the TUN interface before exiting.
    unsafe {
        if AttachConsole(child.id()) != 0 {
            GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id());
            FreeConsole();
        }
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
    fn bypass_precedes_proxy_and_includes_both_families() {
        let server = crate::profile::parse("socks5://example.invalid:1080")
            .unwrap()
            .remove(0);
        let mut prefs = Preferences::default();
        prefs.rules.countries.insert("DE".into());
        prefs.rules.networks.insert("2001:db8::/32".into());
        let cfg = config(&server, &prefs, true);
        let inbounds = cfg["inbounds"].as_array().unwrap();
        assert_eq!(inbounds[0]["listen"], "0.0.0.0");
        assert_eq!(inbounds[1]["listen"], "0.0.0.0");
        let mut tun_prefs = prefs.clone();
        tun_prefs.tun = true;
        let tun_cfg = config(&server, &tun_prefs, true);
        let tun_inbounds = tun_cfg["inbounds"].as_array().unwrap();
        assert_eq!(tun_inbounds[0]["tag"], "socks");
        assert_eq!(tun_inbounds[0]["listen"], "0.0.0.0");
        assert_eq!(tun_inbounds[1]["tag"], "http");
        assert_eq!(tun_inbounds[1]["listen"], "0.0.0.0");
        assert_eq!(tun_inbounds[2]["tag"], "tun");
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
        separate.rules.bypass_apps.insert("chrome.exe".into());
        separate.rules.only_apps.insert("discord.exe".into());
        separate.rules.only_listed = false;
        let bypass_cfg = config(&server, &separate, true).to_string();
        assert!(bypass_cfg.contains("chrome"));
        assert!(!bypass_cfg.contains("discord"));
        separate.rules.only_listed = true;
        let only_cfg = config(&server, &separate, true).to_string();
        assert!(only_cfg.contains("discord"));
        assert!(!only_cfg.contains("chrome"));
        separate.rules.ip_enabled = false;
        separate.rules.domains_enabled = false;
        separate.rules.apps_enabled = false;
        let off_cfg = config(&server, &separate, true).to_string();
        assert!(!off_cfg.contains("geoip:de"));
        assert!(!off_cfg.contains("domain:example.com"));
        assert!(!off_cfg.contains("discord"));
    }
}
/// Probe a URL through a disposable proxy. Never change OS routes or user settings.
pub fn delay(folder: &Path, server: &Server, prefs: &Preferences) -> Result<u64, String> {
    let port = probe_port()?;
    let mut engine = Engine::default();
    let test = Preferences {
        port,
        dns: prefs.dns.clone(),
        ipv6: prefs.ipv6,
        ..Default::default()
    };
    engine.start_with_listen(folder, server, &test, false)?;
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
    #[test]
    fn packaged_core_routes_local_request_and_shuts_down() {
        if std::env::var_os("KASRANG_TEST_XRAY").is_none() {
            return;
        }
        // This is a real SOCKS upstream with no internet or adapter changes.
        let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let server = crate::profile::parse(&format!("socks5://{}", upstream.local_addr().unwrap()))
            .unwrap()
            .remove(0);
        let port = probe_port().unwrap();
        let mut prefs = Preferences {
            port,
            ..Default::default()
        };
        prefs.rules.countries.insert("DE".into());
        prefs.rules.blocked.insert("blocked.invalid".into());
        prefs.rules.direct.insert("direct.invalid".into());
        let mut engine = Engine::default();
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        engine
            .start(&dir, &server, &prefs)
            .unwrap_or_else(|e| panic!("{e}: {:?}", engine.log(false)));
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
        let mut sock = TcpStream::connect(("127.0.0.1", port + 1)).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
        sock.write_all(
            b"GET http://8.8.8.8/check HTTP/1.1\r\nHost: 8.8.8.8\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
        let mut reply = String::new();
        sock.read_to_string(&mut reply).unwrap();
        assert!(reply.contains("passed"), "{reply} {:?}", engine.log(false));
        peer.join().unwrap();
        engine.stop(true);
        assert_eq!(engine.status()["phase"], "Paused");
        engine.start(&dir, &server, &prefs).unwrap();
        engine.timeout = Some(Duration::ZERO);
        assert_eq!(engine.status()["phase"], "Disconnected");
        assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
        let _ = fs::remove_dir_all(dir);
    }
}
