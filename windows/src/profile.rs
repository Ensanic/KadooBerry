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

#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Rules {
    pub countries: BTreeSet<String>,
    pub networks: BTreeSet<String>,
    pub apps: BTreeSet<String>,
    pub only_listed: bool,
}

impl Rules {
    pub fn validate(&mut self) -> Result<(), String> {
        let catalog: Vec<Value> = serde_json::from_str(COUNTRIES).map_err(|e| e.to_string())?;
        if self
            .countries
            .iter()
            .any(|code| !catalog.iter().any(|c| c["code"] == code.as_str()))
        {
            return Err("Unknown country code.".into());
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
        if self.apps.iter().any(|a| {
            a.len() <= 4
                || !a.is_char_boundary(a.len() - 4)
                || !a[a.len() - 4..].eq_ignore_ascii_case(".exe")
                || a.chars()
                    .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        }) {
            return Err("Enter an executable name such as example.exe.".into());
        }
        if self.only_listed && self.apps.is_empty() {
            return Err("Choose at least one app to tunnel.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub tun: bool,
    pub port: u16,
    pub theme: String,
    pub rules: Rules,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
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
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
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
    let remote = match protocol {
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
    let body = if text.contains("://") || text.starts_with('{') || text.starts_with('[') {
        text
    } else {
        decoded = decode(&text.split_whitespace().collect::<String>())?;
        decoded.trim()
    };
    if body.starts_with('{') || body.starts_with('[') {
        let root: Value = serde_json::from_str(body).map_err(|_| "Invalid Xray JSON.")?;
        let entries = root["outbounds"]
            .as_array()
            .or_else(|| root.as_array())
            .map(|v| v.as_slice())
            .unwrap_or_else(|| std::slice::from_ref(&root));
        let result: Vec<_> = entries
            .iter()
            .filter_map(|v| outbound(v.clone(), v["tag"].as_str().unwrap_or("")).ok())
            .collect();
        if result.is_empty() {
            return Err("No supported proxy outbounds found.".into());
        }
        return Ok(result);
    }
    let mut servers = Vec::new();
    for (i, line) in body.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        servers.push(link(line).map_err(|e| format!("Line {}. {e}", i + 1))?);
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
