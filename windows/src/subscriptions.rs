use crate::profile::{self, Profile, Server};
use std::{collections::HashSet, io::Read, time::Duration};

pub struct Import {
    pub group: String,
    url: Option<String>,
    servers: Vec<Server>,
}

pub fn prepare(source: &str, group: &str) -> Result<Import, String> {
    let source = source.trim();
    let mut group = group.trim().to_owned();
    if group.len() > 128 {
        return Err("Group names must be under 128 characters.".into());
    }
    let mut url = None;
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
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Subscription download failed. Check URL and connectivity.")?;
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
    })
}

impl Import {
    pub fn apply(self, target: &mut Profile) -> Result<usize, String> {
        let mut old = std::collections::HashMap::new();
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
            target.servers.retain(|s| {
                if s.group != self.group {
                    return true;
                }
                old.insert(s.outbound.to_string(), (s.id.clone(), s.favorite));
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
            let key = server.outbound.to_string();
            if !seen.insert(key.clone()) {
                continue;
            }
            if let Some((id, favorite)) = old.remove(&key) {
                server.id = id;
                server.favorite = favorite;
            }
            server.group = self.group.clone();
            target.servers.push(server);
            added += 1;
        }
        if target.current().is_err() {
            target.selected = target.servers.first().map(|s| s.id.clone());
        }
        Ok(added)
    }
}
