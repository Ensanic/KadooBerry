use base64::{
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
    Engine,
};
use ipnet::IpNet;
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    net::IpAddr,
};
use url::Url;
use uuid::Uuid;

pub const COUNTRIES: &str = include_str!("../../app/src/main/assets/countries.json");
pub const GEOIP: &[u8] = include_bytes!("../../app/src/main/assets/geoip.dat");

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Rules {
    #[serde(default = "yes")]
    pub ip_enabled: bool,
    #[serde(default = "yes")]
    pub domains_enabled: bool,
    #[serde(default = "yes")]
    pub apps_enabled: bool,
    pub direct: BTreeSet<String>,
    pub blocked: BTreeSet<String>,
    pub countries: BTreeSet<String>,
    pub networks: BTreeSet<String>,
    pub bypass_apps: BTreeSet<String>,
    pub only_apps: BTreeSet<String>,
    #[serde(default, skip_serializing)]
    pub apps: BTreeSet<String>,
    pub only_listed: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            ip_enabled: true,
            domains_enabled: true,
            apps_enabled: true,
            direct: BTreeSet::new(),
            blocked: BTreeSet::new(),
            countries: BTreeSet::new(),
            networks: BTreeSet::new(),
            bypass_apps: BTreeSet::new(),
            only_apps: BTreeSet::new(),
            apps: BTreeSet::new(),
            only_listed: false,
        }
    }
}

impl Rules {
    pub fn migrate(&mut self) {
        if !self.apps.is_empty() {
            let legacy = std::mem::take(&mut self.apps);
            let target = if self.only_listed {
                &mut self.only_apps
            } else {
                &mut self.bypass_apps
            };
            if target.is_empty() {
                *target = legacy;
            }
        }
    }

    pub fn active_apps(&self) -> &BTreeSet<String> {
        if self.only_listed {
            if !self.only_apps.is_empty() {
                &self.only_apps
            } else {
                &self.apps
            }
        } else if !self.bypass_apps.is_empty() {
            &self.bypass_apps
        } else {
            &self.apps
        }
    }

    pub fn validate(&mut self) -> Result<(), String> {
        self.migrate();
        let catalog: Vec<Value> = serde_json::from_str(COUNTRIES).map_err(|e| e.to_string())?;
        if self
            .countries
            .iter()
            .any(|code| !catalog.iter().any(|c| c["code"] == code.as_str()))
        {
            return Err("Unknown country code.".into());
        }
        if self.direct.intersection(&self.blocked).next().is_some() {
            return Err("Choose either block or direct for each domain.".into());
        }
        for domains in [&self.direct, &self.blocked] {
            for domain in domains {
                if domain.len() > 253
                    || !domain.contains('.')
                    || !domain
                        .rsplit('.')
                        .next()
                        .unwrap()
                        .bytes()
                        .any(|b| b.is_ascii_lowercase())
                    || domain.split('.').any(|l| {
                        l.is_empty()
                            || l.len() > 63
                            || l.starts_with('-')
                            || l.ends_with('-')
                            || l.bytes().any(|b| {
                                !b.is_ascii_lowercase() && !b.is_ascii_digit() && b != b'-'
                            })
                    })
                {
                    return Err("Enter a domain such as example.com.".into());
                }
            }
        }
        let mut networks = BTreeSet::new();
        for entry in &self.networks {
            let network = entry
                .trim()
                .parse::<IpNet>()
                .or_else(|_| entry.trim().parse::<IpAddr>().map(IpNet::from))
                .map_err(|_| "Enter a valid IPv4 or IPv6 address or CIDR range.")?;
            networks.insert(network.trunc().to_string());
        }
        self.networks = networks;
        for list in [&self.bypass_apps, &self.only_apps] {
            if list.iter().any(|a| {
                a.len() <= 4
                    || !a.is_char_boundary(a.len() - 4)
                    || !a[a.len() - 4..].eq_ignore_ascii_case(".exe")
                    || a.chars()
                        .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
            }) {
                return Err("Enter an executable name such as example.exe.".into());
            }
        }
        if self.apps_enabled && self.only_listed && self.only_apps.is_empty() {
            return Err("Choose at least one app to tunnel.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub dns: String,
    pub ipv6: bool,
    pub block_quic: bool,
    pub verbose: bool,
    pub auto_connect: bool,
    pub login: bool,
    pub tray: bool,
    pub timer: u16,
    pub accent: String,
    pub url_test: bool,
    pub ping_url: String,
    pub tun: bool,
    pub port: u16,
    pub theme: String,
    pub rules: Rules,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            dns: "1.1.1.1".into(),
            ipv6: true,
            block_quic: true,
            verbose: false,
            auto_connect: false,
            login: false,
            tray: false,
            timer: 0,
            accent: "indigo".into(),
            url_test: false,
            ping_url: "https://www.gstatic.com/generate_204".into(),
            tun: false,
            port: 10808,
            theme: "system".into(),
            rules: Rules::default(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub outbound: Value,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub favorite: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub subscriptions: BTreeMap<String, String>,
    pub servers: Vec<Server>,
    pub selected: Option<String>,
    pub preferences: Preferences,
}

impl Profile {
    pub fn current(&self) -> Result<&Server, String> {
        self.servers
            .iter()
            .find(|s| Some(&s.id) == self.selected.as_ref())
            .ok_or_else(|| "Choose a server first.".to_owned())
    }
}

fn decode(value: &str) -> Result<String, String> {
    let v = value.trim().trim_end_matches('=');
    STANDARD_NO_PAD
        .decode(v)
        .or_else(|_| URL_SAFE_NO_PAD.decode(v))
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or_else(|| "Invalid base64 data.".to_owned())
}

fn unescape(value: &str) -> String {
    percent_decode_str(value).decode_utf8_lossy().into_owned()
}

fn outbound(mut raw: Value, label: &str) -> Result<Server, String> {
    let protocol = raw["protocol"]
        .as_str()
        .ok_or("Missing outbound protocol.")?;
    let settings = &raw["settings"];
    let endpoint;
    let remote = match protocol {
        "wireguard" => {
            let (host, port) = settings["peers"][0]["endpoint"]
                .as_str()
                .and_then(|e| e.rsplit_once(':'))
                .ok_or("Missing WireGuard endpoint.")?;
            endpoint =
                json!({"address":host.trim_matches(['[',']']),"port":port.parse::<u16>().ok()});
            &endpoint
        }
        "vmess" | "vless" if settings["vnext"].is_array() => &settings["vnext"][0],
        "shadowsocks" | "socks" | "http" | "trojan" if settings["servers"].is_array() => {
            &settings["servers"][0]
        }
        "vmess" | "vless" | "shadowsocks" | "socks" | "http" | "trojan" | "hysteria" => settings,
        _ => return Err("Unsupported outbound protocol.".into()),
    };
    let host = remote["address"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Missing server address.")?
        .to_owned();
    let port = remote["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .filter(|p| *p != 0)
        .ok_or("Invalid server port.")?;
    let name = if label.trim().is_empty() {
        host.clone()
    } else {
        label.trim().to_owned()
    };
    raw["tag"] = json!("proxy");
    Ok(Server {
        id: Uuid::new_v4().to_string(),
        name,
        host,
        port,
        outbound: raw,
        group: String::new(),
        favorite: false,
    })
}

fn stream(params: &BTreeMap<String, String>, fallback: &str) -> Result<Value, String> {
    let get = |k: &str| params.get(k).map(String::as_str).unwrap_or("");
    let security = params
        .get("security")
        .map(String::as_str)
        .unwrap_or(fallback);
    let net = match get("type") {
        "" | "tcp" | "raw" => "tcp",
        "ws" => "ws",
        "grpc" => "grpc",
        "httpupgrade" => "httpupgrade",
        "xhttp" => "xhttp",
        _ => return Err("Unsupported transport. Import an Xray outbound instead.".into()),
    };
    let mut result = json!({"network":net,"security":security});
    let path = params.get("path").map(String::as_str).unwrap_or("/");
    match net {
        "ws" => result["wsSettings"] = json!({"path":path,"headers":{"Host":get("host")}}),
        "grpc" => {
            result["grpcSettings"] =
                json!({"serviceName":get("serviceName"),"multiMode":get("mode")=="multi"})
        }
        "httpupgrade" => result["httpupgradeSettings"] = json!({"path":path,"host":get("host")}),
        "xhttp" => {
            result["xhttpSettings"] = json!({"path":path,"host":get("host"),"mode":get("mode")})
        }
        _ => {}
    }
    match security {
        "tls" => {
            let mut tls = json!({"serverName": get("sni")});
            if !get("fp").is_empty() {
                tls["fingerprint"] = json!(get("fp"));
            }
            if !get("alpn").is_empty() {
                tls["alpn"] = json!(get("alpn").split(',').collect::<Vec<_>>());
            }
            result["tlsSettings"] = tls;
        }
        "reality" => {
            result["realitySettings"] = json!({
                "serverName":get("sni"), "publicKey":get("pbk"), "shortId":get("sid"),
                "fingerprint":params.get("fp").map(String::as_str).unwrap_or("chrome"), "spiderX":get("spx")
            })
        }
        "none" | "" => {}
        _ => return Err("Unsupported transport security.".into()),
    }
    Ok(result)
}

fn vmess(value: &str) -> Result<Server, String> {
    let v: Value = serde_json::from_str(&decode(value)?).map_err(|_| "Invalid VMess profile.")?;
    let get = |key: &str| v[key].as_str().unwrap_or("");
    let port = get("port").parse::<u64>().ok().or(v["port"].as_u64());
    let mut params = BTreeMap::new();
    for (key, field) in [
        ("type", "net"),
        ("host", "host"),
        ("path", "path"),
        ("sni", "sni"),
        ("serviceName", "path"),
    ] {
        if !get(field).is_empty() {
            params.insert(key.to_owned(), get(field).to_owned());
        }
    }
    let tls = if get("tls") == "tls" { "tls" } else { "none" };
    let user = json!({"id": get("id"), "security":"auto","alterId":0});
    outbound(
        json!({
            "protocol":"vmess", "streamSettings":stream(&params,tls)?,
            "settings":{"vnext":[{"address":get("add"),"port":port,"users":[user]}]}
        }),
        get("ps"),
    )
}

fn link(line: &str) -> Result<Server, String> {
    if let Some(value) = line.strip_prefix("vmess://") {
        return vmess(value);
    }
    let u = Url::parse(line).map_err(|_| "Invalid link.")?;
    let host = u
        .host_str()
        .ok_or("Missing host.")?
        .trim_matches(['[', ']']);
    let user = unescape(u.username());
    let password = u.password().map(unescape);
    let params: BTreeMap<String, String> = u.query_pairs().into_owned().collect();
    let port = u.port().unwrap_or(443);
    let mut remote = json!({"address":host, "port":port});
    let mut raw = json!({});
    match u.scheme() {
        "vless" => {
            raw["protocol"] = json!("vless");
            remote["users"] = json!([{
                "id": user,
                "encryption":params.get("encryption").map(String::as_str).unwrap_or("none"),
                "flow":params.get("flow").map(String::as_str).unwrap_or("")
            }]);
            raw["settings"] = json!({"vnext":[remote]});
            raw["streamSettings"] = stream(&params, "none")?;
        }
        "trojan" => {
            raw["protocol"] = json!("trojan");
            remote["password"] = json!(user);
            raw["settings"] = json!({"servers":[remote]});
            raw["streamSettings"] = stream(&params, "tls")?;
        }
        "socks" | "socks5" => {
            raw["protocol"] = json!("socks");
            if !user.is_empty() {
                remote["users"] = json!([{"user":user, "pass":password.unwrap_or_default()}]);
            }
            raw["settings"] = json!({"servers":[remote]});
        }
        "hy2" | "hysteria2" => {
            if params.get("insecure").is_some_and(|v| v == "1") {
                return Err("Use a server with a trusted TLS certificate.".into());
            }
            raw = json!({"protocol":"hysteria","settings":{"version":2,"address":host,"port":port},
                "streamSettings":{"network":"hysteria","security":"tls","tlsSettings":{"alpn":["h3"],"serverName":params.get("sni").map_or(host,String::as_str)},
                    "hysteriaSettings":{"version":2,"auth":user,"obfs":params.get("obfs"),"obfsPassword":params.get("obfs-password")}}});
        }
        "wireguard" => {
            let public = params
                .get("publickey")
                .or_else(|| params.get("publicKey"))
                .ok_or("Missing peer public key.")?;
            let endpoint = format!("{}:{}", u.host_str().unwrap(), port);
            let mut peer =
                json!({"publicKey":public,"endpoint":endpoint,"allowedIPs":["0.0.0.0/0","::/0"]});
            if let Some(psk) = params.get("presharedkey") {
                peer["preSharedKey"] = json!(psk);
            }
            let addresses = params
                .get("address")
                .map_or("172.16.0.2/32", String::as_str)
                .split(',')
                .collect::<Vec<_>>();
            raw = json!({"protocol":"wireguard","settings":{"secretKey":user,"address":addresses,"peers":[peer]}});
            if let Some(mtu) = params.get("mtu").and_then(|s| s.parse::<u16>().ok()) {
                raw["settings"]["mtu"] = json!(mtu);
            }
            if let Some(bytes) = params.get("reserved") {
                raw["settings"]["reserved"] = json!(bytes
                    .split(',')
                    .map(str::parse::<u8>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| "Invalid reserved bytes.")?);
            }
        }
        "ss" => {
            if params.contains_key("plugin") {
                return Err("Shadowsocks plugins are unsupported.".into());
            }
            let (method, pass) = match password {
                Some(pass) => (user, pass),
                None => {
                    let decoded = decode(&user)?;
                    let (method, pass) =
                        decoded.split_once(':').ok_or("Invalid Shadowsocks link.")?;
                    (method.to_owned(), pass.to_owned())
                }
            };
            remote["method"] = json!(method);
            remote["password"] = json!(pass);
            raw = json!({"protocol":"shadowsocks","settings":{"servers":[remote]}});
        }
        _ => return Err("Use an Xray outbound, share links or a subscription body.".into()),
    }
    outbound(raw, &unescape(u.fragment().unwrap_or("")))
}

pub fn parse(input: &str) -> Result<Vec<Server>, String> {
    let text = input.trim();
    if text.is_empty() || text.len() > 4_000_000 {
        return Err("Enter a configuration under 4 MB.".into());
    }
    let decoded;
    let body = if text.contains("proxies:")
        || text.contains("://")
        || text.starts_with('{')
        || text.starts_with('[')
    {
        text
    } else {
        decoded = decode(&text.split_whitespace().collect::<String>())?;
        decoded.trim()
    };
    if !body.starts_with('{') && body.contains("proxies:") {
        let doc: Value = serde_yaml_ng::from_str(body).map_err(|_| "Invalid Clash YAML.")?;
        return convert_entries(doc["proxies"].as_array().ok_or("No proxies found.")?);
    }
    if body.starts_with('{') || body.starts_with('[') {
        let root: Value = serde_json::from_str(body).map_err(|_| "Invalid Xray JSON.")?;
        let entries = root["outbounds"]
            .as_array()
            .or_else(|| root.as_array())
            .map(|v| v.as_slice())
            .unwrap_or_else(|| std::slice::from_ref(&root));
        return convert_entries(entries);
    }
    let mut servers = Vec::new();
    for (i, line) in body.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match link(line) {
            Ok(server) => servers.push(server),
            Err(e) if body.lines().next() == Some(body) => {
                return Err(format!("Line {}. {e}", i + 1))
            }
            Err(_) => continue,
        }
    }
    if servers.is_empty() {
        return Err("No servers found.".into());
    }
    Ok(servers)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_local_links_and_normalizes_ranges() {
        let servers = parse("socks5://example.invalid:1080#Office").unwrap();
        assert_eq!(servers[0].name, "Office");
        let mut rules = Rules::default();
        rules.countries.insert("DE".into());
        rules.networks.insert("192.0.2.9/24".into());
        rules.validate().unwrap();
        assert!(rules.networks.contains("192.0.2.0/24"));
        rules.networks.insert("bad/900".into());
        assert!(rules.validate().is_err());
    }
}
fn convert_entries(entries: &[Value]) -> Result<Vec<Server>, String> {
    let servers: Vec<_> = entries
        .iter()
        .filter_map(|v| {
            let label = v["tag"]
                .as_str()
                .or_else(|| v["name"].as_str())
                .unwrap_or("");
            let raw = if v["protocol"].is_string() {
                v.clone()
            } else {
                convert_proxy(v)?
            };
            outbound(raw, label).ok()
        })
        .collect();
    if servers.is_empty() {
        Err("No supported proxy outbounds found.".into())
    } else {
        Ok(servers)
    }
}

// Convert the shared subset of Clash and sing-box server records.
fn convert_proxy(v: &Value) -> Option<Value> {
    let protocol = v["type"].as_str()?;
    let host = v["server"].as_str()?;
    let port = v["server_port"].as_u64().or_else(|| v["port"].as_u64())?;
    let mut server = json!({"address":host,"port":port});
    let tls = &v["tls"];
    let reality = if v["reality-opts"].is_object() {
        &v["reality-opts"]
    } else {
        &tls["reality"]
    };
    let security = if reality.is_object() && reality["enabled"] != false {
        "reality"
    } else if tls == true || tls["enabled"] == true || protocol == "trojan" {
        "tls"
    } else {
        "none"
    };
    let transport = &v["transport"];
    let mut params = BTreeMap::new();
    for (key, sources) in [
        ("type", vec![&transport["type"], &v["network"]]),
        (
            "sni",
            vec![&tls["server_name"], &v["servername"], &v["sni"]],
        ),
        ("path", vec![&transport["path"], &v["ws-opts"]["path"]]),
        (
            "host",
            vec![
                &transport["headers"]["Host"],
                &v["ws-opts"]["headers"]["Host"],
            ],
        ),
        (
            "serviceName",
            vec![
                &transport["service_name"],
                &v["grpc-opts"]["grpc-service-name"],
            ],
        ),
        ("pbk", vec![&reality["public_key"], &reality["public-key"]]),
        ("sid", vec![&reality["short_id"], &reality["short-id"]]),
        (
            "fp",
            vec![&tls["utls"]["fingerprint"], &v["client-fingerprint"]],
        ),
    ] {
        if let Some(x) = sources.iter().find_map(|s| s.as_str()) {
            params.insert(key.to_string(), x.to_owned());
        }
    }
    let stream = stream(&params, security).ok()?;
    match protocol {
        "vless" | "vmess" => {
            let mut user = json!({"id":v["uuid"].as_str()?});
            if protocol == "vless" {
                user["encryption"] = json!("none");
                user["flow"] = json!(v["flow"].as_str().unwrap_or(""));
            } else {
                user["security"] = json!("auto");
            }
            server["users"] = json!([user]);
            Some(json!({"protocol":protocol,"settings":{"vnext":[server]},"streamSettings":stream}))
        }
        "ss" | "shadowsocks" | "trojan" | "socks5" | "socks" | "http" => {
            let kind = match protocol {
                "ss" | "shadowsocks" => {
                    server["method"] = json!(v["method"].as_str().or(v["cipher"].as_str())?);
                    server["password"] = json!(v["password"].as_str()?);
                    "shadowsocks"
                }
                "trojan" => {
                    server["password"] = json!(v["password"].as_str()?);
                    "trojan"
                }
                _ => {
                    if v["username"].is_string() {
                        server["users"] = json!([{"user":v["username"],"pass":v["password"]}]);
                    }
                    if protocol == "http" {
                        "http"
                    } else {
                        "socks"
                    }
                }
            };
            Some(json!({"protocol":kind,"settings":{"servers":[server]},"streamSettings":stream}))
        }
        _ => None,
    }
}
