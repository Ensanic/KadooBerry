//! Low-bandwidth Free Config finder with a lightweight local dead-host database.
//! Only runs on explicit user action (never in the background on startup).

use crate::{
    engine,
    profile::{self, Preferences, Server},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DEAD_DB_FILE: &str = "free_dead_hosts.json";
const DEAD_TTL_SECS: u64 = 7 * 24 * 3600;
const DEAD_MAX_ENTRIES: usize = 5_000;
const SOURCE_MAX_BYTES: u64 = 128 * 1024;
const MAX_CANDIDATES_PER_SCAN: usize = 24;
const TARGET_WORKING: usize = 12;

pub const DEFAULT_SOURCES: &[&str] = &[
    "https://raw.githubusercontent.com/barry-far/V2ray-Config/main/Sub1.txt",
    "https://raw.githubusercontent.com/Epodonios/v2ray-configs/main/Sub1.txt",
    "https://raw.githubusercontent.com/yebekhe/TVC/main/subscriptions/xray/normal/mix",
    "https://raw.githubusercontent.com/mahdibland/V2RayAggregator/master/sub/sub_merge.txt",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeServer {
    pub name: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub ping_ms: u64,
    pub link: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub working: Vec<FreeServer>,
    pub tested: usize,
    pub skipped_dead: usize,
    pub newly_dead: usize,
    pub total_dead: usize,
    pub sources_ok: usize,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn db_path(folder: &Path) -> PathBuf {
    folder.join(DEAD_DB_FILE)
}

fn host_key(host: &str, port: u16) -> String {
    format!("{}:{port}", host.trim().to_ascii_lowercase())
}

pub fn load_dead_db(folder: &Path) -> HashMap<String, u64> {
    let Ok(text) = fs::read_to_string(db_path(folder)) else {
        return HashMap::new();
    };
    let mut map: HashMap<String, u64> = serde_json::from_str(&text).unwrap_or_default();
    let cutoff = now_secs().saturating_sub(DEAD_TTL_SECS);
    map.retain(|_, &mut ts| ts >= cutoff);
    map
}

pub fn save_dead_db(folder: &Path, map: &HashMap<String, u64>) {
    let mut pruned = map.clone();
    let cutoff = now_secs().saturating_sub(DEAD_TTL_SECS);
    pruned.retain(|_, &mut ts| ts >= cutoff);
    if pruned.len() > DEAD_MAX_ENTRIES {
        let mut entries: Vec<_> = pruned.into_iter().collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1));
        entries.truncate(DEAD_MAX_ENTRIES);
        pruned = entries.into_iter().collect();
    }
    if let Ok(data) = serde_json::to_vec(&pruned) {
        let _ = fs::create_dir_all(folder);
        let _ = fs::write(db_path(folder), data);
    }
}

pub fn dead_count(folder: &Path) -> usize {
    load_dead_db(folder).len()
}

pub fn clear_dead_db(folder: &Path) -> usize {
    let _ = fs::remove_file(db_path(folder));
    0
}

fn fetch_source(client: &reqwest::blocking::Client, url: &str) -> Option<String> {
    let resp = client
        .get(url)
        .header(
            reqwest::header::RANGE,
            format!("bytes=0-{}", SOURCE_MAX_BYTES - 1),
        )
        .send()
        .ok()?;
    if !resp.status().is_success() && resp.status().as_u16() != 206 {
        return None;
    }
    let mut buf = String::new();
    let _ = resp.take(SOURCE_MAX_BYTES).read_to_string(&mut buf);
    (!buf.trim().is_empty()).then_some(buf)
}

fn tcp_reachable(host: &str, port: u16) -> bool {
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    for addr in addrs.take(2) {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(1600)).is_ok() {
            return true;
        }
    }
    false
}

/// Fetches free configs from public sources with a strict byte cap, skips known-dead
/// hosts from the local DB, probes candidates with minimal traffic, records failures
/// to the local dead-host DB, and returns only working servers sorted by ping.
pub fn scan(
    folder: &Path,
    prefs: &Preferences,
    custom_sources: Option<Vec<String>>,
) -> Result<ScanReport, String> {
    let sources: Vec<String> = match custom_sources {
        Some(list) if !list.is_empty() => list
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| s.starts_with("https://"))
            .take(8)
            .collect(),
        _ => DEFAULT_SOURCES.iter().map(|s| (*s).to_owned()).collect(),
    };
    if sources.is_empty() {
        return Err("No valid HTTPS free config sources.".into());
    }

    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .user_agent(concat!("KadooBerry/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "TLS unavailable.")?;

    let mut dead = load_dead_db(folder);
    let mut seen = HashSet::new();
    let mut candidates: Vec<Server> = Vec::new();
    let mut skipped_dead = 0usize;
    let mut sources_ok = 0usize;

    for src in &sources {
        let Some(body) = fetch_source(&client, src) else {
            continue;
        };
        sources_ok += 1;
        let Ok(parsed) = profile::parse(&body) else {
            continue;
        };
        for srv in parsed {
            let key = host_key(&srv.host, srv.port);
            if !seen.insert(key.clone()) {
                continue;
            }
            if dead.contains_key(&key) {
                skipped_dead += 1;
                continue;
            }
            candidates.push(srv);
            if candidates.len() >= MAX_CANDIDATES_PER_SCAN {
                break;
            }
        }
        if candidates.len() >= MAX_CANDIDATES_PER_SCAN {
            break;
        }
    }

    if sources_ok == 0 {
        return Err("Could not reach free config sources. Check your connection.".into());
    }

    // Parallel low-bandwidth probing (up to 4 concurrent workers).
    let work = Arc::new(Mutex::new(candidates.into_iter()));
    let working = Arc::new(Mutex::new(Vec::<FreeServer>::new()));
    let newly_dead_keys = Arc::new(Mutex::new(Vec::<String>::new()));
    let tested = Arc::new(Mutex::new(0usize));

    let mut handles = Vec::new();
    for _ in 0..4 {
        let work = Arc::clone(&work);
        let working = Arc::clone(&working);
        let newly_dead_keys = Arc::clone(&newly_dead_keys);
        let tested = Arc::clone(&tested);
        let folder = folder.to_path_buf();
        let prefs = prefs.clone();
        handles.push(std::thread::spawn(move || loop {
            if working.lock().unwrap().len() >= TARGET_WORKING {
                break;
            }
            let next = work.lock().unwrap().next();
            let Some(srv) = next else { break };
            *tested.lock().unwrap() += 1;

            let key = host_key(&srv.host, srv.port);
            if !tcp_reachable(&srv.host, srv.port) {
                newly_dead_keys.lock().unwrap().push(key);
                continue;
            }
            match engine::delay(&folder, &srv, &prefs) {
                Ok(ping_ms) => {
                    let link = srv.export_share_link();
                    let protocol = srv.outbound["protocol"]
                        .as_str()
                        .unwrap_or("proxy")
                        .to_ascii_uppercase();
                    working.lock().unwrap().push(FreeServer {
                        name: srv.name,
                        protocol,
                        host: srv.host,
                        port: srv.port,
                        ping_ms,
                        link,
                    });
                }
                Err(_) => {
                    newly_dead_keys.lock().unwrap().push(key);
                }
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }

    let now = now_secs();
    let new_dead = newly_dead_keys.lock().unwrap();
    let newly_dead = new_dead.len();
    for key in new_dead.iter() {
        dead.insert(key.clone(), now);
    }
    if newly_dead > 0 {
        save_dead_db(folder, &dead);
    }

    let mut result = working.lock().unwrap().clone();
    result.sort_by_key(|s| s.ping_ms);
    let tested_count = *tested.lock().unwrap();
    Ok(ScanReport {
        working: result,
        tested: tested_count,
        skipped_dead,
        newly_dead,
        total_dead: dead.len(),
        sources_ok,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_db_persists_prunes_and_clears() {
        let dir = std::env::temp_dir().join(format!("kb-dead-{}", uuid::Uuid::new_v4()));
        let mut map = HashMap::new();
        map.insert(host_key("dead.example", 443), now_secs());
        map.insert(host_key("old.example", 443), 1); // expired
        save_dead_db(&dir, &map);

        let loaded = load_dead_db(&dir);
        assert_eq!(loaded.len(), 1);
        assert!(loaded.contains_key("dead.example:443"));
        assert!(!loaded.contains_key("old.example:443"));

        assert_eq!(clear_dead_db(&dir), 0);
        assert_eq!(dead_count(&dir), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
