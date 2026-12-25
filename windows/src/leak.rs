//! The address others see, and a test for DNS and WebRTC leaks in the user's own browser.
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};

const PAGE: &str = include_str!("../../app/src/main/assets/leak-test.html");
const USER: &str = "kadooberry";
/// Names looked up through the VPN, to learn which resolvers belong to it.
const LOOKUPS: usize = 6;

/// A private way into the running core that always leaves through the VPN server,
/// whatever the split tunneling rules say. Other apps cannot use it without the password.
#[derive(Clone)]
pub struct Tunnel {
    port: u16,
    password: String,
}

impl Tunnel {
    pub fn new() -> Result<Self, String> {
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|socket| socket.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        Ok(Self {
            port,
            password: uuid::Uuid::new_v4().simple().to_string(),
        })
    }

    pub fn add_to(&self, config: &mut Value) {
        self.add_inbound(config, "check-in");
        if let Some(rules) = config["routing"]["rules"].as_array_mut() {
            // Lookups still go to the VPN's own DNS, as they do for other apps.
            let after_dns = rules
                .iter()
                .position(|rule| rule["port"] == 53)
                .map_or(0, |index| index + 1);
            rules.insert(
                after_dns,
                json!({"type":"field","inboundTag":["check-in"],"outboundTag":"proxy"}),
            );
        }
    }

    fn add_inbound(&self, config: &mut Value, tag: &str) {
        if let Some(inbounds) = config["inbounds"].as_array_mut() {
            inbounds.push(json!({
                "tag":tag,"listen":"127.0.0.1","port":self.port,"protocol":"http",
                "settings":{"accounts":[{"user":USER,"pass":self.password}]}
            }));
        }
    }

    /// An independent authenticated loopback listener for the map. Only the
    /// fixed HTTPS trace endpoints are reachable. No arbitrary destinations.
    pub fn add_origin_route(&self, config: &mut Value) {
        self.add_inbound(config, "origin-in");
        if let Some(rules) = config["routing"]["rules"].as_array_mut() {
            rules.insert(
                0,
                json!({"type":"field","inboundTag":["origin-in"],"outboundTag":"block"}),
            );
            rules.insert(
                0,
                json!({"type":"field","inboundTag":["origin-in"],"ip":["1.1.1.1","1.0.0.1"],
                "port":443,"network":"tcp","outboundTag":"direct"}),
            );
        }
    }

    /// Only the updater's authenticated loopback connection gets this direct route.
    pub fn add_update_route(&self, config: &mut Value) {
        self.add_inbound(config, "updates-in");
        let domains = crate::updates::HOSTS
            .iter()
            .map(|name| format!("full:{name}"))
            .collect::<Vec<_>>();
        if let Some(rules) = config["routing"]["rules"].as_array_mut() {
            rules.insert(
                0,
                json!({"type":"field","inboundTag":["updates-in"],"outboundTag":"block"}),
            );
            rules.insert(
                0,
                json!({"type":"field","inboundTag":["updates-in"],"domain":domains,
                "port":443,"network":"tcp","outboundTag":"direct"}),
            );
        }
        let tun_takes_system_dns = config["inbounds"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|inbound| inbound["settings"]["autoSystemDnsToGateway"].as_bool() == Some(true));
        if let Some(servers) = config["dns"]["servers"].as_array_mut() {
            // Local DNS is preferred when the OS resolver isn't redirected into TUN.
            // A direct HTTPS resolver also works when port 53 is held back by Kill Switch
            // or when Xray's autoSystemDnsToGateway refuses any "localhost" DNS upstream.
            servers.insert(
                0,
                json!({"address":"https://1.1.1.1/dns-query",
                "tag":"updates-dns","domains":domains,"skipFallback":true}),
            );
            if !tun_takes_system_dns {
                servers.insert(
                    0,
                    json!({"address":"localhost","domains":domains,"skipFallback":true}),
                );
            }
            config["dns"]["disableFallbackIfMatch"] = json!(true);
        }
        if let Some(rules) = config["routing"]["rules"].as_array_mut() {
            rules.insert(
                0,
                json!({"type":"field","inboundTag":["updates-dns"],
                "ip":["1.1.1.1"],"port":443,"outboundTag":"direct"}),
            );
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    fn connect(&self, target: &str) -> std::io::Result<TcpStream> {
        let proxy = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut stream = TcpStream::connect_timeout(&proxy, Duration::from_secs(2))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let login =
            base64::engine::general_purpose::STANDARD.encode(format!("{USER}:{}", self.password));
        stream.write_all(
            format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Authorization: Basic {login}\r\n\r\n")
                .as_bytes(),
        )?;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") && head.len() < 4096 {
            let mut byte = [0];
            stream.read_exact(&mut byte)?;
            head.push(byte[0]);
        }
        if head.starts_with(b"HTTP/1.1 200") || head.starts_with(b"HTTP/1.0 200") {
            Ok(stream)
        } else {
            Err(std::io::ErrorKind::ConnectionRefused.into())
        }
    }

    #[cfg(test)]
    pub fn reaches(&self, target: &str) -> bool {
        self.connect(target).is_ok()
    }

    #[cfg(test)]
    pub fn with_password(&self, password: &str) -> Self {
        Self {
            port: self.port,
            password: password.into(),
        }
    }

    /// Look a name up with the VPN's DNS. Only the resolver that asks for it matters.
    fn look_up(&self, name: &str) -> std::io::Result<()> {
        // Any address works here: Xray answers port 53 from its own DNS servers.
        let mut stream = self.connect("192.0.2.53:53")?;
        let packet = crate::dns::query(1, name);
        stream.write_all(&(packet.len() as u16).to_be_bytes())?;
        stream.write_all(&packet)?;
        stream.read_exact(&mut [0; 2])
    }
}

impl Tunnel {
    pub(crate) fn proxy(&self) -> Result<reqwest::Proxy, String> {
        reqwest::Proxy::all(format!("http://127.0.0.1:{}", self.port))
            .map(|proxy| proxy.basic_auth(USER, &self.password))
            .map_err(|e| e.to_string())
    }

    /// One verified HTTPS exchange over the current VPN, never a direct fallback.
    pub fn path_test(&self) -> [Option<u64>; 3] {
        let mut result = [None; 3];
        let mut test = || -> Option<()> {
            let start = Instant::now();
            let socket = self.connect("www.cloudflare.com:443").ok()?;
            result[0] = Some(start.elapsed().as_millis() as u64);
            let tls = native_tls::TlsConnector::new().ok()?;
            let start = Instant::now();
            let mut socket = tls.connect("www.cloudflare.com", socket).ok()?;
            result[1] = Some(start.elapsed().as_millis() as u64);
            let start = Instant::now();
            socket.write_all(b"GET /cdn-cgi/trace HTTP/1.1\r\nHost: www.cloudflare.com\r\nConnection: close\r\n\r\n").ok()?;
            let mut status = String::new();
            BufReader::new(socket.take(1024))
                .read_line(&mut status)
                .ok()?;
            if status.split_whitespace().nth(1)? == "200" {
                result[2] = Some(start.elapsed().as_millis() as u64);
            }
            Some(())
        };
        let _ = test();
        result
    }

    /// Whether the VPN server still passes traffic on.
    pub fn works(&self, url: &str) -> bool {
        self.proxy().is_ok_and(|proxy| {
            reqwest::blocking::Client::builder()
                .proxy(proxy)
                .timeout(Duration::from_secs(8))
                .build()
                .and_then(|client| client.get(url).send())
                .and_then(|reply| reply.error_for_status())
                .is_ok()
        })
    }
}

/// Without a tunnel, ask over the regular connection and ignore any system proxy.
fn get(tunnel: Option<&Tunnel>, url: &str) -> Result<String, String> {
    let builder = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(10));
    let client = match tunnel {
        Some(tunnel) => builder.proxy(tunnel.proxy()?),
        None => builder.no_proxy(),
    }
    .build()
    .map_err(|_| "TLS unavailable.")?;
    let mut body = String::new();
    client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|_| "No answer.".to_owned())?
        .take(200_000)
        .read_to_string(&mut body)
        .map_err(|e| e.to_string())?;
    Ok(body)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PublicIp {
    pub ip: IpAddr,
    /// ISO code, if the service that answered knows it.
    pub country: Option<String>,
}

fn parse_ip(body: &str) -> Option<PublicIp> {
    let field = |name: &str| {
        body.lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
    };
    Some(PublicIp {
        ip: field("ip").unwrap_or(body).trim().parse().ok()?,
        country: field("loc").and_then(country),
    })
}

/// Cloudflare uses XX for unknown and T1 for Tor.
fn country(code: &str) -> Option<String> {
    let code = code.trim().to_ascii_uppercase();
    (code.len() == 2 && code != "XX" && code.bytes().all(|c| c.is_ascii_uppercase()))
        .then_some(code)
}

pub fn origin(route: Option<&Tunnel>) -> Result<PublicIp, String> {
    let urls: &[&str] = if route.is_some() {
        &[
            "https://1.1.1.1/cdn-cgi/trace",
            "https://1.0.0.1/cdn-cgi/trace",
        ]
    } else {
        &[
            "https://1.1.1.1/cdn-cgi/trace",
            "https://1.0.0.1/cdn-cgi/trace",
            "https://www.cloudflare.com/cdn-cgi/trace",
            "https://checkip.amazonaws.com/",
        ]
    };
    for url in urls {
        if let Some(found) = get(route, url).ok().and_then(|body| parse_ip(&body)) {
            return Ok(found);
        }
    }
    Err("No origin address.".into())
}

pub fn public_ip(tunnel: Option<&Tunnel>) -> Result<PublicIp, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let urls = [
        "https://1.1.1.1/cdn-cgi/trace",
        "https://www.cloudflare.com/cdn-cgi/trace",
    ];
    for (idx, url) in urls.into_iter().enumerate() {
        let tx = tx.clone();
        let tunnel = tunnel.cloned();
        std::thread::spawn(move || {
            if idx > 0 {
                std::thread::sleep(Duration::from_millis(750));
            }
            let found = get(tunnel.as_ref(), url)
                .ok()
                .and_then(|body| parse_ip(&body));
            let _ = tx.send(found);
        });
    }
    drop(tx);
    for _ in 0..2 {
        if let Ok(Some(found)) = rx.recv() {
            return Ok(found);
        }
    }
    parse_ip(&get(tunnel, "https://checkip.amazonaws.com/")?)
        .ok_or_else(|| "Could not look up your IP address.".into())
}

/// The IPv4 and the IPv6 address, as far as the connection has them.
pub fn public_ips(tunnel: Option<&Tunnel>) -> Vec<PublicIp> {
    std::thread::scope(|scope| {
        let lookups = ["1.1.1.1", "[2606:4700:4700::1111]"].map(|host| {
            scope.spawn(move || {
                parse_ip(&get(tunnel, &format!("https://{host}/cdn-cgi/trace")).ok()?)
            })
        });
        let mut found: Vec<_> = lookups
            .into_iter()
            .filter_map(|lookup| lookup.join().ok().flatten())
            .collect();
        if found.is_empty() {
            found.extend(public_ip(tunnel));
        }
        found
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// Nothing outside the VPN was visible.
    Safe,
    /// Something differs from the VPN, but it is not known to be the user's own.
    Check,
    Leak,
    /// The browser gave no answer to judge.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Seen {
    ip: String,
    country: Option<String>,
    network: String,
    verdict: Verdict,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    vpn: Vec<PublicIp>,
    regular: Vec<PublicIp>,
    dns: Verdict,
    dns_servers: Vec<Seen>,
    webrtc: Verdict,
    webrtc_addresses: Vec<Seen>,
}

#[derive(Default, Deserialize)]
struct Browser {
    supported: bool,
    found: Vec<Candidate>,
}

#[derive(Deserialize)]
struct Candidate {
    ip: String,
    kind: String,
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(v6) => v6.segments()[0] & 0xe000 == 0x2000,
    }
}

/// A device changes the second half of its IPv6 address, but not the first.
fn same_place(a: IpAddr, b: IpAddr) -> bool {
    match (a, b) {
        (IpAddr::V6(a), IpAddr::V6(b)) => a.segments()[..4] == b.segments()[..4],
        _ => a == b,
    }
}

fn judge_webrtc(browser: &Browser, vpn: &[PublicIp], regular: &[PublicIp]) -> (Verdict, Vec<Seen>) {
    let mut seen: Vec<Seen> = Vec::new();
    for candidate in &browser.found {
        // Browsers hide local addresses behind .local names, which reveal nothing.
        let Ok(ip) = candidate.ip.parse::<IpAddr>() else {
            continue;
        };
        if !is_public(ip) || seen.iter().any(|s| s.ip == ip.to_string()) {
            continue;
        }
        let among = |list: &[PublicIp]| list.iter().find(|a| same_place(a.ip, ip)).cloned();
        let (verdict, known) = if let Some(known) = among(vpn) {
            (Verdict::Safe, Some(known))
        } else {
            let known = among(regular);
            // A public address on the device itself never belongs to the VPN server.
            let own = known.is_some() || candidate.kind == "host";
            (if own { Verdict::Leak } else { Verdict::Check }, known)
        };
        seen.push(Seen {
            ip: ip.to_string(),
            country: known.and_then(|known| known.country),
            network: String::new(),
            verdict,
        });
    }
    let worst = seen.iter().map(|s| s.verdict).max();
    let missing = if browser.supported && !browser.found.is_empty() {
        Verdict::Safe
    } else {
        Verdict::Unknown
    };
    (worst.unwrap_or(missing), seen)
}

type Resolver = (IpAddr, Option<String>, String);

fn parse_resolvers(body: &str) -> Vec<Resolver> {
    let text = |item: &Value, key: &str| item[key].as_str().unwrap_or("").trim().to_owned();
    serde_json::from_str::<Vec<Value>>(body)
        .unwrap_or_default()
        .iter()
        .filter(|item| item["type"] == "dns")
        .filter_map(|item| {
            Some((
                text(item, "ip").parse().ok()?,
                country(&text(item, "country")),
                text(item, "asn").chars().take(80).collect(),
            ))
        })
        .collect()
}

/// The browser should use the resolvers that the VPN itself uses.
fn judge_dns(
    browser: &[Resolver],
    through_vpn: &[Resolver],
    vpn: &[PublicIp],
    regular: &[PublicIp],
) -> (Verdict, Vec<Seen>) {
    let expected: BTreeSet<_> = through_vpn
        .iter()
        .map(|(_, country, network)| (country, network))
        .collect();
    let country_of = |list: &[PublicIp]| list.iter().find_map(|a| a.country.clone());
    let home = country_of(regular).filter(|code| Some(code) != country_of(vpn).as_ref());
    let seen: Vec<Seen> = browser
        .iter()
        .map(|(ip, country, network)| Seen {
            ip: ip.to_string(),
            country: country.clone(),
            network: network.clone(),
            verdict: if expected.contains(&(country, network)) {
                Verdict::Safe
            } else if home.is_some() && home == *country {
                Verdict::Leak
            } else {
                Verdict::Check
            },
        })
        .collect();
    let worst = seen.iter().map(|s| s.verdict).max();
    (worst.unwrap_or(Verdict::Unknown), seen)
}

pub struct Test {
    listener: TcpListener,
    path: String,
    probe: String,
    tunnel: Tunnel,
    regular: Vec<PublicIp>,
}

fn probe_id(tunnel: &Tunnel) -> Result<String, String> {
    let id = get(Some(tunnel), "https://bash.ws/id")?.trim().to_owned();
    // The value ends up in a page and in host names.
    if id.is_empty() || id.len() > 63 || !id.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return Err("The DNS test service is unavailable.".into());
    }
    Ok(id)
}

impl Test {
    pub fn new(tunnel: Tunnel, regular: Vec<PublicIp>) -> Result<Self, String> {
        let probe = probe_id(&tunnel).map_err(|_| {
            "Could not reach the test service through the VPN. Check the connection and try again."
        })?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
        Ok(Self {
            listener,
            path: format!("/{}", uuid::Uuid::new_v4().simple()),
            probe,
            tunnel,
            regular,
        })
    }

    pub fn url(&self) -> String {
        let port = self.listener.local_addr().map_or(0, |a| a.port());
        format!("http://127.0.0.1:{port}{}", self.path)
    }

    /// Serve the page to one browser and wait for what it found.
    fn browser(&self, limit: Duration) -> Result<Browser, String> {
        self.listener
            .set_nonblocking(true)
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Ok(Some(found)) = self.answer(stream) {
                        return Ok(found);
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        Err("The browser did not finish the test. Keep its page open and try again.".into())
    }

    fn answer(&self, stream: TcpStream) -> std::io::Result<Option<Browser>> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut out = stream.try_clone()?;
        let mut input = BufReader::new(stream.take(64 * 1024));
        let mut request = String::new();
        input.read_line(&mut request)?;
        let mut length = 0;
        loop {
            let mut line = String::new();
            if input.read_line(&mut line)? == 0 || line.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut parts = request.split_whitespace();
        let (method, path) = (parts.next(), parts.next());
        let mut found = None;
        let (status, body) = match (method, path == Some(self.path.as_str())) {
            (Some("GET"), true) => (
                "200 OK",
                PAGE.replace("__PROBE__", &self.probe)
                    .replace("__LANG__", crate::system::language()),
            ),
            (Some("POST"), true) if length <= 32 * 1024 => {
                let mut body = vec![0; length];
                input.read_exact(&mut body)?;
                found = serde_json::from_slice(&body).ok();
                let ok = found.is_some();
                (if ok { "200 OK" } else { "400 Bad Request" }, String::new())
            }
            _ => ("404 Not Found", String::new()),
        };
        write!(
            out,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )?;
        Ok(found)
    }

    /// Resolvers seen when the VPN looks names up, either itself or at its server.
    fn vpn_resolvers(&self) -> Vec<Resolver> {
        let Ok(id) = probe_id(&self.tunnel) else {
            return Vec::new();
        };
        std::thread::scope(|scope| {
            for n in 1..=LOOKUPS {
                let name = format!("{n}.{id}.bash.ws");
                scope.spawn(move || {
                    let _ = if n % 2 == 0 {
                        self.tunnel.look_up(&name)
                    } else {
                        self.tunnel.connect(&format!("{name}:443")).map(drop)
                    };
                });
            }
        });
        self.resolvers(&id)
    }

    fn resolvers(&self, id: &str) -> Vec<Resolver> {
        get(
            Some(&self.tunnel),
            &format!("https://bash.ws/dnsleak/test/{id}?json"),
        )
        .map(|body| parse_resolvers(&body))
        .unwrap_or_default()
    }

    pub fn run(self) -> Result<Report, String> {
        let vpn = public_ips(Some(&self.tunnel));
        if vpn.is_empty() {
            return Err(
                "The VPN server did not answer. Check the connection and try again.".into(),
            );
        }
        let (browser, expected) = std::thread::scope(|scope| {
            let expected = scope.spawn(|| self.vpn_resolvers());
            let browser = self.browser(Duration::from_secs(90));
            (browser, expected.join().unwrap_or_default())
        });
        let browser = browser?;
        let regular = &self.regular;
        let (webrtc, webrtc_addresses) = judge_webrtc(&browser, &vpn, regular);
        let (dns, dns_servers) = judge_dns(&self.resolvers(&self.probe), &expected, &vpn, regular);
        Ok(Report {
            dns,
            dns_servers,
            webrtc,
            webrtc_addresses,
            vpn,
            regular: self.regular,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ip: &str, code: &str) -> PublicIp {
        PublicIp {
            ip: ip.parse().unwrap(),
            country: country(code),
        }
    }

    #[test]
    fn update_route_is_private_and_limited_to_release_hosts() {
        let updater = Tunnel::new().unwrap();
        let mut config = json!({
            "inbounds": [],
            "dns": {"servers": ["localhost"]},
            "routing": {"rules": [{"outboundTag": "proxy"}]}
        });
        updater.add_update_route(&mut config);
        let inbound = &config["inbounds"][0];
        assert_eq!(inbound["listen"], "127.0.0.1");
        assert_eq!(inbound["settings"]["accounts"][0]["pass"], updater.password);
        let rules = config["routing"]["rules"].as_array().unwrap();
        assert_eq!(rules[1]["port"], 443);
        assert_eq!(rules[1]["inboundTag"], json!(["updates-in"]));
        assert_eq!(rules[1]["outboundTag"], "direct");
        assert!(rules[1]["domain"]
            .as_array()
            .unwrap()
            .contains(&json!("full:api.github.com")));
        assert_eq!(rules[2]["inboundTag"], json!(["updates-in"]));
        assert_eq!(rules[2]["outboundTag"], "block");
        assert_eq!(rules[3]["outboundTag"], "proxy");
    }

    #[test]
    fn update_route_omits_localhost_dns_when_tun_takes_system_dns() {
        let updater = Tunnel::new().unwrap();
        let mut config = json!({
            "inbounds": [{"tag": "tun", "protocol": "tun", "settings": {"autoSystemDnsToGateway": true}}],
            "dns": {"servers": ["1.1.1.1"]},
            "routing": {"rules": [{"outboundTag": "proxy"}]}
        });
        updater.add_update_route(&mut config);
        let servers = config["dns"]["servers"].as_array().unwrap();
        assert!(
            !servers
                .iter()
                .any(|s| s == "localhost" || s["address"] == "localhost"),
            "localhost DNS breaks Xray autoSystemDnsToGateway: {servers:?}"
        );
        assert!(servers
            .iter()
            .any(|s| s["address"] == "https://1.1.1.1/dns-query"));
    }

    #[test]
    fn map_origin_route_allows_only_the_trace_ip_on_https() {
        let route = Tunnel::new().unwrap();
        let mut cfg = json!({"inbounds":[], "routing":{"rules":[{"outboundTag":"proxy"}]}});
        route.add_origin_route(&mut cfg);
        let rules = &cfg["routing"]["rules"];
        assert_eq!(cfg["inbounds"][0]["listen"], "127.0.0.1");
        assert_eq!(
            cfg["inbounds"][0]["settings"]["accounts"][0]["pass"],
            route.password
        );
        assert_eq!(rules[0]["ip"], json!(["1.1.1.1", "1.0.0.1"]));
        assert_eq!(rules[0]["port"], 443);
        assert_eq!(rules[0]["inboundTag"], json!(["origin-in"]));
        assert_eq!(rules[1]["outboundTag"], "block");
        assert_eq!(rules[1]["inboundTag"], rules[0]["inboundTag"]);
    }

    #[test]
    fn reads_both_address_services() {
        let trace = "fl=1\nh=www.cloudflare.com\nip=198.51.100.7\nts=1\nloc=NL\ntls=TLSv1.3\n";
        assert_eq!(parse_ip(trace), Some(at("198.51.100.7", "NL")));
        assert_eq!(parse_ip("2001:db8::7\n"), Some(at("2001:db8::7", "")));
        assert_eq!(parse_ip("ip=198.51.100.7\nloc=T1").unwrap().country, None);
        assert_eq!(parse_ip("<html>blocked</html>"), None);
    }

    #[test]
    fn webrtc_is_judged_by_whose_address_it_shows() {
        let vpn = [at("198.51.100.7", "NL")];
        let home = [at("203.0.113.8", "IR"), at("2001:db8:1:2::9", "IR")];
        let run = |found: &[(&str, &str)]| {
            let browser = Browser {
                supported: true,
                found: found
                    .iter()
                    .map(|(ip, kind)| Candidate {
                        ip: ip.to_string(),
                        kind: kind.to_string(),
                    })
                    .collect(),
            };
            judge_webrtc(&browser, &vpn, &home)
        };
        let local = ("1c5a.local", "host");
        assert_eq!(
            run(&[local, ("192.168.1.4", "host")]),
            (Verdict::Safe, vec![])
        );
        assert_eq!(run(&[local, ("198.51.100.7", "srflx")]).0, Verdict::Safe);
        assert_eq!(run(&[("203.0.113.5", "srflx")]).0, Verdict::Check);
        assert_eq!(run(&[("203.0.113.5", "host")]).0, Verdict::Leak);
        let (verdict, seen) = run(&[("198.51.100.7", "srflx"), ("2001:db8:1:2::1", "srflx")]);
        assert_eq!(
            (verdict, seen[1].country.as_deref()),
            (Verdict::Leak, Some("IR"))
        );
        let silent = Browser::default();
        assert_eq!(judge_webrtc(&silent, &vpn, &[]).0, Verdict::Unknown);
    }

    #[test]
    fn dns_is_compared_with_the_vpns_own_resolvers() {
        let body = |ip: &str, code: &str, asn: &str| {
            format!(
                r#"[{{"type":"ip","ip":"198.51.100.7","country":"NL","asn":"AS1"}},
                {{"type":"dns","ip":"{ip}","country":"{code}","asn":"{asn}"}},
                {{"type":"conclusion","ip":"DNS is not leaking."}}]"#
            )
        };
        let vpn = [at("198.51.100.7", "NL")];
        let home = [at("203.0.113.5", "IR")];
        let own = parse_resolvers(&body("192.0.2.1", "NL", "AS13335 Cloudflare"));
        assert_eq!(own.len(), 1);
        let run = |ip, code, asn| {
            let seen = parse_resolvers(&body(ip, code, asn));
            judge_dns(&seen, &own, &vpn, &home).0
        };
        assert_eq!(run("192.0.2.9", "NL", "AS13335 Cloudflare"), Verdict::Safe);
        assert_eq!(run("192.0.2.9", "IR", "AS13335 Cloudflare"), Verdict::Leak);
        assert_eq!(run("192.0.2.9", "DE", "AS15169 Google"), Verdict::Check);
        assert_eq!(judge_dns(&[], &own, &vpn, &[]).0, Verdict::Unknown);
        assert!(parse_resolvers("blocked").is_empty());
    }

    #[test]
    fn page_is_served_only_at_its_private_path() {
        let test = Test {
            listener: TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap(),
            path: "/secret".into(),
            probe: "abc123".into(),
            tunnel: Tunnel::new().unwrap(),
            regular: Vec::new(),
        };
        let address = test.listener.local_addr().unwrap();
        let ask = move |request: String| {
            let mut stream = TcpStream::connect(address).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            reply
        };
        let client = std::thread::spawn(move || {
            assert!(ask("GET / HTTP/1.1\r\n\r\n".into()).starts_with("HTTP/1.1 404"));
            let page = ask("GET /secret HTTP/1.1\r\n\r\n".into());
            assert!(page.starts_with("HTTP/1.1 200") && page.contains(r#"probe = "abc123""#));
            let found = r#"{"supported":true,"found":[{"ip":"198.51.100.7","kind":"srflx"}]}"#;
            let post = |path, body: &str| {
                ask(format!(
                    "POST {path} HTTP/1.1\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                ))
            };
            assert!(post("/other", found).starts_with("HTTP/1.1 404"));
            assert!(post("/secret", "nonsense").starts_with("HTTP/1.1 400"));
            assert!(post("/secret", found).starts_with("HTTP/1.1 200"));
        });
        let browser = test.browser(Duration::from_secs(5)).unwrap();
        client.join().unwrap();
        assert_eq!(browser.found[0].ip, "198.51.100.7");
        assert!(test.browser(Duration::from_millis(80)).is_err());
    }
}
