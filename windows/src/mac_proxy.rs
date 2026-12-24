//! networksetup works on a named service. Keep that name in the recovery
//! record so moving to a different interface never changes the wrong service.
use super::*;
use std::{process::Command, sync::Mutex};

fn run(tool: &str, args: &[&str]) -> io::Result<String> {
    let out = Command::new(tool).args(args).env("LC_ALL", "C").output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || text.contains("** Error:") {
        return Err(io::Error::other("macOS did not allow this network change"));
    }
    Ok(text.into_owned())
}
fn setup(args: &[&str]) -> io::Result<String> {
    run("/usr/sbin/networksetup", args)
}

fn default_service() -> io::Result<String> {
    let route = run("/sbin/route", &["-n", "get", "default"])?;
    let device = route
        .lines()
        .find_map(|l| l.trim().strip_prefix("interface: "))
        .ok_or(io::Error::other("No default network"))?;
    let list = setup(&["-listnetworkserviceorder"])?;
    let mut service = None;
    for line in list.lines() {
        if line.contains(&format!("Device: {device})")) {
            if let Some(name) = service {
                return Ok(name);
            }
        }
        service = line.split_once(") ").map(|(_, s)| s.to_owned());
    }
    Err(io::Error::other("No matching network service"))
}

#[derive(Serialize, Deserialize)]
struct Endpoint {
    host: String,
    port: u16,
    enabled: bool,
}

pub struct Backend(Mutex<String>);
impl Backend {
    pub fn open() -> io::Result<Self> {
        Ok(Self(Mutex::new(String::new())))
    }
    pub fn values(&self, port: u16) -> io::Result<Settings> {
        let service = default_service()?;
        *self.0.lock().unwrap() = service.clone();
        let value = Some(serde_json::to_vec(&Endpoint {
            host: "127.0.0.1".into(),
            port,
            enabled: true,
        })?);
        Ok([value.clone(), value, Some(service.into_bytes())])
    }
}
impl ProxySettings for Backend {
    fn restore_context(&self, applied: &Settings) -> io::Result<()> {
        *self.0.lock().unwrap() =
            String::from_utf8(applied[2].clone().unwrap_or_default()).map_err(io::Error::other)?;
        Ok(())
    }
    fn read(&self, index: usize) -> io::Result<Value> {
        let service = self.0.lock().unwrap();
        if index == 2 {
            return Ok(Some(service.as_bytes().to_vec()));
        }
        let command = ["-getwebproxy", "-getsecurewebproxy"][index];
        let settings = setup(&[command, &service])?;
        let field = |key: &str| {
            settings
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .map(str::trim)
                .ok_or(io::Error::other("Cannot read macOS proxy settings"))
        };
        if field("Authenticated Proxy Enabled:")? != "0" {
            return Err(io::Error::other(
                "An authenticated proxy is already configured",
            ));
        }
        let enabled = match field("Enabled:")? {
            "Yes" => true,
            "No" => false,
            _ => return Err(io::Error::other("Unknown proxy state")),
        };
        let endpoint = Endpoint {
            enabled,
            host: field("Server:")?.to_owned(),
            port: field("Port:")?.parse().map_err(io::Error::other)?,
        };
        Ok(Some(serde_json::to_vec(&endpoint)?))
    }
    fn write(&self, index: usize, value: &Value) -> io::Result<()> {
        if index == 2 {
            return Ok(());
        }
        let service = self.0.lock().unwrap();
        let ep: Endpoint = serde_json::from_slice(value.as_deref().unwrap_or_default())?;
        let command = ["-setwebproxy", "-setsecurewebproxy"][index];
        if !ep.host.is_empty() && ep.port > 0 {
            setup(&[command, &service, &ep.host, &ep.port.to_string(), "off"])?;
        }
        setup(&[
            &format!("{command}state"),
            &service,
            if ep.enabled { "on" } else { "off" },
        ])?;
        Ok(())
    }
}
