//! Saved DNS servers, and the DNS-only session that uses one without a VPN.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket},
    time::{Duration, Instant},
};

/// Addresses inside the DNS-only adapter. Nothing but DNS is routed to it.
const GATEWAY: &str = "172.19.1.1/29";
const RESOLVERS: [&str; 2] = ["172.19.1.2", "172.19.1.3"];
const MAX_SAVED: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsServer {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub secondary: String,
}

pub fn defaults() -> Vec<DnsServer> {
    [
        ("cloudflare", "Cloudflare", "1.1.1.1", "1.0.0.1"),
        ("google", "Google", "8.8.8.8", "8.8.4.4"),
        ("quad9", "Quad9", "9.9.9.9", "149.112.112.112"),
    ]
    .into_iter()
    .map(|(id, name, address, secondary)| DnsServer {
        id: id.into(),
        name: name.into(),
        address: address.into(),
        secondary: secondary.into(),
    })
    .collect()
}

fn parse(address: &str) -> Result<IpAddr, String> {
    let ip: IpAddr = address
        .trim()
        .parse()
        .map_err(|_| "Enter an IPv4 or IPv6 address, such as 1.1.1.1.")?;
    let broadcast = matches!(ip, IpAddr::V4(v4) if v4.is_broadcast());
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() || broadcast {
        return Err("This address cannot be used as a DNS server.".into());
    }
    Ok(ip)
}

/// Reachable from the local network or provider only, so never through a VPN server.
fn local_only(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_private() || v4.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => {
            let head = v6.segments()[0];
            head & 0xfe00 == 0xfc00 || head & 0xffc0 == 0xfe80
        }
    }
}

/// Why an address cannot be used inside the VPN, or None if it can be tried.
fn vpn_block(address: &str, ipv6: bool) -> Option<&'static str> {
    let ip = parse(address).ok()?;
    if local_only(ip) {
        Some("It is on a private network, which a VPN server cannot reach.")
    } else if ip.is_ipv6() && !ipv6 {
        Some("It uses IPv6, which is off for the VPN.")
    } else {
        None
    }
}

impl DnsServer {
    pub fn normalize(&mut self) -> Result<(), String> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() || self.name.chars().count() > 64 {
            return Err("Give this DNS a name of 1 to 64 characters.".into());
        }
        self.address = parse(&self.address)?.to_string();
        if !self.secondary.trim().is_empty() {
            self.secondary = parse(&self.secondary)?.to_string();
        }
        if self.secondary.trim().is_empty() || self.secondary == self.address {
            self.secondary.clear();
        }
        Ok(())
    }

    pub fn addresses(&self) -> Vec<&str> {
        [self.address.as_str(), self.secondary.as_str()]
            .into_iter()
            .filter(|a| !a.is_empty())
            .collect()
    }

    pub fn vpn_block(&self, ipv6: bool) -> Option<&'static str> {
        vpn_block(&self.address, ipv6)
    }
}

/// Drop unusable entries from a restored backup instead of rejecting all of it.
pub fn clean(list: &mut Vec<DnsServer>) {
    let mut seen = std::collections::BTreeSet::new();
    list.retain_mut(|dns| {
        if dns.id.is_empty() {
            dns.id = uuid::Uuid::new_v4().to_string();
        }
        dns.normalize().is_ok() && seen.insert(dns.id.clone())
    });
    list.truncate(MAX_SAVED);
}

pub fn upsert(list: &mut Vec<DnsServer>, mut dns: DnsServer) -> Result<(), String> {
    dns.normalize()?;
    if dns.id.is_empty() {
        if list.len() >= MAX_SAVED {
            return Err(format!("You can save up to {MAX_SAVED} DNS servers."));
        }
        dns.id = uuid::Uuid::new_v4().to_string();
        list.push(dns);
    } else {
        let saved = list.iter_mut().find(|item| item.id == dns.id);
        *saved.ok_or("This DNS no longer exists.")? = dns;
    }
    Ok(())
}

/// Servers used inside the VPN: the chosen address, plus the saved secondary that goes with it.
pub fn inside_vpn(address: &str, saved: &[DnsServer], ipv6: bool) -> Vec<String> {
    let mut servers = vec![address.to_owned()];
    if let Some(dns) = saved.iter().find(|dns| dns.address == address) {
        if !dns.secondary.is_empty() && vpn_block(&dns.secondary, ipv6).is_none() {
            servers.push(dns.secondary.clone());
        }
    }
    servers
}

/// An adapter that receives only DNS and forwards it unchanged, outside any proxy.
pub fn config(dns: &DnsServer, windows: bool) -> Value {
    let servers = dns.addresses();
    let tun = if windows {
        let resolvers = &RESOLVERS[..servers.len()];
        let routes: Vec<_> = resolvers.iter().map(|ip| format!("{ip}/32")).collect();
        // Windows asks every adapter at once, so DNS has to be kept off the others.
        json!({
            "name":"KadooBerry DNS","mtu":1500,"gateway":[GATEWAY],"dns":resolvers,
            "autoSystemRoutingTable":routes,"autoSystemWfpBlockLeak":["dns"],
            "autoOutboundsInterface":""
        })
    } else {
        // Xray points systemd-resolved at the address after the gateway, and undoes it on exit.
        json!({"name":"kasradns0","mtu":1500,"gateway":[GATEWAY],"autoSystemDnsToGateway":true})
    };
    // Windows moves on to the second resolver by itself. systemd-resolved is
    // given one address only, so there Xray has to fail over for lookups.
    let failover = !windows && servers.len() > 1;
    let mut outbounds = vec![json!({"tag":"direct","protocol":"freedom"})];
    let mut rules = vec![json!({"type":"field","inboundTag":["dns-in"],"outboundTag":"direct"})];
    for (index, server) in servers.iter().enumerate() {
        let tag = format!("dns-{index}");
        let actions = if failover {
            json!([{"action":"hijack","qType":"1,28"},{"action":"direct"}])
        } else {
            json!([{"action":"direct"}])
        };
        outbounds.push(json!({"tag":tag,"protocol":"dns","settings":{
            "rewriteAddress":server,"rewritePort":53,"rules":actions}}));
        rules.push(
            json!({"type":"field","inboundTag":["tun"],"ip":[RESOLVERS[index]],
            "port":53,"outboundTag":tag}),
        );
    }
    outbounds.push(json!({"tag":"block","protocol":"freedom","settings":{"firewall":[{"action":"block"}]}}));
    rules.push(json!({"type":"field","inboundTag":["tun"],"outboundTag":"block"}));
    let upstream: Vec<_> = servers
        .iter()
        .map(|address| json!({"address":address,"timeoutMs":2000}))
        .collect();
    json!({
        "log":{"loglevel":"warning","access":"none"},
        "dns":{"tag":"dns-in","servers":upstream,"queryStrategy":"UseIP"},
        "inbounds":[{"tag":"tun","protocol":"tun","settings":tun}],
        "outbounds":outbounds,
        "routing":{"rules":rules}
    })
}

/// A query for the IPv4 address of a host name.
pub fn query(id: u16, name: &str) -> Vec<u8> {
    query_for(id, name, A).expect("a valid host name")
}

const A: u16 = 1;
const AAAA: u16 = 28;

fn query_for(id: u16, host: &str, kind: u16) -> Option<Vec<u8>> {
    let mut packet = id.to_be_bytes().to_vec();
    packet.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in host.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 || !label.is_ascii() {
            return None;
        }
        packet.push(label.len() as u8);
        packet.extend(label.as_bytes());
    }
    packet.push(0);
    packet.extend(kind.to_be_bytes());
    packet.extend([0, 1]);
    Some(packet)
}

/// Addresses in a reply. None if it is cut short or malformed.
fn addresses_in(reply: &[u8]) -> Option<Vec<IpAddr>> {
    fn skip_name(reply: &[u8], mut at: usize) -> Option<usize> {
        loop {
            match *reply.get(at)? {
                0 => return Some(at + 1),
                length if length & 0xc0 == 0xc0 => return Some(at + 2),
                length => at += usize::from(length) + 1,
            }
        }
    }
    let number = |at: usize| Some(u16::from_be_bytes([*reply.get(at)?, *reply.get(at + 1)?]));
    let mut at = 12;
    for _ in 0..number(4)? {
        at = skip_name(reply, at)? + 4;
    }
    let mut found = Vec::new();
    for _ in 0..number(6)? {
        at = skip_name(reply, at)?;
        let kind = number(at)?;
        let length = usize::from(number(at + 8)?);
        let data = reply.get(at + 10..at + 10 + length)?;
        match kind {
            A => found.push(IpAddr::from(<[u8; 4]>::try_from(data).ok()?)),
            AAAA => found.push(IpAddr::from(<[u8; 16]>::try_from(data).ok()?)),
            _ => {}
        }
        at += 10 + length;
    }
    Some(found)
}

/// Look a name up without the system's resolver, which the Kill Switch holds back.
pub fn lookup(host: &str, servers: &[String]) -> Vec<IpAddr> {
    let ask = |server: IpAddr, kind: u16| -> Option<Vec<IpAddr>> {
        let bind = if server.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = UdpSocket::bind(bind).ok()?;
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let mark = crate::killswitch::MARK;
            // Without this, the firewall drops the query. That needs root, as TUN does.
            unsafe {
                libc::setsockopt(
                    socket.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_MARK,
                    &mark as *const u32 as *const libc::c_void,
                    std::mem::size_of::<u32>() as libc::socklen_t,
                );
            }
        }
        socket.connect(SocketAddr::new(server, 53)).ok()?;
        socket
            .set_read_timeout(Some(Duration::from_millis(1500)))
            .ok()?;
        let id = query_id();
        socket.send(&query_for(id, host, kind)?).ok()?;
        let mut reply = [0; 1500];
        let size = socket.recv(&mut reply).ok()?;
        if !answered(id, &reply[..size]) {
            return None;
        }
        let mut found = addresses_in(&reply[..size])?;
        // A VPN server is never on a private network from here. Such answers are forged.
        found.retain(|ip| !local_only(*ip) && !ip.is_loopback() && !ip.is_unspecified());
        Some(found)
    };
    for kind in [A, AAAA] {
        for server in servers.iter().filter_map(|s| s.parse().ok()) {
            if let Some(found) = ask(server, kind).filter(|found| !found.is_empty()) {
                return found;
            }
        }
    }
    Vec::new()
}

fn answered(id: u16, reply: &[u8]) -> bool {
    reply.len() > 12
        && reply[..2] == id.to_be_bytes()
        && reply[2] & 0x80 != 0
        && reply[3] & 0x0f == 0
        && reply[6..8] != [0, 0]
}

fn query_id() -> u16 {
    uuid::Uuid::new_v4().as_u128() as u16
}

/// Ask the server directly, without a proxy.
pub fn responds(address: &str) -> bool {
    let Ok(ip) = address.parse::<IpAddr>() else {
        return false;
    };
    let bind = if ip.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let attempt = || -> std::io::Result<bool> {
        let socket = UdpSocket::bind(bind)?;
        socket.connect(SocketAddr::new(ip, 53))?;
        socket.set_read_timeout(Some(Duration::from_millis(1500)))?;
        let id = query_id();
        socket.send(&query(id, "example.com"))?;
        let mut reply = [0; 1500];
        let size = socket.recv(&mut reply)?;
        Ok(answered(id, &reply[..size]))
    };
    (0..2).any(|_| attempt().unwrap_or(false))
}

/// Ask through a local SOCKS port, which hands DNS to the resolver of that Xray instance.
pub fn responds_through(socks_port: u16) -> Result<u64, String> {
    let attempt = || -> std::io::Result<Option<u64>> {
        let proxy = SocketAddr::from((Ipv4Addr::LOCALHOST, socks_port));
        let mut stream = TcpStream::connect_timeout(&proxy, Duration::from_secs(2))?;
        stream.set_read_timeout(Some(Duration::from_secs(8)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        stream.write_all(&[5, 1, 0])?;
        stream.read_exact(&mut [0; 2])?;
        // Any address works here: Xray answers port 53 from its own DNS servers.
        stream.write_all(&[5, 1, 0, 1, 192, 0, 2, 53, 0, 53])?;
        let mut head = [0; 10];
        stream.read_exact(&mut head)?;
        if head[1] != 0 {
            return Ok(None);
        }
        let id = query_id();
        let packet = query(id, "example.com");
        let start = Instant::now();
        stream.write_all(&(packet.len() as u16).to_be_bytes())?;
        stream.write_all(&packet)?;
        let mut size = [0; 2];
        stream.read_exact(&mut size)?;
        let mut reply = vec![0; usize::from(u16::from_be_bytes(size))];
        stream.read_exact(&mut reply)?;
        Ok(answered(id, &reply).then(|| start.elapsed().as_millis() as u64))
    };
    attempt()
        .ok()
        .flatten()
        .ok_or_else(|| "It did not answer through your VPN server.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dns(address: &str, secondary: &str) -> DnsServer {
        DnsServer {
            id: String::new(),
            name: " Home ".into(),
            address: address.into(),
            secondary: secondary.into(),
        }
    }

    #[test]
    fn only_public_reachable_servers_work_inside_the_vpn() {
        for (address, ipv6, inside) in [
            ("1.1.1.1", false, true),
            ("192.168.1.1", true, false),
            ("10.202.10.202", true, false),
            ("172.32.0.1", true, true),
            ("100.64.0.1", true, false),
            ("100.128.0.1", true, true),
            ("2606:4700:4700::1111", true, true),
            ("2606:4700:4700::1111", false, false),
            ("fd00::53", true, false),
            ("fe80::1", true, false),
        ] {
            assert_eq!(
                dns(address, "").vpn_block(ipv6).is_none(),
                inside,
                "{address}"
            );
        }
    }

    #[test]
    fn saved_entries_are_validated() {
        let mut list = defaults();
        upsert(&mut list, dns(" 9.9.9.10 ", "9.9.9.10")).unwrap();
        let added = list.last().unwrap().clone();
        assert_eq!(
            (added.name.as_str(), added.address.as_str()),
            ("Home", "9.9.9.10")
        );
        assert!(added.secondary.is_empty() && !added.id.is_empty());
        upsert(
            &mut list,
            DnsServer {
                name: "Work".into(),
                ..added
            },
        )
        .unwrap();
        assert_eq!((list.len(), list[3].name.as_str()), (4, "Work"));
        for bad in [
            "",
            "dns.google",
            "0.0.0.0",
            "127.0.0.1",
            "224.0.0.1",
            "1.1.1.1/32",
        ] {
            assert!(upsert(&mut list, dns(bad, "")).is_err(), "{bad}");
            assert!(bad.is_empty() || upsert(&mut list, dns("1.1.1.1", bad)).is_err());
        }
        let mut unknown = dns("1.1.1.1", "");
        unknown.id = "missing".into();
        assert!(upsert(&mut list, unknown).is_err());

        list.push(dns("bad", ""));
        list.push(list[0].clone());
        clean(&mut list);
        assert_eq!(list.len(), 4);
    }

    #[test]
    fn vpn_uses_the_saved_secondary_when_it_can() {
        let saved = vec![dns("8.8.8.8", "8.8.4.4"), dns("9.9.9.9", "192.168.1.1")];
        assert_eq!(inside_vpn("8.8.8.8", &saved, true), ["8.8.8.8", "8.8.4.4"]);
        assert_eq!(inside_vpn("9.9.9.9", &saved, true), ["9.9.9.9"]);
        assert_eq!(inside_vpn("1.1.1.1", &saved, true), ["1.1.1.1"]);
    }

    #[test]
    fn dns_only_routes_nothing_else() {
        let cfg = config(&dns("8.8.8.8", "8.8.4.4"), true);
        let tun = &cfg["inbounds"][0]["settings"];
        assert_eq!(
            tun["autoSystemRoutingTable"],
            json!(["172.19.1.2/32", "172.19.1.3/32"])
        );
        assert_eq!(cfg["outbounds"][2]["settings"]["rewriteAddress"], "8.8.4.4");
        let rules = cfg["routing"]["rules"].as_array().unwrap();
        assert_eq!(rules.last().unwrap()["outboundTag"], "block");
        let linux = config(&dns("192.168.1.1", ""), false);
        assert!(linux["inbounds"][0]["settings"]["autoSystemRoutingTable"].is_null());
        assert_eq!(
            linux["outbounds"][1]["settings"]["rules"],
            json!([{"action":"direct"}])
        );
    }

    #[test]
    fn addresses_are_read_past_aliases() {
        let mut reply = query_for(7, "vpn.example.com", A).unwrap();
        reply[2] = 0x81;
        reply[7] = 2;
        // An alias first, then its address. Both names point back into the question.
        reply.extend([0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xc0, 16]);
        reply.extend([0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 198, 51, 100, 7]);
        let expected: IpAddr = "198.51.100.7".parse().unwrap();
        assert_eq!(addresses_in(&reply), Some(vec![expected]));
        assert_eq!(addresses_in(&reply[..reply.len() - 1]), None);
        assert!(query_for(7, "a..b", A).is_none());
    }

    #[test]
    fn replies_must_match_and_contain_an_answer() {
        let mut reply = query(7, "example.com");
        assert!(!answered(7, &reply));
        reply[2] = 0x81;
        reply[7] = 1;
        assert!(answered(7, &reply));
        assert!(!answered(8, &reply));
        reply[3] = 3;
        assert!(!answered(7, &reply));
    }
}
