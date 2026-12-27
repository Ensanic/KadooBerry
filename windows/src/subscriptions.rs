use crate::profile::{self, Profile, Server};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    time::Duration,
};

const HISTORY_LIMIT: usize = 5;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub id: String,
    pub at: u64,
    pub restored: bool,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    servers: Vec<Server>,
}

pub fn checkpoint(profile: &Profile, group: &str) -> Option<String> {
    let revision = profile
        .subscription_history
        .get(group)
        .and_then(|entries| entries.first())
        .map(|entry| entry.id.as_str())
        .unwrap_or("");
    let fetched = profile
        .subscription_fetched_at
        .get(group)
        .copied()
        .unwrap_or_default();
    Some(format!("{fetched}:{revision}"))
}

pub fn refresh_due(profile: &Profile, group: &str, now: u64) -> bool {
    let prefs = &profile.preferences;
    let fetched = profile
        .subscription_fetched_at
        .get(group)
        .copied()
        .unwrap_or_default();
    !prefs.ultra_low_usage
        && prefs.sub_auto_refresh_hours > 0
        && (fetched == 0
            || fetched > now
            || now - fetched >= u64::from(prefs.sub_auto_refresh_hours) * 3_600_000)
}

pub fn record(target: &mut Profile, group: &str, before: Vec<Server>, restored: bool) {
    if before.is_empty() {
        return;
    }
    let old: HashMap<_, _> = before.iter().map(|server| (&server.id, server)).collect();
    let new: HashMap<_, _> = target
        .servers
        .iter()
        .filter(|server| server.group == group)
        .map(|server| (&server.id, server))
        .collect();
    let key = |server: &Server| {
        (
            server.host.clone(),
            server.port,
            server.name.clone(),
            server.outbound["protocol"].to_string(),
        )
    };
    let mut missing = HashMap::new();
    let mut removed = 0;
    let mut added = 0;
    let mut changed = 0;
    for (id, server) in &old {
        if !new.contains_key(id) {
            removed += 1;
            *missing.entry(key(server)).or_insert(0usize) += 1;
        }
    }
    for (id, server) in &new {
        if let Some(previous) = old.get(id) {
            changed +=
                usize::from(previous.name != server.name || previous.outbound != server.outbound);
        } else if let Some(count) = missing.get_mut(&key(server)).filter(|count| **count > 0) {
            *count -= 1;
            removed -= 1;
            changed += 1;
        } else {
            added += 1;
        }
    }
    if added + removed + changed > 0 {
        let history = target.subscription_history.entry(group.into()).or_default();
        history.insert(
            0,
            Revision {
                id: uuid::Uuid::new_v4().to_string(),
                at: crate::features::now_ms(),
                restored,
                added,
                removed,
                changed,
                servers: before,
            },
        );
        history.truncate(HISTORY_LIMIT);
    }
}

pub fn restore(target: &mut Profile, group: &str, id: &str) -> Result<(), String> {
    if !target.subscriptions.contains_key(group) {
        return Err("Unknown subscription.".into());
    }
    let snapshot = target
        .subscription_history
        .get(group)
        .into_iter()
        .flatten()
        .find(|entry| entry.id == id)
        .ok_or("History entry no longer exists.")?
        .servers
        .clone();
    let before: Vec<Server> = target
        .servers
        .iter()
        .filter(|server| server.group == group)
        .cloned()
        .collect();
    target.servers.retain(|server| server.group != group);
    target
        .servers
        .extend(snapshot.into_iter().map(|mut server| {
            if let Some(current) = before.iter().find(|current| current.id == server.id) {
                server.favorite = current.favorite;
            }
            server
        }));
    if target.current().is_err() {
        target.selected = target.servers.first().map(|server| server.id.clone());
    }
    record(target, group, before, true);
    Ok(())
}

/// Traffic and expiry that a provider reports in the `subscription-userinfo` header.
/// Zero means the provider sets no limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Usage {
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub expires_at_ms: u64,
}

impl Usage {
    pub fn parse(header: &str) -> Option<Self> {
        let mut usage = Self::default();
        let mut known = false;
        for (key, value) in header.split(';').filter_map(|part| part.split_once('=')) {
            // Some panels write decimals or exponents. Negative values mean unlimited.
            let Ok(number) = value.trim().parse::<f64>() else {
                continue;
            };
            if !number.is_finite() {
                continue;
            }
            let number = number as u64;
            match key.trim().to_ascii_lowercase().as_str() {
                "upload" | "download" => usage.used_bytes = usage.used_bytes.saturating_add(number),
                "total" => usage.total_bytes = number,
                // The convention is seconds, but a few panels send milliseconds.
                "expire" if number > 100_000_000_000 => usage.expires_at_ms = number,
                "expire" => usage.expires_at_ms = number * 1000,
                _ => continue,
            }
            known = true;
        }
        known.then_some(usage)
    }
}

const SHARE_LINKS: [&str; 11] = [
    "vless://",
    "vmess://",
    "trojan://",
    "ss://",
    "tuic://",
    "hysteria2://",
    "hy2://",
    "wireguard://",
    "socks://",
    "socks5://",
    "socks5h://",
];

/// Whether copied text is worth offering to import. An ordinary web address is not,
/// so an HTTPS link must look like a subscription.
pub fn is_config_link(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.len() > 200_000 {
        return false;
    }
    if crate::seal::is_sealed(text) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if lower.lines().any(|line| {
        SHARE_LINKS
            .iter()
            .any(|scheme| line.trim().starts_with(scheme))
    }) {
        return true;
    }
    let Ok(address) = url::Url::parse(text) else {
        return false;
    };
    if text.contains(char::is_whitespace) || !matches!(address.scheme(), "http" | "https") {
        return false;
    }
    if profile::is_http_proxy(text) {
        return !address.username().is_empty();
    }
    address.scheme() == "https"
        && (address.host_str().is_some_and(|h| h.starts_with("sub."))
            || address.path().to_ascii_lowercase().split('/').any(|part| {
                part.starts_with("sub")
                    || matches!(part, "clash" | "v2ray" | "singbox" | "sing-box")
            }))
}

/// True when importing this text again would change nothing.
pub fn already_imported(text: &str, target: &Profile) -> bool {
    let text = text.trim();
    if crate::seal::is_sealed(text) {
        return false;
    }
    target.subscriptions.values().any(|url| url == text)
        || profile::parse(text).is_ok_and(|servers| {
            servers
                .iter()
                .all(|new| target.servers.iter().any(|s| s.outbound == new.outbound))
        })
}

pub struct Import {
    pub group: String,
    url: Option<String>,
    servers: Vec<Server>,
    usage: Option<Usage>,
    locked: bool,
    provider: String,
}

pub fn prepare_with_password(
    source: &str,
    group: &str,
    password: Option<&str>,
) -> Result<Import, String> {
    if crate::seal::is_sealed(source) {
        let sealed = crate::seal::open(source, password)?;
        let chosen_group = if !group.trim().is_empty() {
            group.trim().to_owned()
        } else if !sealed.name.is_empty() {
            sealed.name.clone()
        } else if !sealed.provider.is_empty() {
            sealed.provider.clone()
        } else if sealed.kind == "subscription" {
            "Protected".to_owned()
        } else {
            String::new()
        };
        let mut import = prepare(&sealed.payload, &chosen_group)?;
        if sealed.kind == "subscription" && import.url.is_none() {
            return Err("Sealed subscription does not contain a valid HTTPS URL.".into());
        }
        import.locked = true;
        import.provider = sealed.provider.clone();
        for server in &mut import.servers {
            server.locked = true;
            server.provider = sealed.provider.clone();
        }
        return Ok(import);
    }
    prepare(source, group)
}

pub fn prepare(source: &str, group: &str) -> Result<Import, String> {
    let source = source.trim();
    let mut group = group.trim().to_owned();
    if group.len() > 128 {
        return Err("Group names must be under 128 characters.".into());
    }
    let mut url = None;
    let mut usage = None;
    let mut content = String::new();
    let text = if (source.starts_with("https://") || source.starts_with("http://"))
        && !source.lines().any(profile::is_http_proxy)
    {
        let address = url::Url::parse(source).map_err(|_| "Invalid subscription URL.")?;
        if address.scheme() != "https" {
            return Err("Use an HTTPS subscription URL.".into());
        }
        if group.is_empty() {
            group = address.host_str().ok_or("Missing hostname.")?.to_owned();
        }
        let response = reqwest::blocking::Client::builder()
            .https_only(true)
            .user_agent(concat!("KadooBerry/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|_| "TLS unavailable.")?
            .get(address)
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Subscription download failed. Check URL and connectivity.")?;
        usage = response
            .headers()
            .get("subscription-userinfo")
            .and_then(|value| value.to_str().ok())
            .and_then(Usage::parse);
        response
            .take(4_000_001)
            .read_to_string(&mut content)
            .map_err(|_| "Could not read the subscription.")?;
        if content.len() > 4_000_000 {
            return Err("Subscription exceeds 4 MB.".into());
        }
        url = Some(source.to_owned());
        content.as_str()
    } else {
        source
    };
    Ok(Import {
        group,
        url,
        servers: profile::parse(text)?,
        usage,
        locked: false,
        provider: String::new(),
    })
}

impl Import {
    pub fn apply(self, target: &mut Profile) -> Result<usize, String> {
        let mut old = std::collections::HashMap::new();
        let mut before = Vec::new();
        let existing_locked_provider = target.locked_subscriptions.get(&self.group).cloned();
        let is_locked = self.locked || existing_locked_provider.is_some();
        let provider = if !self.provider.is_empty() {
            self.provider.clone()
        } else {
            existing_locked_provider.unwrap_or_default()
        };
        if let Some(url) = self.url {
            if target
                .subscriptions
                .get(&self.group)
                .is_some_and(|s| s != &url)
                || (!target.subscriptions.contains_key(&self.group)
                    && target.servers.iter().any(|s| s.group == self.group))
            {
                return Err("Use a different group name for this subscription.".into());
            }
            target.subscriptions.insert(self.group.clone(), url);
            if is_locked {
                target
                    .locked_subscriptions
                    .insert(self.group.clone(), provider.clone());
            }
            target
                .subscription_fetched_at
                .insert(self.group.clone(), crate::features::now_ms());
            match self.usage {
                Some(usage) => target.usage.insert(self.group.clone(), usage),
                None => target.usage.remove(&self.group),
            };
            target.servers.retain(|s| {
                if s.group != self.group {
                    return true;
                }
                before.push(s.clone());
                old.insert(
                    s.outbound.to_string(),
                    (s.id.clone(), s.favorite, s.notes.clone(), s.tags.clone()),
                );
                false
            });
        } else if target.subscriptions.contains_key(&self.group) {
            return Err("This group belongs to a subscription.".into());
        }
        let mut seen: HashSet<_> = target
            .servers
            .iter()
            .filter(|s| s.group == self.group)
            .map(|s| s.outbound.to_string())
            .collect();
        let mut added = 0;
        for mut server in self.servers {
            if is_locked {
                server.locked = true;
                server.provider = provider.clone();
            }
            let key = server.outbound.to_string();
            if !seen.insert(key.clone()) {
                continue;
            }
            if let Some((id, favorite, notes, tags)) = old.remove(&key) {
                server.id = id;
                server.favorite = favorite;
                server.notes = notes;
                server.tags = tags;
            }
            server.group = self.group.clone();
            target.servers.push(server);
            added += 1;
        }
        if target.current().is_err() {
            target.selected = target.servers.first().map(|s| s.id.clone());
        }
        record(target, &self.group, before, false);
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_counts_changes_and_can_undo_a_restore() {
        let mut profile = Profile::default();
        let group = "Sample";
        profile
            .subscriptions
            .insert(group.into(), "https://example.invalid/".into());
        let make = |link: &str| {
            let mut server = profile::parse(link).unwrap().remove(0);
            server.group = group.into();
            server
        };
        let old = make("socks5://example.invalid:1080#First");
        let mut renamed = old.clone();
        renamed.name = "Renamed".into();
        let extra = make("socks5://other.invalid:1080#Second");
        profile.servers = vec![renamed.clone(), extra.clone()];
        record(&mut profile, group, vec![old.clone()], false);
        let snapshot = &profile.subscription_history[group][0];
        assert_eq!(
            (snapshot.added, snapshot.removed, snapshot.changed),
            (1, 0, 1)
        );
        let id = snapshot.id.clone();
        restore(&mut profile, group, &id).unwrap();
        assert_eq!(profile.servers.len(), 1);
        assert_eq!(profile.servers[0].name, old.name);
        let undo = profile.subscription_history[group][0].id.clone();
        restore(&mut profile, group, &undo).unwrap();
        assert_eq!(profile.servers.len(), 2);
        assert_eq!(profile.servers[0].name, renamed.name);
        record(
            &mut profile,
            group,
            vec![renamed.clone(), extra.clone()],
            false,
        );
        assert_eq!(profile.subscription_history[group].len(), 3);
        for _ in 0..8 {
            record(&mut profile, group, vec![old.clone()], false);
        }
        assert_eq!(profile.subscription_history[group].len(), HISTORY_LIMIT);
    }

    #[test]
    fn reads_provider_usage() {
        let usage = Usage::parse("upload=10; download=20;total=100; expire=1798761600").unwrap();
        assert_eq!(
            usage,
            Usage {
                used_bytes: 30,
                total_bytes: 100,
                expires_at_ms: 1_798_761_600_000
            }
        );
        // Decimals, milliseconds, empty and negative values all occur in the wild.
        let odd = Usage::parse("upload=1.5;download=1e3;total=-1;expire=1798761600000").unwrap();
        assert_eq!((odd.used_bytes, odd.total_bytes), (1001, 0));
        assert_eq!(odd.expires_at_ms, 1_798_761_600_000);
        assert_eq!(Usage::parse("upload=0;expire=").unwrap(), Usage::default());
        assert!(Usage::parse("").is_none());
        assert!(Usage::parse("hello; expire=").is_none());
    }

    #[test]
    fn offers_only_configuration_links() {
        for link in [
            "vless://id@example.com:443#a",
            " VMESS://abc ",
            "note\ntrojan://p@example.com:443",
            "socks5://192.0.2.1:1080",
            "http://user:pass@192.0.2.1:8080",
            "https://panel.example.com/sub/abc",
            "https://sub.example.com/x?token=1",
            "https://example.com/api/v1/client/subscribe?token=1",
        ] {
            assert!(is_config_link(link), "{link}");
        }
        for other in [
            "",
            "hello",
            "https://example.com/news",
            "http://localhost:3000",
            "http://example.com/sub/abc",
            "see https://example.com/sub/abc",
            "my password",
        ] {
            assert!(!is_config_link(other), "{other}");
        }
    }

    #[test]
    fn refresh_deadlines_survive_restart_and_respect_disabled_mode() {
        let mut profile = Profile::default();
        let now = 1_800_000_000_000;
        assert!(!refresh_due(&profile, "feed", now));
        profile.preferences.sub_auto_refresh_hours = 6;
        profile.subscription_fetched_at.insert("feed".into(), now);
        let mut saved: Profile =
            serde_json::from_value(serde_json::to_value(profile).unwrap()).unwrap();
        assert!(refresh_due(&saved, "other", now));
        assert!(!refresh_due(&saved, "feed", now + 21_599_999));
        assert!(refresh_due(&saved, "feed", now + 21_600_000));
        saved.preferences.ultra_low_usage = true;
        assert!(!refresh_due(&saved, "feed", now + 21_600_001));
    }

    #[test]
    fn keeps_usage_with_its_subscription() {
        let link = "socks5://192.0.2.1:1080#one";
        let import = |usage| Import {
            group: "feed".into(),
            url: Some("https://example.com/sub/a".into()),
            servers: profile::parse(link).unwrap(),
            usage,
            locked: false,
            provider: String::new(),
        };
        let mut target = Profile::default();
        assert!(!already_imported(link, &target));
        let usage = Usage {
            used_bytes: 1,
            total_bytes: 2,
            expires_at_ms: 3,
        };
        import(Some(usage)).apply(&mut target).unwrap();
        assert_eq!(target.usage["feed"], usage);
        assert!(already_imported(link, &target));
        assert!(already_imported("https://example.com/sub/a", &target));
        // A provider that stops reporting must not leave stale numbers behind.
        import(None).apply(&mut target).unwrap();
        assert!(target.usage.is_empty());
    }
}
