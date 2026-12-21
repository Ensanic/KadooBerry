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

fn config(server: &Server, prefs: &Preferences) -> Value {
    let p = prefs.port;
    let mut inbounds = vec![
        json!({"tag":"socks","listen":"127.0.0.1","port":p,"protocol":"socks","settings":{"udp":true}}),
        json!({"tag":"http","listen":"127.0.0.1","port":p+1,"protocol":"http","settings":{}}),
    ];
    if prefs.tun {
        inbounds.push(json!({"tag":"tun","protocol":"tun","settings":{
            "name":"KasraNG", "mtu":1500, "gateway":["172.19.0.1/30","fd00:ac13::1/126"],
            "dns":["1.1.1.1"],"autoSystemRoutingTable":["0.0.0.0/0","::/0"],
            "autoOutboundsInterface":"auto"
        }}));
    }
    let rules = &prefs.rules;
    let mut destinations: Vec<_> = rules
        .countries
        .iter()
        .map(|code| format!("geoip:{}", code.to_ascii_lowercase()))
        .collect();
    destinations.extend(rules.networks.iter().cloned());
    let mut routes = vec![
        json!({"type":"field","inboundTag":["dns-in"],"outboundTag":"proxy"}),
        json!({"type":"field","port":53,"outboundTag":"dns-out"}),
    ];
    if !destinations.is_empty() {
        routes.push(json!({"type":"field","ip":destinations,"outboundTag":"direct"}));
    }
    routes.push(json!({"type":"field","ip":["geoip:private"],"outboundTag":"direct"}));
    if prefs.tun && !rules.apps.is_empty() {
        let apps: Vec<_> = rules
            .apps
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
        "log":{"loglevel":"warning","access":"none"},
        "dns":{"tag":"dns-in","servers":["1.1.1.1"]},
        "inbounds":inbounds,
        "outbounds":[server.outbound,{"tag":"direct","protocol":"freedom","settings":{"domainStrategy":"UseIP"}},
            {"tag":"dns-out","protocol":"dns"}],
        "routing":{"domainStrategy":if destinations.is_empty() {"IPIfNonMatch"} else {"IPOnDemand"},"rules":routes}
    })
}

#[derive(Default)]
pub struct Engine {
    child: Option<Child>,
    since: Option<Instant>,
    paused: bool,
    failed: bool,
    logs: Arc<Mutex<VecDeque<String>>>,
}

impl Engine {
    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn status(&mut self) -> Value {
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

    fn record(&self, message: String) {
        append(&self.logs, message);
    }

    pub fn start(
        &mut self,
        folder: &Path,
        server: &Server,
        prefs: &Preferences,
    ) -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("xray.exe");
        if !exe.is_file() {
            return Err("Place xray.exe beside KasraNG to connect.".into());
        }
        let snapshot = include_str!("../../app/src/main/assets/geoip.version");
        let assets = folder.join(format!(
            "geoip-{}",
            snapshot.split_whitespace().last().unwrap()
        ));
        fs::create_dir_all(&assets).map_err(|e| e.to_string())?;
        let path = assets.join("geoip.dat");
        if fs::metadata(&path).map(|m| m.len()).ok() != Some(GEOIP.len() as u64) {
            let temp = assets.join("geoip.tmp");
            fs::write(&temp, GEOIP).map_err(|e| e.to_string())?;
            fs::rename(temp, path).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec(&config(server, prefs)).map_err(|e| e.to_string())?;
        self.stop(false);
        self.failed = true;
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, prefs.port));
        for port in [prefs.port, prefs.port + 1] {
            TcpListener::bind((Ipv4Addr::LOCALHOST, port))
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
        let cfg = config(&server, &prefs);
        let rules = cfg["routing"]["rules"].as_array().unwrap();
        assert_eq!(cfg["routing"]["domainStrategy"], "IPOnDemand");
        assert_eq!(rules[2]["ip"], json!(["geoip:de", "2001:db8::/32"]));
        assert_eq!(rules[2]["outboundTag"], "direct");
        assert_eq!(rules.last().unwrap()["outboundTag"], "proxy");
    }
}
