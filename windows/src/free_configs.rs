//! Low-bandwidth Free Config finder with a lightweight local dead-host database.
//! Only runs on explicit user action (never in the background on startup).

use crate::{
    engine,
    profile::{self, Preferences, Server},
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DEAD_DB_FILE: &str = "free_dead.bin.gz";
const DEAD_MAGIC: &[u8; 4] = b"KBD1";
const DEAD_TTL_MINS: u32 = 7 * 24 * 60;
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

fn now_mins() -> u32 {
    (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        / 60) as u32
}

fn db_path(folder: &Path) -> PathBuf {
    folder.join(DEAD_DB_FILE)
}

fn host_hash(host: &str, port: u16) -> u64 {
    let mut h = Sha256::new();
    h.update(host.trim().to_ascii_lowercase().as_bytes());
    h.update(b":");
    h.update(port.to_be_bytes());
    let digest = h.finalize();
    u64::from_be_bytes(digest[..8].try_into().unwrap())
}

pub fn load_dead_db(folder: &Path) -> HashMap<u64, u32> {
    let Ok(raw) = fs::read(db_path(folder)) else {
        return HashMap::new();
    };
    let mut dec = GzDecoder::new(&raw[..]);
    let mut data = Vec::new();
    if dec.read_to_end(&mut data).is_err() || data.len() < 4 || &data[..4] != DEAD_MAGIC {
        return HashMap::new();
    }
    let cutoff = now_mins().saturating_sub(DEAD_TTL_MINS);
    let mut map = HashMap::new();
    for chunk in data[4..].chunks_exact(12) {
        let key = u64::from_be_bytes(chunk[0..8].try_into().unwrap());
        let ts = u32::from_be_bytes(chunk[8..12].try_into().unwrap());
        if ts >= cutoff {
            map.insert(key, ts);
        }
    }
    map
}

pub fn save_dead_db(folder: &Path, map: &HashMap<u64, u32>) {
    let cutoff = now_mins().saturating_sub(DEAD_TTL_MINS);
    let mut entries: Vec<(u64, u32)> = map
        .iter()
        .filter(|(_, &ts)| ts >= cutoff)
        .map(|(&k, &ts)| (k, ts))
        .collect();
    if entries.len() > DEAD_MAX_ENTRIES {
        entries.sort_by(|a, b| b.1.cmp(&a.1));
        entries.truncate(DEAD_MAX_ENTRIES);
    }
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    if enc.write_all(DEAD_MAGIC).is_err() {
        return;
    }
    for (key, ts) in entries {
        if enc.write_all(&key.to_be_bytes()).is_err() || enc.write_all(&ts.to_be_bytes()).is_err() {
            return;
        }
    }
    if let Ok(compressed) = enc.finish() {
        let _ = fs::create_dir_all(folder);
        let _ = fs::write(db_path(folder), compressed);
    }
}

pub fn dead_count(folder: &Path) -> usize {
    load_dead_db(folder).len()
}

pub fn clear_dead_db(folder: &Path) -> usize {
    let _ = fs::remove_file(db_path(folder));
    let _ = fs::remove_file(folder.join("free_dead_hosts.json"));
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
            let key = host_hash(&srv.host, srv.port);
            if !seen.insert(key) {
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
    let newly_dead_keys = Arc::new(Mutex::new(Vec::<u64>::new()));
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

            let key = host_hash(&srv.host, srv.port);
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

    let now = now_mins();
    let new_dead = newly_dead_keys.lock().unwrap();
    let newly_dead = new_dead.len();
    for &key in new_dead.iter() {
        dead.insert(key, now);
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
        let live_key = host_hash("dead.example", 443);
        let old_key = host_hash("old.example", 443);
        map.insert(live_key, now_mins());
        map.insert(old_key, 1); // expired
        save_dead_db(&dir, &map);

        let loaded = load_dead_db(&dir);
        assert_eq!(loaded.len(), 1);
        assert!(loaded.contains_key(&live_key));
        assert!(!loaded.contains_key(&old_key));

        assert_eq!(clear_dead_db(&dir), 0);
        assert_eq!(dead_count(&dir), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
