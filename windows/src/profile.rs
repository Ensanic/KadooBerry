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

pub const AD_BLOCK_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "ads.youtube.com",
    "adnxs.com",
    "adsrvr.org",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "scorecardresearch.com",
    "quantserve.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "amplitude.com",
    "appsflyer.com",
    "adjust.com",
    "branch.io",
    "applovin.com",
    "unityads.unity3d.com",
    "vungle.com",
    "ironsrc.com",
    "mopub.com",
    "flurry.com",
    "ads.twitter.com",
    "ads.tiktok.com",
    "analytics.tiktok.com",
    "ads.facebook.com",
    "pixel.facebook.com",
    "an.facebook.com",
    "ads.linkedin.com",
    "ads.pinterest.com",
    "ads.reddit.com",
    "events.redditmedia.com",
    "amazon-adsystem.com",
    "advertising.com",
    "smartadserver.com",
    "yieldmo.com",
    "casalemedia.com",
    "indexww.com",
    "sharethrough.com",
    "triplelift.com",
    "teads.tv",
    "chartboost.com",
    "inmobi.com",
];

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
    #[serde(default)]
    pub block_ads: bool,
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
            block_ads: false,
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
                let bad_chars = a.is_empty()
                    || a.len() > 255
                    || a.chars()
                        .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c));
                #[cfg(target_os = "windows")]
                let bad_ext = a.len() <= 4
                    || !a.is_char_boundary(a.len() - 4)
                    || !a[a.len() - 4..].eq_ignore_ascii_case(".exe");
                #[cfg(not(target_os = "windows"))]
                let bad_ext = false;
                bad_chars || bad_ext
            }) {
                return Err(if cfg!(target_os = "windows") {
                    "Enter an executable name such as example.exe.".into()
                } else {
                    "Enter a valid application process name.".into()
                });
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
    pub dns_servers: Vec<crate::dns::DnsServer>,
    pub ipv6: bool,
    pub vpn_doh: bool,
    pub vpn_doq: bool,
    pub block_quic: bool,
    pub udp_priority: bool,
    #[serde(alias = "verbose", deserialize_with = "crate::logs::read_level")]
    pub log_level: crate::logs::Level,
    pub auto_connect: bool,
    pub login: bool,
    pub tray: bool,
    pub timer: u16,
    pub url_test: bool,
    pub ping_url: String,
    pub tun: bool,
    pub tun_proxy: bool,
    pub tun_lan: bool,
    pub local_lan: bool,
    pub port: u16,
    pub theme: String,
    pub ultra_low_usage: bool,
    pub no_history: bool,
    pub tray_servers: bool,
    pub hotkeys: bool,
    pub system_proxy: bool,
    pub vpn_bridge: bool,
    pub auto_failover: bool,
    pub auto_reconnect: bool,
    pub kill_switch: bool,
    pub sub_auto_refresh_hours: u16,
    pub rules: Rules,
}

impl Preferences {
    /// DNS servers used inside the VPN, in order.
    pub fn vpn_dns(&self) -> Vec<String> {
        crate::dns::inside_vpn(&self.dns, &self.dns_servers, self.ipv6)
    }

    pub fn proxy_address(&self) -> Option<std::net::Ipv4Addr> {
        use std::net::Ipv4Addr;
        if self.tun && !self.tun_proxy {
            return None;
        }
        let shared = if self.tun {
            self.tun_lan
        } else {
            self.local_lan && !self.vpn_bridge
        };
        Some(if shared {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        })
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            dns: "1.1.1.1".into(),
            dns_servers: crate::dns::defaults(),
            ipv6: true,
            vpn_doh: false,
            vpn_doq: false,
            block_quic: true,
            udp_priority: false,
            log_level: Default::default(),
            auto_connect: false,
            login: false,
            tray: false,
            timer: 0,
            url_test: false,
            ping_url: "https://www.gstatic.com/generate_204".into(),
            tun: false,
            tun_proxy: false,
            tun_lan: false,
            local_lan: false,
            port: 10808,
            theme: "system".into(),
            ultra_low_usage: false,
            no_history: false,
            tray_servers: false,
            hotkeys: false,
            system_proxy: false,
            vpn_bridge: false,
            auto_failover: false,
            auto_reconnect: true,
            kill_switch: false,
            sub_auto_refresh_hours: 0,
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
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub provider: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerEdit {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub tags: String,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub sni: Option<String>,
    #[serde(default)]
    pub fingerprint: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
}

impl Server {
    pub fn sni(&self) -> String {
        let ss = &self.outbound["streamSettings"];
        ss["tlsSettings"]["serverName"]
            .as_str()
            .or_else(|| ss["realitySettings"]["serverName"].as_str())
            .unwrap_or("")
            .to_owned()
    }

    pub fn fingerprint(&self) -> String {
        let ss = &self.outbound["streamSettings"];
        ss["tlsSettings"]["fingerprint"]
            .as_str()
            .or_else(|| ss["realitySettings"]["fingerprint"].as_str())
            .unwrap_or("")
            .to_owned()
    }

    /// HTTP and SOCKS proxies, the only servers with an optional username and password.
    pub fn is_proxy(&self) -> bool {
        matches!(self.outbound["protocol"].as_str(), Some("http" | "socks"))
    }

    pub fn account(&self) -> (String, String) {
        if !self.is_proxy() {
            return Default::default();
        }
        let settings = &self.outbound["settings"];
        let account = if settings["servers"].is_array() {
            &settings["servers"][0]["users"][0]
        } else {
            settings
        };
        let get = |key: &str| account[key].as_str().unwrap_or("").to_owned();
        (get("user"), get("pass"))
    }

    fn set_account(&mut self, user: &str, pass: &str) {
        let settings = &mut self.outbound["settings"];
        let nested = settings["servers"].is_array();
        let target = if nested {
            &mut settings["servers"][0]
        } else {
            settings
        };
        let Some(target) = target.as_object_mut() else {
            return;
        };
        for key in ["users", "user", "pass"] {
            target.remove(key);
        }
        if user.is_empty() && pass.is_empty() {
            return;
        }
        if nested {
            target.insert("users".into(), json!([{"user":user,"pass":pass}]));
        } else {
            target.insert("user".into(), json!(user));
            target.insert("pass".into(), json!(pass));
        }
    }

    pub fn apply_edit(&mut self, edit: &ServerEdit) -> Result<(), String> {
        if self.locked {
            return Err("Protected servers cannot be edited.".into());
        }
        let name = edit.name.trim();
        let host = edit.host.trim();
        if name.is_empty() || name.len() > 128 {
            return Err("Server name must be 1 to 128 characters.".into());
        }
        if host.is_empty() || host.len() > 253 {
            return Err("Enter a valid server host.".into());
        }
        if edit.port == 0 {
            return Err("Port must be between 1 and 65535.".into());
        }
        if edit.notes.len() > 500 {
            return Err("Notes must be under 500 characters.".into());
        }
        self.name = name.to_owned();
        let mut tags = Vec::new();
        for raw in edit
            .tags
            .split(|c: char| c.is_whitespace() || c == ',' || c == '،')
        {
            let tag = raw.trim_start_matches('#').to_lowercase();
            if !tag.is_empty() && !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        let tags = tags.join(" ");
        if tags.chars().count() > 256 {
            return Err("Tags must fit in 256 characters.".into());
        }
        self.tags = tags;
        self.notes = edit.notes.trim().to_owned();
        self.host = host.to_owned();
        self.port = edit.port;
        let proto = self.outbound["protocol"].as_str().unwrap_or("").to_owned();
        if self.outbound["settings"]["port"].is_number()
            && self.outbound["settings"]["address"].is_string()
        {
            self.outbound["settings"]["port"] = json!(self.port);
            self.outbound["settings"]["address"] = json!(self.host);
        }
        match proto.as_str() {
            "vless" | "vmess" => {
                if let Some(entry) = self.outbound["settings"]["vnext"].get_mut(0) {
                    entry["address"] = json!(self.host);
                    entry["port"] = json!(self.port);
                }
            }
            "trojan" | "shadowsocks" | "socks" | "http" | "hysteria" => {
                if let Some(entry) = self.outbound["settings"]["servers"].get_mut(0) {
                    entry["address"] = json!(self.host);
                    entry["port"] = json!(self.port);
                }
            }
            "wireguard" => {
                if let Some(peer) = self.outbound["settings"]["peers"].get_mut(0) {
                    let endpoint = if self.host.contains(':') {
                        format!("[{}]:{}", self.host, self.port)
                    } else {
                        format!("{}:{}", self.host, self.port)
                    };
                    peer["endpoint"] = json!(endpoint);
                }
            }
            _ => {}
        }
        if self.is_proxy() && (edit.username.is_some() || edit.password.is_some()) {
            let (user, pass) = self.account();
            self.set_account(
                edit.username.as_deref().unwrap_or(&user),
                edit.password.as_deref().unwrap_or(&pass),
            );
        }
        if let Some(sni) = &edit.sni {
            let sni = sni.trim();
            if self.outbound["protocol"] == "tuic" {
                let target = if sni.is_empty() {
                    self.host.clone()
                } else {
                    sni.to_owned()
                };
                self.outbound["settings"]["sni"] = json!(target);
            } else if let Some(ss) = self.outbound.get_mut("streamSettings") {
                if let Some(tls) = ss.get_mut("tlsSettings") {
                    if sni.is_empty() {
                        if let Some(obj) = tls.as_object_mut() {
                            obj.remove("serverName");
                        }
                    } else {
                        tls["serverName"] = json!(sni);
                    }
                }
                if let Some(reality) = ss.get_mut("realitySettings") {
                    if !sni.is_empty() {
                        reality["serverName"] = json!(sni);
                    }
                }
            }
        }
        if let Some(fp) = &edit.fingerprint {
            let fp = fp.trim();
            if let Some(ss) = self.outbound.get_mut("streamSettings") {
                for key in ["tlsSettings", "realitySettings"] {
                    if let Some(obj) = ss.get_mut(key).and_then(Value::as_object_mut) {
                        if fp.is_empty() {
                            obj.remove("fingerprint");
                        } else {
                            obj.insert("fingerprint".into(), json!(fp));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn export_share_link(&self) -> String {
        let proto = self.outbound["protocol"].as_str().unwrap_or("");
        let fallback = || {
            let mut out = self.outbound.clone();
            out["tag"] = json!(self.name);
            out.to_string()
        };
        let settings = &self.outbound["settings"];
        let ss = &self.outbound["streamSettings"];
        if !matches!(ss["network"].as_str(), None | Some("tcp" | "raw"))
            || ss["tlsSettings"]["alpn"].is_array()
            || settings["port"].is_number()
            || (proto == "socks" && ss["security"] == "tls")
            || (proto == "http"
                && (settings["headers"].is_object()
                    || !self.fingerprint().is_empty()
                    || !(self.sni().is_empty() || self.sni() == self.host)))
            || (proto == "trojan"
                && (ss["security"] == "reality" || !self.fingerprint().is_empty()))
            || (proto == "vless"
                && settings["vnext"][0]["users"][0]["encryption"]
                    .as_str()
                    .unwrap_or("none")
                    != "none")
        {
            return fallback();
        }
        let host_fmt = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let label =
            percent_encoding::utf8_percent_encode(&self.name, percent_encoding::NON_ALPHANUMERIC)
                .to_string();
        match proto {
            "vless" => {
                let id = self.outbound["settings"]["vnext"][0]["users"][0]["id"]
                    .as_str()
                    .unwrap_or("");
                let flow = self.outbound["settings"]["vnext"][0]["users"][0]["flow"]
                    .as_str()
                    .unwrap_or("");
                let ss = &self.outbound["streamSettings"];
                let net = ss["network"].as_str().unwrap_or("tcp");
                let sec = ss["security"].as_str().unwrap_or("none");
                let mut params = vec![
                    format!("type={net}"),
                    format!("security={sec}"),
                    "encryption=none".to_owned(),
                ];
                if !flow.is_empty() {
                    params.push(format!("flow={flow}"));
                }
                let sni = self.sni();
                if !sni.is_empty() {
                    params.push(format!("sni={sni}"));
                }
                let fp = self.fingerprint();
                if !fp.is_empty() {
                    params.push(format!("fp={fp}"));
                }
                if let Some(pbk) = ss["realitySettings"]["publicKey"].as_str() {
                    params.push(format!("pbk={pbk}"));
                }
                if let Some(sid) = ss["realitySettings"]["shortId"].as_str() {
                    if !sid.is_empty() {
                        params.push(format!("sid={sid}"));
                    }
                }
                if let Some(path) = ss["wsSettings"]["path"].as_str() {
                    params.push(format!(
                        "path={}",
                        percent_encoding::utf8_percent_encode(
                            path,
                            percent_encoding::NON_ALPHANUMERIC
                        )
                    ));
                }
                format!(
                    "vless://{id}@{host_fmt}:{}?{}#{label}",
                    self.port,
                    params.join("&")
                )
            }
            "trojan" => {
                let pw = self.outbound["settings"]["servers"][0]["password"]
                    .as_str()
                    .unwrap_or("");
                let ss = &self.outbound["streamSettings"];
                let net = ss["network"].as_str().unwrap_or("tcp");
                let sec = ss["security"].as_str().unwrap_or("tls");
                let mut params = vec![format!("type={net}"), format!("security={sec}")];
                let sni = self.sni();
                if !sni.is_empty() {
                    params.push(format!("sni={sni}"));
                }
                let pw =
                    percent_encoding::utf8_percent_encode(pw, percent_encoding::NON_ALPHANUMERIC);
                format!(
                    "trojan://{pw}@{host_fmt}:{}?{}#{label}",
                    self.port,
                    params.join("&")
                )
            }
            "shadowsocks" => {
                let s = &self.outbound["settings"]["servers"][0];
                let method = s["method"].as_str().unwrap_or("aes-256-gcm");
                let pw = s["password"].as_str().unwrap_or("");
                let creds = URL_SAFE_NO_PAD.encode(format!("{method}:{pw}"));
                format!("ss://{creds}@{host_fmt}:{}#{label}", self.port)
            }
            "socks" | "http" => {
                let scheme = match (proto, ss["security"].as_str()) {
                    ("socks", _) => "socks5",
                    (_, Some("tls")) => "https",
                    _ => "http",
                };
                let encode = |text: &str| {
                    percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC)
                        .to_string()
                };
                let auth = match self.account() {
                    (user, pass) if user.is_empty() && pass.is_empty() => String::new(),
                    (user, pass) => format!("{}:{}@", encode(&user), encode(&pass)),
                };
                format!("{scheme}://{auth}{host_fmt}:{}#{label}", self.port)
            }
            _ => fallback(),
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    // Local consent is deliberately outside portable backups and connection presets.
    pub discord: crate::presence::Settings,
    pub subscriptions: BTreeMap<String, String>,
    pub locked_subscriptions: BTreeMap<String, String>,
    pub subscription_history: BTreeMap<String, Vec<crate::subscriptions::Revision>>,
    pub usage: BTreeMap<String, crate::subscriptions::Usage>,
    pub subscription_fetched_at: BTreeMap<String, u64>,
    pub servers: Vec<Server>,
    pub chain: Vec<String>,
    pub selected: Option<String>,
    pub preferences: Preferences,
    pub profiles: Vec<crate::features::ConnectionProfile>,
    pub budgets: BTreeMap<String, crate::features::DataBudget>,
    pub health: BTreeMap<String, crate::features::ServerHealth>,
}

pub fn chain_compatible(out: &Value) -> bool {
    let network = out["streamSettings"]["network"]
        .as_str()
        .map(|s| s.to_ascii_lowercase());
    let has_h3 = out["streamSettings"]["tlsSettings"]["alpn"]
        .as_array()
        .is_some_and(|alpn| {
            alpn.iter()
                .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("h3")))
        });
    matches!(
        out["protocol"].as_str(),
        Some("vless" | "vmess" | "trojan" | "shadowsocks" | "http" | "socks")
    ) && !matches!(
        network.as_deref(),
        Some("kcp" | "mkcp" | "quic" | "hysteria")
    ) && !has_h3
        && out["proxySettings"].is_null()
        && out["streamSettings"]["sockopt"]["dialerProxy"].is_null()
}

impl Profile {
    pub fn chain_servers(&self) -> Result<Vec<&Server>, String> {
        if self.chain.is_empty() {
            return Ok(vec![]);
        }
        if self.chain.len() < 2 || self.selected.as_ref() != self.chain.last() {
            return Err("Check the Chain Tunnel route.".into());
        }
        let servers: BTreeMap<_, _> = self.servers.iter().map(|s| (&s.id, s)).collect();
        let mut used = BTreeSet::new();
        self.chain
            .iter()
            .map(|id| {
                let server = *servers.get(id).ok_or("Missing chain server.")?;
                if !used.insert(id) || !chain_compatible(&server.outbound) {
                    return Err("Choose distinct TCP-compatible servers.".into());
                }
                Ok(server)
            })
            .collect()
    }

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

pub(crate) fn outbound(mut raw: Value, label: &str) -> Result<Server, String> {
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
        "vmess" | "vless" | "shadowsocks" | "socks" | "http" | "trojan" | "hysteria" | "tuic" => {
            settings
        }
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
        notes: String::new(),
        tags: String::new(),
        locked: false,
        provider: String::new(),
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

/// Subscriptions and HTTP proxies share a scheme. An address that is only a host
/// with a port or credentials is a proxy; anything with a path is a subscription.
pub fn is_http_proxy(line: &str) -> bool {
    let line = line.trim();
    let line = line.split_once('#').map_or(line, |(address, _)| address);
    let Some((scheme, rest)) = line.split_once("://") else {
        return false;
    };
    let rest = match scheme.to_ascii_lowercase().as_str() {
        "http" => rest.strip_suffix('/').unwrap_or(rest),
        "https" => rest,
        _ => return false,
    };
    let port = rest.rsplit_once(':').map_or("", |(_, port)| port);
    !rest.contains(['/', '?', ' '])
        && (rest.contains('@') || (!port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())))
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
    let port = u.port().unwrap_or(match u.scheme() {
        "http" => 80,
        "socks" | "socks5" | "socks5h" => 1080,
        _ => 443,
    });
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
        "socks" | "socks5" | "socks5h" => {
            raw["protocol"] = json!("socks");
            // Some clients share socks://base64(user:password)@host:port.
            let (user, password) = match password {
                Some(password) => (user, password),
                None => decode(&user)
                    .ok()
                    .and_then(|s| s.split_once(':').map(|(u, p)| (u.to_owned(), p.to_owned())))
                    .unwrap_or((user, String::new())),
            };
            if !user.is_empty() || !password.is_empty() {
                remote["users"] = json!([{"user":user, "pass":password}]);
            }
            raw["settings"] = json!({"servers":[remote]});
        }
        "http" | "https" if is_http_proxy(line) => {
            raw["protocol"] = json!("http");
            let password = password.unwrap_or_default();
            if !user.is_empty() || !password.is_empty() {
                remote["users"] = json!([{"user":user, "pass":password}]);
            }
            if u.scheme() == "https" {
                raw["streamSettings"] =
                    json!({"network":"tcp","security":"tls","tlsSettings":{"serverName":host}});
            }
            raw["settings"] = json!({"servers":[remote]});
        }
        "tuic" => {
            let uuid = Uuid::parse_str(&user).map_err(|_| "Invalid TUIC UUID.")?;
            let pass = password
                .filter(|s| !s.is_empty())
                .ok_or("Missing TUIC password.")?;
            let opt = |name: &str| params.get(name).map(String::as_str);
            let congestion = opt("congestion_control")
                .or_else(|| opt("congestion"))
                .unwrap_or("cubic");
            let relay = opt("udp_relay_mode").unwrap_or("native");
            if !matches!(congestion, "cubic" | "bbr" | "new_reno")
                || !matches!(relay, "native" | "quic")
            {
                return Err("Invalid TUIC parameters.".into());
            }
            let alpn: Vec<_> = opt("alpn")
                .unwrap_or("h3")
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let alpn = if alpn.is_empty() { vec!["h3"] } else { alpn };
            raw = json!({"protocol":"tuic","settings":{"address":host,"port":port,"uuid":uuid.to_string(),
                "password":pass,"sni":opt("sni").or_else(||opt("server_name")).unwrap_or(host),
                "congestion":congestion,"relay":relay,"alpn":alpn}});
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
            if let Some(value) = params
                .get("keepalive")
                .or_else(|| params.get("persistentkeepalive"))
            {
                peer["keepAlive"] =
                    json!(value.parse::<u16>().map_err(|_| "Invalid keepalive.")?);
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
                if bytes.split(',').count() != 3 {
                    return Err("Invalid reserved bytes.".into());
                }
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

// Keep the interface and all peers together. OS commands, routes and DNS settings are never applied.
fn wg_file(text: &str) -> Result<Server, String> {
    let bad = "Invalid WireGuard configuration.";
    let mut section = 0;
    let mut interface = BTreeMap::<String, String>::new();
    let mut peer_fields = Vec::new();
    for line in text
        .lines()
        .map(|s| s.split('#').next().unwrap_or("").trim())
        .filter(|s| !s.is_empty())
    {
        match line.to_ascii_lowercase().as_str() {
            "[interface]" if section == 0 => {
                section = 1;
                continue;
            }
            "[peer]" if section >= 1 && peer_fields.len() < 128 => {
                peer_fields.push(BTreeMap::new());
                section = 2;
                continue;
            }
            _ => {}
        }
        let (name, value) = line.split_once('=').ok_or(bad)?;
        let name = name.trim().to_ascii_lowercase();
        match (section, name.as_str()) {
            (
                1,
                "dns" | "table" | "saveconfig" | "preup" | "postup" | "predown" | "postdown"
                | "listenport" | "fwmark",
            ) => continue,
            (1, "address" | "privatekey" | "mtu")
            | (
                2,
                "publickey" | "endpoint" | "allowedips" | "persistentkeepalive" | "presharedkey",
            ) => {}
            _ => return Err(bad.into()),
        }
        let fields = peer_fields.last_mut().unwrap_or(&mut interface);
        if let Some(old) = fields.get_mut(&name) {
            if name != "address" && name != "allowedips" {
                return Err(bad.into());
            }
            old.push(',');
            old.push_str(value.trim());
        } else {
            fields.insert(name, value.trim().to_string());
        }
    }
    let get = |name: &str| interface.get(name).map(String::as_str).ok_or(bad);
    let checked_key = |v: &str| -> Result<String, &'static str> {
        if base64::engine::general_purpose::STANDARD
            .decode(v)
            .map_err(|_| bad)?
            .len()
            != 32
        {
            return Err(bad);
        }
        Ok(v.to_owned())
    };
    let ranges = |list: &str| -> Result<Vec<String>, &'static str> {
        list.split(',')
            .map(|s| {
                s.trim()
                    .parse::<IpNet>()
                    .map(|ip| ip.to_string())
                    .map_err(|_| bad)
            })
            .collect()
    };
    let mut settings = json!({"secretKey":checked_key(get("privatekey")?)?,"address":ranges(get("address")?)?,"peers":[]});
    if let Ok(value) = get("mtu") {
        settings["mtu"] = json!(value.parse::<u16>().ok().filter(|n| *n >= 576).ok_or(bad)?);
    }

    let mut peers = Vec::new();
    let mut keys = BTreeSet::new();
    let mut first_host = String::new();
    if peer_fields.is_empty() {
        return Err(bad.into());
    }
    for fields in peer_fields {
        let get = |name: &str| fields.get(name).map(String::as_str).ok_or(bad);
        let peer_key = |name: &str| checked_key(get(name)?);
        let endpoint = get("endpoint")?;
        let url = Url::parse(&format!("udp://{endpoint}")).map_err(|_| bad)?;
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.path().is_empty()
            || url.port().unwrap_or(0) == 0
        {
            return Err(bad.into());
        }
        let host = url.host_str().ok_or(bad)?.trim_matches(['[', ']']);
        let mut peer = json!({"publicKey":peer_key("publickey")?,"endpoint":endpoint,"allowedIPs":ranges(get("allowedips")?)?});
        if fields.contains_key("presharedkey") {
            peer["preSharedKey"] = json!(peer_key("presharedkey")?);
        }
        if let Ok(value) = get("persistentkeepalive") {
            peer["keepAlive"] = json!(if value.eq_ignore_ascii_case("off") {
                0
            } else {
                value.parse::<u16>().map_err(|_| bad)?
            });
        }

        if peers.is_empty() {
            first_host = host.to_string();
        }
        if !keys.insert(peer["publicKey"].as_str().ok_or(bad)?.to_owned()) {
            return Err(bad.into());
        }
        peers.push(peer);
    }
    settings["peers"] = Value::Array(peers);
    outbound(
        json!({"protocol":"wireguard","settings":settings}),
        &first_host,
    )
}

pub fn parse(input: &str) -> Result<Vec<Server>, String> {
    let text = input.trim();
    if text.is_empty() || text.len() > 4_000_000 {
        return Err("Enter a configuration under 4 MB.".into());
    }
    if text
        .lines()
        .map(|s| s.split('#').next().unwrap_or("").trim())
        .find(|s| !s.is_empty())
        .is_some_and(|s| s.eq_ignore_ascii_case("[Interface]"))
    {
        return wg_file(text).map(|s| vec![s]);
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

    #[test]
    fn tells_proxies_from_subscriptions() {
        for proxy in [
            "http://192.0.2.1:8080",
            "http://192.0.2.1:80/",
            "http://user:pass@example.com",
            "https://example.com:443#My proxy",
            "https://user:p%40ss@example.com:8443",
            "http://[2001:db8::1]:3128",
        ] {
            assert!(is_http_proxy(proxy), "{proxy}");
            assert_eq!(parse(proxy).unwrap()[0].outbound["protocol"], "http");
        }
        for other in [
            "https://example.com",
            "https://example.com:8443/",
            "https://example.com:8443/sub?token=1",
            "https://user:pass@example.com/sub",
            "http://[2001:db8::1]",
            "socks5://192.0.2.1:1080",
        ] {
            assert!(!is_http_proxy(other), "{other}");
        }
    }

    #[test]
    fn proxies_keep_credentials_through_import_edit_and_share() {
        let text = "http://us%20er:p%40ss%3A%2Bw@192.0.2.1:80#Office\n\
                    https://example.com:8443#TLS\n\
                    socks5h://[2001:db8::1]\n\
                    socks://dXNlcjpwYXNz@192.0.2.2:1081";
        let mut servers = parse(text).unwrap();
        assert_eq!(servers.len(), 4);
        assert_eq!(servers[0].account(), ("us er".into(), "p@ss:+w".into()));
        assert_eq!((servers[0].name.as_str(), servers[0].port), ("Office", 80));
        assert_eq!(servers[1].sni(), "example.com");
        assert_eq!(
            (servers[2].host.as_str(), servers[2].port),
            ("2001:db8::1", 1080)
        );
        assert_eq!(servers[3].account(), ("user".into(), "pass".into()));
        for server in &servers {
            let link = server.export_share_link();
            assert!(link.contains("://"), "{link}");
            assert_eq!(parse(&link).unwrap()[0].outbound, server.outbound);
        }
        let mut edit = ServerEdit {
            id: String::new(),
            name: "Renamed".into(),
            notes: String::new(),
            tags: String::new(),
            host: "192.0.2.9".into(),
            port: 3128,
            sni: None,
            fingerprint: None,
            username: Some("new".into()),
            password: None,
        };
        servers[0].apply_edit(&edit).unwrap();
        assert_eq!(servers[0].account(), ("new".into(), "p@ss:+w".into()));
        edit.username = Some(String::new());
        edit.password = Some(String::new());
        servers[0].apply_edit(&edit).unwrap();
        assert!(servers[0].outbound["settings"]["servers"][0]["users"].is_null());
        assert_eq!(servers[0].outbound["settings"]["servers"][0]["port"], 3128);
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
