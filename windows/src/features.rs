use crate::profile::{Preferences, Profile, Rules, Server, AD_BLOCK_DOMAINS};
use base64::{engine::general_purpose::STANDARD, Engine};
use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[cfg(target_os = "windows")]
use std::ptr;
use std::{
    collections::{BTreeMap, VecDeque},
    net::IpAddr,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;
#[cfg(target_os = "windows")]
use windows_sys::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptDecrypt, BCryptDeriveKeyPBKDF2, BCryptDestroyKey,
    BCryptEncrypt, BCryptGenRandom, BCryptGenerateSymmetricKey, BCryptOpenAlgorithmProvider,
    BCryptSetProperty, BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE_HMAC_FLAG,
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
    BCRYPT_CHAINING_MODE, BCRYPT_CHAIN_MODE_GCM, BCRYPT_SHA256_ALGORITHM,
    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

// ── 1. Connection Profiles ──────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub kind: String, // "gaming" | "browsing" | "downloading" | "low-data" | "custom"
    #[serde(default)]
    pub server_id: Option<String>,
    pub tun: bool,
    pub ultra_low_usage: bool,
    pub block_ads: bool,
    pub block_quic: bool,
    pub ipv6: bool,
    pub dns: String,
    pub timer: u16,
    pub rules: Rules,
}

impl ConnectionProfile {
    pub fn from_current(name: String, kind: String, profile: &Profile) -> Self {
        let p = &profile.preferences;
        Self {
            id: Uuid::new_v4().to_string(),
            name,
            kind,
            server_id: profile.selected.clone(),
            tun: p.tun,
            ultra_low_usage: p.ultra_low_usage,
            block_ads: p.rules.block_ads,
            block_quic: p.block_quic,
            ipv6: p.ipv6,
            dns: p.dns.clone(),
            timer: p.timer,
            rules: p.rules.clone(),
        }
    }

    pub fn builtin_presets() -> Vec<Self> {
        let mut gaming_rules = Rules::default();
        gaming_rules.block_ads = false;
        let mut browsing_rules = Rules::default();
        browsing_rules.block_ads = true;
        let mut download_rules = Rules::default();
        download_rules.block_ads = false;
        let mut low_rules = Rules::default();
        low_rules.block_ads = true;
        vec![
            Self {
                id: "preset-gaming".into(),
                name: "Gaming".into(),
                kind: "gaming".into(),
                server_id: None,
                tun: true,
                ultra_low_usage: false,
                block_ads: false,
                block_quic: false,
                ipv6: false,
                dns: "1.1.1.1".into(),
                timer: 0,
                rules: gaming_rules,
            },
            Self {
                id: "preset-browsing".into(),
                name: "Browsing".into(),
                kind: "browsing".into(),
                server_id: None,
                tun: true,
                ultra_low_usage: false,
                block_ads: true,
                block_quic: true,
                ipv6: true,
                dns: "1.1.1.1".into(),
                timer: 0,
                rules: browsing_rules,
            },
            Self {
                id: "preset-downloading".into(),
                name: "Downloading".into(),
                kind: "downloading".into(),
                server_id: None,
                tun: false,
                ultra_low_usage: false,
                block_ads: false,
                block_quic: false,
                ipv6: true,
                dns: "1.1.1.1".into(),
                timer: 0,
                rules: download_rules,
            },
            Self {
                id: "preset-low-data".into(),
                name: "Low-data".into(),
                kind: "low-data".into(),
                server_id: None,
                tun: true,
                ultra_low_usage: true,
                block_ads: true,
                block_quic: true,
                ipv6: false,
                dns: "1.1.1.1".into(),
                timer: 0,
                rules: low_rules,
            },
        ]
    }
}

// ── 2. Smart Data Budgets ───────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DataBudget {
    pub server_id: String,
    pub limit_bytes: u64,
    pub used_bytes: u64,
    pub enabled: bool,
    pub warned80: bool,
    pub reached100: bool,
}

impl DataBudget {
    pub fn percent(&self) -> f64 {
        if self.limit_bytes == 0 {
            0.0
        } else {
            ((self.used_bytes as f64 / self.limit_bytes as f64) * 100.0).min(100.0)
        }
    }
}

pub enum BudgetEvent {
    None,
    Warn80,
    Limit100,
}

impl DataBudget {
    pub fn record_delta(&mut self, delta_bytes: u64) -> BudgetEvent {
        if !self.enabled || self.limit_bytes == 0 || delta_bytes == 0 {
            return BudgetEvent::None;
        }
        self.used_bytes = self.used_bytes.saturating_add(delta_bytes);
        if self.used_bytes >= self.limit_bytes && !self.reached100 {
            self.reached100 = true;
            self.warned80 = true;
            return BudgetEvent::Limit100;
        }
        let thresh80 = (self.limit_bytes as f64 * 0.8) as u64;
        if self.used_bytes >= thresh80 && !self.warned80 {
            self.warned80 = true;
            return BudgetEvent::Warn80;
        }
        BudgetEvent::None
    }
}

// ── 3. Interactive Traffic Graphs ───────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficPoint {
    pub ts_ms: u64,
    pub up_bps: u64,
    pub down_bps: u64,
    pub up_bytes: u64,
    pub down_bytes: u64,
}

#[derive(Default)]
pub struct TrafficHistory {
    points: VecDeque<TrafficPoint>,
}

impl TrafficHistory {
    pub fn push(&mut self, point: TrafficPoint) {
        if self.points.len() >= 3600 {
            self.points.pop_front();
        }
        self.points.push_back(point);
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn query(&self, range: &str, ultra_low: bool) -> Value {
        if ultra_low {
            return json!({
                "range": range,
                "enabled": false,
                "ultraLowUsage": true,
                "points": [],
                "peakUpBps": 0,
                "peakDownBps": 0,
                "totalUpBytes": 0,
                "totalDownBytes": 0,
            });
        }
        let now = now_ms();
        let cutoff = match range {
            "1m" => now.saturating_sub(60_000),
            "5m" => now.saturating_sub(300_000),
            _ => 0,
        };
        let filtered: Vec<&TrafficPoint> =
            self.points.iter().filter(|p| p.ts_ms >= cutoff).collect();
        let peak_up = filtered.iter().map(|p| p.up_bps).max().unwrap_or(0);
        let peak_down = filtered.iter().map(|p| p.down_bps).max().unwrap_or(0);
        let (total_up, total_down) = filtered
            .last()
            .map(|p| (p.up_bytes, p.down_bytes))
            .unwrap_or((0, 0));
        json!({
            "range": range,
            "enabled": true,
            "ultraLowUsage": false,
            "points": filtered,
            "peakUpBps": peak_up,
            "peakDownBps": peak_down,
            "totalUpBytes": total_up,
            "totalDownBytes": total_down,
        })
    }
}

// ── 4. Route Simulator ──────────────────────────────────────────────────────

fn domain_matches(host: &str, rule: &str) -> bool {
    host == rule
        || (host.len() > rule.len()
            && host.ends_with(rule)
            && host.as_bytes()[host.len() - rule.len() - 1] == b'.')
}

fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified()
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

pub fn simulate_route(raw_target: &str, prefs: &Preferences) -> Result<Value, String> {
    let target = raw_target.trim().to_ascii_lowercase();
    if target.is_empty() {
        return Err("Enter an IP address or domain name.".into());
    }
    let cleaned = target
        .strip_prefix("https://")
        .or_else(|| target.strip_prefix("http://"))
        .unwrap_or(&target)
        .split('/')
        .next()
        .unwrap_or(&target)
        .trim_end_matches('.');
    let rules = &prefs.rules;

    if let Ok(ip) = cleaned.parse::<IpAddr>() {
        if is_private_ip(ip) {
            return Ok(json!({
                "target": cleaned,
                "targetType": "ip",
                "action": "direct",
                "matchedRule": "geoip:private",
                "reason": "Private or local network address connects directly.",
            }));
        }
        if rules.ip_enabled {
            for net_str in &rules.networks {
                if let Ok(net) = net_str.parse::<IpNet>() {
                    if net.contains(&ip) {
                        return Ok(json!({
                            "target": cleaned,
                            "targetType": "ip",
                            "action": "direct",
                            "matchedRule": net_str,
                            "reason": format!("Matches custom direct IP range {net_str}."),
                        }));
                    }
                }
            }
        }
        if !prefs.ipv6 && ip.is_ipv6() {
            return Ok(json!({
                "target": cleaned,
                "targetType": "ip",
                "action": "block",
                "matchedRule": "::/0",
                "reason": "IPv6 is disabled in network settings.",
            }));
        }
        return Ok(json!({
            "target": cleaned,
            "targetType": "ip",
            "action": "proxy",
            "matchedRule": "default",
            "reason": if rules.ip_enabled && !rules.countries.is_empty() {
                "No custom IP range matched; routes via VPN unless resolved to a bypassed country in geoip.dat."
            } else {
                "No bypass or block rule matched; routes through the VPN tunnel."
            },
        }));
    }

    if rules.domains_enabled {
        if rules.block_ads {
            if let Some(ad) = AD_BLOCK_DOMAINS.iter().find(|d| domain_matches(cleaned, d)) {
                return Ok(json!({
                    "target": cleaned,
                    "targetType": "domain",
                    "action": "block",
                    "matchedRule": format!("adblock:{ad}"),
                    "reason": format!("Blocked by Ad & Tracker Blocking ({ad})."),
                }));
            }
        }
        if let Some(blocked) = rules.blocked.iter().find(|d| domain_matches(cleaned, d)) {
            return Ok(json!({
                "target": cleaned,
                "targetType": "domain",
                "action": "block",
                "matchedRule": format!("domain:{blocked}"),
                "reason": format!("Matches blocked domain rule '{blocked}'."),
            }));
        }
        if let Some(direct) = rules.direct.iter().find(|d| domain_matches(cleaned, d)) {
            return Ok(json!({
                "target": cleaned,
                "targetType": "domain",
                "action": "direct",
                "matchedRule": format!("domain:{direct}"),
                "reason": format!("Matches direct domain rule '{direct}'."),
            }));
        }
    }

    Ok(json!({
        "target": cleaned,
        "targetType": "domain",
        "action": "proxy",
        "matchedRule": "default",
        "reason": "No domain bypass or block rule matched; routes through the VPN tunnel.",
    }))
}

// ── 6. Connection Timeline ──────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEvent {
    pub id: String,
    pub ts_ms: u64,
    pub kind: String,
    pub server_id: Option<String>,
    pub server_name: String,
    pub detail: String,
}

#[derive(Default)]
pub struct Timeline {
    events: VecDeque<TimelineEvent>,
}

impl Timeline {
    pub fn record(&mut self, kind: &str, server_id: Option<&str>, server_name: &str, detail: &str) {
        if self.events.len() >= 200 {
            self.events.pop_front();
        }
        self.events.push_back(TimelineEvent {
            id: Uuid::new_v4().to_string(),
            ts_ms: now_ms(),
            kind: kind.to_owned(),
            server_id: server_id.map(str::to_owned),
            server_name: server_name.to_owned(),
            detail: detail.to_owned(),
        });
    }

    pub fn list(&self, limit: usize) -> Vec<TimelineEvent> {
        self.events.iter().rev().take(limit).cloned().collect()
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }
}

// ── 8. Server Health Dashboard ──────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthSample {
    pub ts_ms: u64,
    pub ms: Option<u64>,
    pub ok: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerHealth {
    pub samples: VecDeque<HealthSample>,
    pub attempts: u32,
    pub successes: u32,
}

impl ServerHealth {
    pub fn record_ping(&mut self, ms: Option<u64>) {
        if self.samples.len() >= 30 {
            self.samples.pop_front();
        }
        self.samples.push_back(HealthSample {
            ts_ms: now_ms(),
            ms,
            ok: ms.is_some(),
        });
    }

    pub fn record_connect(&mut self, ok: bool) {
        self.attempts = self.attempts.saturating_add(1);
        if ok {
            self.successes = self.successes.saturating_add(1);
        }
    }

    pub fn summary(&self, server_id: &str, server_name: &str) -> Value {
        let latencies: Vec<u64> = self.samples.iter().filter_map(|s| s.ms).collect();
        let avg_ms = if latencies.is_empty() {
            None
        } else {
            Some(latencies.iter().sum::<u64>() / latencies.len() as u64)
        };
        let min_ms = latencies.iter().copied().min();
        let max_ms = latencies.iter().copied().max();
        let jitter_ms = if latencies.len() >= 2 {
            let diffs: u64 = latencies.windows(2).map(|w| w[0].abs_diff(w[1])).sum();
            Some(diffs / (latencies.len() as u64 - 1))
        } else {
            None
        };
        let success_rate = if self.attempts > 0 {
            ((self.successes as f64 / self.attempts as f64) * 100.0).round() as u32
        } else if !self.samples.is_empty() {
            let ok_count = self.samples.iter().filter(|s| s.ok).count();
            ((ok_count as f64 / self.samples.len() as f64) * 100.0).round() as u32
        } else {
            100
        };
        let latency_penalty = avg_ms.map(|m| (m / 20).min(40) as u32).unwrap_or(0);
        let jitter_penalty = jitter_ms.map(|j| (j / 10).min(20) as u32).unwrap_or(0);
        let reliability_score = success_rate
            .saturating_sub(latency_penalty / 2)
            .saturating_sub(jitter_penalty / 2)
            .min(100);
        json!({
            "serverId": server_id,
            "serverName": server_name,
            "samples": self.samples,
            "avgMs": avg_ms,
            "minMs": min_ms,
            "maxMs": max_ms,
            "jitterMs": jitter_ms,
            "attempts": self.attempts,
            "successes": self.successes,
            "successRate": success_rate,
            "reliabilityScore": reliability_score,
        })
    }
}

// ── 9. Encrypted Portable Backups (PBKDF2-HMAC-SHA256 + AES-256-GCM) ────────

const BACKUP_ITERATIONS: u64 = 100_000;

#[cfg(target_os = "windows")]
pub(crate) fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; len];
    let status = unsafe {
        BCryptGenRandom(
            ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err("Random number generation failed.".into());
    }
    Ok(buf)
}

#[cfg(target_os = "windows")]
pub(crate) fn derive_key(password: &str, salt: &[u8], iterations: u64) -> Result<[u8; 32], String> {
    let mut alg = ptr::null_mut();
    let status = unsafe {
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            ptr::null(),
            BCRYPT_ALG_HANDLE_HMAC_FLAG,
        )
    };
    if status != 0 {
        return Err("SHA-256 provider unavailable.".into());
    }
    let mut key = [0u8; 32];
    let res = unsafe {
        BCryptDeriveKeyPBKDF2(
            alg,
            password.as_ptr() as *mut u8,
            password.len() as u32,
            salt.as_ptr() as *mut u8,
            salt.len() as u32,
            iterations,
            key.as_mut_ptr(),
            key.len() as u32,
            0,
        )
    };
    unsafe { BCryptCloseAlgorithmProvider(alg, 0) };
    if res != 0 {
        return Err("Key derivation failed.".into());
    }
    Ok(key)
}

#[cfg(target_os = "windows")]
pub(crate) fn aes_gcm_crypt(
    encrypt: bool,
    key: &[u8; 32],
    nonce: &[u8],
    input: &[u8],
    tag: &mut [u8; 16],
) -> Result<Vec<u8>, String> {
    let mut alg = ptr::null_mut();
    if unsafe { BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, ptr::null(), 0) } != 0 {
        return Err("AES provider unavailable.".into());
    }
    let gcm_mode = BCRYPT_CHAIN_MODE_GCM;
    let mode_len = unsafe {
        let mut n = 0usize;
        while *gcm_mode.add(n) != 0 {
            n += 1;
        }
        (n + 1) * 2
    };
    let set_status = unsafe {
        BCryptSetProperty(
            alg,
            BCRYPT_CHAINING_MODE,
            gcm_mode as *const u8,
            mode_len as u32,
            0,
        )
    };
    if set_status != 0 {
        unsafe { BCryptCloseAlgorithmProvider(alg, 0) };
        return Err("AES-GCM mode unavailable.".into());
    }
    let mut key_handle = ptr::null_mut();
    let key_status = unsafe {
        BCryptGenerateSymmetricKey(
            alg,
            &mut key_handle,
            ptr::null_mut(),
            0,
            key.as_ptr(),
            key.len() as u32,
            0,
        )
    };
    if key_status != 0 {
        unsafe { BCryptCloseAlgorithmProvider(alg, 0) };
        return Err("Symmetric key init failed.".into());
    }
    let mut auth: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO = unsafe { std::mem::zeroed() };
    auth.cbSize = std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32;
    auth.dwInfoVersion = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION;
    auth.pbNonce = nonce.as_ptr() as *mut u8;
    auth.cbNonce = nonce.len() as u32;
    auth.pbTag = tag.as_mut_ptr();
    auth.cbTag = tag.len() as u32;

    let mut output = vec![0u8; input.len()];
    let mut written = 0u32;
    let crypt_status = unsafe {
        if encrypt {
            BCryptEncrypt(
                key_handle,
                input.as_ptr(),
                input.len() as u32,
                (&mut auth as *mut BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast(),
                ptr::null_mut(),
                0,
                output.as_mut_ptr(),
                output.len() as u32,
                &mut written,
                0,
            )
        } else {
            BCryptDecrypt(
                key_handle,
                input.as_ptr(),
                input.len() as u32,
                (&mut auth as *mut BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast(),
                ptr::null_mut(),
                0,
                output.as_mut_ptr(),
                output.len() as u32,
                &mut written,
                0,
            )
        }
    };
    unsafe {
        BCryptDestroyKey(key_handle);
        BCryptCloseAlgorithmProvider(alg, 0);
    }
    if crypt_status != 0 {
        return Err(if encrypt {
            "Backup encryption failed.".into()
        } else {
            "Wrong password or corrupted backup.".into()
        });
    }
    output.truncate(written as usize);
    Ok(output)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; len];
    getrandom::getrandom(&mut buf).map_err(|_| "Random number generation failed.")?;
    Ok(buf)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn derive_key(password: &str, salt: &[u8], iterations: u64) -> Result<[u8; 32], String> {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt, iterations as u32, &mut key);
    Ok(key)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn aes_gcm_crypt(
    encrypt: bool,
    key: &[u8; 32],
    nonce: &[u8],
    input: &[u8],
    tag: &mut [u8; 16],
) -> Result<Vec<u8>, String> {
    use aes_gcm::{
        aead::{AeadInPlace, KeyInit},
        Aes256Gcm, Nonce, Tag,
    };
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "AES init failed.")?;
    let mut buf = input.to_vec();
    if encrypt {
        let out_tag = cipher
            .encrypt_in_place_detached(Nonce::from_slice(nonce), b"", &mut buf)
            .map_err(|_| "Backup encryption failed.")?;
        tag.copy_from_slice(out_tag.as_slice());
        Ok(buf)
    } else {
        cipher
            .decrypt_in_place_detached(
                Nonce::from_slice(nonce),
                b"",
                &mut buf,
                Tag::from_slice(tag),
            )
            .map_err(|_| "Wrong password or corrupted backup.")?;
        Ok(buf)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
    pub version: u32,
    pub exported_at_ms: u64,
    #[serde(default)]
    pub selected: Option<String>,
    pub subscriptions: BTreeMap<String, String>,
    pub servers: Vec<Server>,
    pub preferences: Preferences,
    #[serde(default)]
    pub profiles: Vec<ConnectionProfile>,
    #[serde(default)]
    pub budgets: BTreeMap<String, DataBudget>,
}

pub fn export_backup(password: &str, profile: &Profile) -> Result<String, String> {
    if password.chars().count() < 4 {
        return Err("Use a backup password of at least 4 characters.".into());
    }
    let payload = BackupPayload {
        version: 1,
        exported_at_ms: now_ms(),
        selected: profile
            .selected
            .as_ref()
            .filter(|id| profile.servers.iter().any(|s| &s.id == *id && !s.locked))
            .cloned(),
        subscriptions: profile
            .subscriptions
            .iter()
            .filter(|(k, _)| !profile.locked_subscriptions.contains_key(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        servers: profile
            .servers
            .iter()
            .filter(|s| !s.locked)
            .cloned()
            .collect(),
        preferences: profile.preferences.clone(),
        profiles: profile.profiles.clone(),
        budgets: profile.budgets.clone(),
    };
    let plain = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let salt = random_bytes(16)?;
    let nonce = random_bytes(12)?;
    let key = derive_key(password, &salt, BACKUP_ITERATIONS)?;
    let mut tag = [0u8; 16];
    let mut ciphertext = aes_gcm_crypt(true, &key, &nonce, &plain, &mut tag)?;
    // Append 16-byte GCM tag to match Java/Android AES/GCM/NoPadding format!
    ciphertext.extend_from_slice(&tag);
    serde_json::to_string_pretty(&json!({
        "format": "kasrang-backup",
        "version": 1,
        "iterations": BACKUP_ITERATIONS,
        "salt": STANDARD.encode(&salt),
        "nonce": STANDARD.encode(&nonce),
        "ciphertext": STANDARD.encode(&ciphertext),
    }))
    .map_err(|e| e.to_string())
}

pub fn import_backup(password: &str, envelope_json: &str) -> Result<BackupPayload, String> {
    let env: Value =
        serde_json::from_str(envelope_json).map_err(|_| "Invalid backup file format.")?;
    if env["format"].as_str() != Some("kasrang-backup") || env["version"].as_u64() != Some(1) {
        return Err("Unsupported backup format.".into());
    }
    let iterations = env["iterations"].as_u64().unwrap_or(BACKUP_ITERATIONS);
    if !(10_000..=1_000_000).contains(&iterations) {
        return Err("Invalid backup parameters.".into());
    }
    let salt = STANDARD
        .decode(env["salt"].as_str().ok_or("Missing salt.")?)
        .map_err(|_| "Invalid salt.")?;
    let nonce = STANDARD
        .decode(env["nonce"].as_str().ok_or("Missing nonce.")?)
        .map_err(|_| "Invalid nonce.")?;
    let raw = STANDARD
        .decode(env["ciphertext"].as_str().ok_or("Missing ciphertext.")?)
        .map_err(|_| "Invalid ciphertext.")?;
    if raw.len() < 16 || nonce.len() != 12 || salt.len() < 8 {
        return Err("Corrupted backup file.".into());
    }
    let (ct, tag_slice) = raw.split_at(raw.len() - 16);
    let mut tag = [0u8; 16];
    tag.copy_from_slice(tag_slice);
    let key = derive_key(password, &salt, iterations)?;
    let plain = aes_gcm_crypt(false, &key, &nonce, ct, &mut tag)?;
    let mut payload: BackupPayload =
        serde_json::from_slice(&plain).map_err(|_| "Backup data is unreadable.")?;
    if payload.version != 1 || !(1024..=65534).contains(&payload.preferences.port) {
        return Err("Invalid backup preferences.".into());
    }
    if !matches!(
        payload.preferences.theme.as_str(),
        "system" | "dark" | "light"
    ) {
        return Err("Unknown theme.".into());
    }
    if payload.preferences.dns.parse::<std::net::IpAddr>().is_err() {
        return Err("Enter a DNS server IP address.".into());
    }
    if !matches!(payload.preferences.timer, 0 | 15 | 30 | 60) {
        return Err("Invalid timer duration.".into());
    }
    if !matches!(payload.preferences.sub_auto_refresh_hours, 0 | 6 | 12 | 24) {
        return Err("Invalid subscription refresh interval.".into());
    }
    if !url::Url::parse(&payload.preferences.ping_url)
        .is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
    {
        return Err("Use an HTTPS test URL.".into());
    }
    payload.preferences.rules.validate()?;
    crate::dns::clean(&mut payload.preferences.dns_servers);
    for p in &mut payload.profiles {
        p.rules.validate()?;
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_android_fixture() {
        let Ok(path) = std::env::var("KASRANG_ANDROID_FIXTURE") else {
            return;
        };
        let path = std::path::Path::new(&path);
        let payload = import_backup("pass1234", &std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(payload.selected.as_deref(), Some("srv-1"));
        assert_eq!(payload.budgets["srv-1"].used_bytes, 105 * 1024 * 1024);
        assert!(payload.profiles[0].rules.countries.contains("DE"));
        let mut p = Profile {
            selected: payload.selected,
            servers: payload.servers,
            preferences: payload.preferences,
            subscriptions: payload.subscriptions,
            budgets: payload.budgets,
            profiles: payload.profiles,
            ..Default::default()
        };
        p.profiles[0].name = "Windows round trip".into();
        std::fs::write(
            path.with_file_name("windows.json"),
            export_backup("pass1234", &p).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn backup_roundtrip_and_wrong_password() {
        let mut p = Profile::default();
        p.preferences.dns = "9.9.9.9".into();
        p.preferences.dns_servers.truncate(1);
        p.preferences.dns_servers[0].name = "Mine".into();
        let exported = export_backup("secret123", &p).unwrap();
        let restored = import_backup("secret123", &exported).unwrap();
        assert_eq!(restored.preferences.dns, "9.9.9.9");
        assert_eq!(restored.preferences.dns_servers, p.preferences.dns_servers);
        assert!(import_backup("wrongpass", &exported).is_err());
    }

    #[test]
    fn route_simulator_and_data_budget_work() {
        let mut prefs = Preferences::default();
        prefs.rules.block_ads = true;
        prefs.rules.direct.insert("example.org".into());
        prefs.rules.networks.insert("198.51.100.0/24".into());
        assert_eq!(
            simulate_route("doubleclick.net", &prefs).unwrap()["action"],
            "block"
        );
        assert_eq!(
            simulate_route("sub.example.org", &prefs).unwrap()["action"],
            "direct"
        );
        assert_eq!(
            simulate_route("198.51.100.5", &prefs).unwrap()["action"],
            "direct"
        );
        assert_eq!(
            simulate_route("192.168.1.1", &prefs).unwrap()["action"],
            "direct"
        );
        assert_eq!(
            simulate_route("8.8.8.8", &prefs).unwrap()["action"],
            "proxy"
        );

        let mut b = DataBudget {
            server_id: "s1".into(),
            limit_bytes: 100,
            used_bytes: 0,
            enabled: true,
            warned80: false,
            reached100: false,
        };
        assert!(matches!(b.record_delta(50), BudgetEvent::None));
        assert!(matches!(b.record_delta(35), BudgetEvent::Warn80));
        assert!(matches!(b.record_delta(20), BudgetEvent::Limit100));
    }
}
