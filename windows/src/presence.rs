//! Opt-in Rich Presence. Only the allowlisted display fields below reach Discord.
use crate::{
    engine::Engine,
    features::now_ms,
    profile::{Profile, COUNTRIES},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io, sync::OnceLock, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::watch,
    time::{timeout, Instant},
};

const APP_ID: &str = "1584853684980813949";
const DOWNLOAD: &str = "https://ensanic.github.io/KadooBerry/";
const IO_TIMEOUT: Duration = Duration::from_secs(3);
const RATE_INTERVAL: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub enabled: bool,
    pub country: bool,
    pub latency: bool,
    pub mode: bool,
    pub duration: bool,
    pub traffic: bool,
    pub button: bool,
    pub hide_offline: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            country: true,
            latency: true,
            mode: true,
            duration: true,
            traffic: false,
            button: true,
            hide_offline: true,
        }
    }
}

#[derive(Deserialize)]
struct Country {
    code: String,
    name: String,
}

fn country(label: &str) -> Option<&'static Country> {
    static LIST: OnceLock<Vec<Country>> = OnceLock::new();
    let list = LIST.get_or_init(|| serde_json::from_str(COUNTRIES).unwrap_or_default());
    let name = label.trim();
    // Extract a code, never any user-supplied part of the label.
    let mut letters = name
        .chars()
        .map(|c| {
            let i = (c as u32).wrapping_sub(0x1f1e6);
            (i < 26).then(|| (b'A' + i as u8) as char)
        })
        .peekable();
    while let Some(next) = letters.next() {
        if let (Some(a), Some(Some(b))) = (next, letters.peek()) {
            let code = format!("{a}{b}");
            return list.iter().find(|c| c.code == code);
        }
    }
    if let Some(code) = name
        .strip_prefix('[')
        .and_then(|n| n.split_once(']'))
        .map(|x| x.0)
    {
        return list.iter().find(|c| c.code == code);
    }
    if let Some(code) = name.get(..2) {
        if name[2..].trim_start().starts_with(['-', '|', '·']) {
            return list.iter().find(|c| c.code == code);
        }
    }
    list.iter()
        .filter(|c| {
            name.strip_prefix(&c.name)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '))
        })
        .max_by_key(|c| c.name.len())
}

fn flag(code: &str) -> String {
    code.bytes()
        .filter(u8::is_ascii_uppercase)
        .filter_map(|x| char::from_u32(0x1f1e6 + u32::from(x - b'A')))
        .collect()
}

fn rate(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB/s", bytes as f64 / 1_048_576.)
    } else {
        format!("{} KB/s", bytes / 1024)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize)]
struct Activity {
    details: String,
    state: String,
    key: &'static str,
    start: Option<u64>,
    button: bool,
    code: Option<&'static str>,
}

impl Activity {
    fn json(&self) -> Value {
        let mut data = json!({
            "type":0, "details":self.details,
            "assets":{"large_image":"kadooberry","large_text":"KadooBerry",
                      "small_image":self.key,"small_text":self.details}
        });
        if !self.state.is_empty() {
            data["state"] = json!(self.state);
        }
        if let Some(start) = self.start {
            data["timestamps"] = json!({"start":start});
        }
        if self.button {
            data["buttons"] = json!([{"label":"Get KadooBerry","url":DOWNLOAD}]);
        }
        data
    }
}

fn activity(profile: &Profile, engine: &Engine, example: bool) -> Option<Activity> {
    let opts = &profile.discord;
    let online = example || engine.running();
    if !online && !engine.paused() && opts.hide_offline {
        return None;
    }
    let (key, title) = if online {
        ("connected", "Connected")
    } else if engine.paused() {
        ("paused", "Paused")
    } else {
        ("disconnected", "Disconnected")
    };
    let mut details = title.to_string();
    let mut parts = Vec::new();
    let mut code = None;
    let prefs = &profile.preferences;
    if online {
        if opts.country {
            let location = if example {
                country("[DE]")
            } else {
                profile.current().ok().and_then(|s| country(&s.name))
            };
            if let Some(c) = location {
                code = Some(c.code.as_str());
                details = format!("Connected to {} {}", c.name, flag(&c.code));
            }
        }
        if opts.mode {
            parts.push(if prefs.tun { "TUN mode" } else { "Local proxy" }.to_owned());
        }
        if opts.latency && !prefs.ultra_low_usage {
            let ping = if example {
                Some(42)
            } else {
                profile
                    .selected
                    .as_ref()
                    .and_then(|id| profile.health.get(id))
                    .and_then(|h| h.samples.back())
                    .filter(|p| now_ms().saturating_sub(p.ts_ms) < 600_000)
                    .and_then(|p| p.ms)
            };
            if let Some(ms) = ping {
                parts.push(format!("{ms} ms"));
            }
        }
        if opts.traffic && !prefs.ultra_low_usage {
            let (up, down) = if example {
                (163840, 2516582)
            } else {
                engine.last_bps()
            };
            parts.push(format!("↓ {}  ↑ {}", rate(down), rate(up)));
        }
    }
    let start = (online && opts.duration).then(|| {
        if example {
            now_ms() / 1000 - 5076
        } else {
            engine.started_at
        }
    });
    Some(Activity {
        details,
        state: parts.join(" · "),
        key,
        start,
        button: opts.button,
        code,
    })
}

// The worker sees a sanitized snapshot, never a profile, token, address or server name.
#[derive(Clone, PartialEq)]
struct Snapshot {
    activity: Activity,
    settings: Settings,
}

pub struct Presence {
    desired: watch::Sender<Option<Snapshot>>,
    status: watch::Receiver<&'static str>,
}

impl Presence {
    pub fn new(runtime: &tokio::runtime::Handle) -> Self {
        let (desired, rx) = watch::channel(None);
        let (tx, status) = watch::channel("Waiting for Discord");
        runtime.spawn(worker(rx, tx));
        Self { desired, status }
    }

    pub(crate) fn clear(&self) {
        self.desired.send_replace(None);
    }

    pub fn sync(&self, profile: &Profile, engine: &Engine) {
        let settings = &profile.discord;
        let value = if settings.enabled && !crate::system::private_session() {
            activity(profile, engine, false).map(|activity| Snapshot {
                activity,
                settings: settings.clone(),
            })
        } else {
            None
        };
        self.desired.send_if_modified(|previous| {
            if *previous == value {
                false
            } else {
                *previous = value;
                true
            }
        });
    }

    pub fn preview(&self, profile: &Profile, engine: &Engine) -> Value {
        let current = activity(profile, engine, false);
        let status = if !profile.discord.enabled {
            "Off"
        } else if current.is_none() {
            "Hidden while disconnected"
        } else {
            *self.status.borrow()
        };
        json!({"status":status,"example":current.is_none(),
               "activity":current.or_else(||activity(profile,engine,true))})
    }
}

#[cfg(windows)]
async fn connect() -> io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use tokio::net::windows::named_pipe::ClientOptions;
    for n in 0..10 {
        if let Ok(pipe) = ClientOptions::new().open(format!(r"\\.\pipe\discord-ipc-{n}")) {
            return Ok(pipe);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(not(windows))]
async fn connect() -> io::Result<tokio::net::UnixStream> {
    use std::{env, path::PathBuf};
    use tokio::net::UnixStream;
    // SAFETY: geteuid is always safe and never fails on Unix.
    let uid = env::var("PKEXEC_UID")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or_else(|| unsafe { libc::geteuid() });
    let mut dirs = vec![];
    for key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(dir) = env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs.push(PathBuf::from(format!("/run/user/{uid}")));
    dirs.push(PathBuf::from("/tmp"));
    for dir in dirs {
        for path in [
            dir.clone(),
            dir.join("app/com.discordapp.Discord"),
            dir.join("snap.discord"),
        ] {
            for n in 0..10 {
                if let Ok(socket) = UnixStream::connect(path.join(format!("discord-ipc-{n}"))).await
                {
                    if socket.peer_cred()?.uid() == uid {
                        return Ok(socket);
                    }
                }
            }
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

async fn send(stream: &mut (impl AsyncWrite + Unpin), op: u32, body: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(body);
    stream.write_all(&frame).await
}

async fn read_frame(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<(u32, Vec<u8>)> {
    let op = stream.read_u32_le().await?;
    let size = stream.read_u32_le().await? as usize;
    if size > 64 * 1024 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; size];
    stream.read_exact(&mut data).await?;
    Ok((op, data))
}

async fn exchange(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    op: u32,
    body: Value,
) -> io::Result<()> {
    send(stream, op, body.to_string().as_bytes()).await?;
    loop {
        let (kind, data) = read_frame(stream).await?;
        match kind {
            3 => send(stream, 4, &data).await?,
            1 => {
                let response: Value = serde_json::from_slice(&data)?;
                if response["evt"] == "ERROR" {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                if (op == 0 && response["evt"] == "READY")
                    || (op == 1
                        && response["cmd"] == "SET_ACTIVITY"
                        && response["nonce"] == body["nonce"])
                {
                    return Ok(());
                }
            }
            2 => return Err(io::ErrorKind::ConnectionAborted.into()),
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

async fn set(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    activity: Option<&Activity>,
) -> io::Result<()> {
    let command = json!({"cmd":"SET_ACTIVITY","nonce":uuid::Uuid::new_v4().to_string(),
        "args":{"pid":std::process::id(),"activity":activity.map(Activity::json)}});
    timeout(IO_TIMEOUT, exchange(stream, 1, command)).await?
}

async fn session(
    mut pipe: impl AsyncRead + AsyncWrite + Unpin,
    desired: &mut watch::Receiver<Option<Snapshot>>,
    status: &watch::Sender<&'static str>,
) -> io::Result<()> {
    timeout(
        IO_TIMEOUT,
        exchange(&mut pipe, 0, json!({"v":1,"client_id":APP_ID})),
    )
    .await??;
    let mut last: Option<Snapshot> = None;
    let mut sent = Instant::now();
    loop {
        let next = desired.borrow_and_update().clone();
        let Some(next) = next else {
            if last.is_some() {
                set(&mut pipe, None).await?;
            }
            return Ok(());
        };
        // Send privacy, session and server changes promptly. Coalesce speed samples.
        let urgent = last.as_ref().is_none_or(|v| {
            v.settings != next.settings
                || v.activity.details != next.activity.details
                || v.activity.start != next.activity.start
                || v.activity.key != next.activity.key
        });
        let delay = if last.as_ref() == Some(&next) {
            Duration::from_secs(45)
        } else {
            RATE_INTERVAL
        };
        if urgent || sent.elapsed() >= delay {
            set(&mut pipe, Some(&next.activity)).await?;
            last = Some(next.clone());
            sent = Instant::now();
            status.send_replace("Sharing with Discord");
        }
        let wait = if last.as_ref() == Some(&next) {
            Duration::from_secs(45)
        } else {
            RATE_INTERVAL
        };
        if matches!(
            timeout(wait.saturating_sub(sent.elapsed()), desired.changed()).await,
            Ok(Err(_))
        ) {
            let _ = set(&mut pipe, None).await;
            return Ok(());
        }
    }
}

async fn worker(mut rx: watch::Receiver<Option<Snapshot>>, status: watch::Sender<&'static str>) {
    loop {
        if rx.borrow_and_update().is_none() {
            status.send_replace("Waiting for Discord");
            if rx.changed().await.is_err() {
                return;
            }
            continue;
        }
        let result = match timeout(IO_TIMEOUT, connect()).await {
            Ok(Ok(pipe)) => session(pipe, &mut rx, &status).await,
            _ => Err(io::ErrorKind::NotFound.into()),
        };
        if let Err(e) = result {
            status.send_replace(if e.kind() == io::ErrorKind::PermissionDenied {
                "Discord rejected the activity"
            } else {
                "Waiting for Discord desktop"
            });
            // Do not let frequent traffic updates drive reconnect attempts.
            let until = Instant::now() + Duration::from_secs(8);
            while rx.borrow_and_update().is_some() && Instant::now() < until {
                if matches!(
                    tokio::time::timeout_at(until, rx.changed()).await,
                    Ok(Err(_))
                ) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_until_enabled_and_no_raw_labels() {
        let p = Profile::default();
        let e = Engine::default();
        assert!(!p.discord.enabled);
        assert!(activity(&p, &e, false).is_none());
        assert_eq!(
            country("🇩🇪 example.invalid secret").unwrap().name,
            "Germany"
        );
        assert_eq!(country("[IR] private").unwrap().code, "IR");
        assert!(country("secret.example.com").is_none());
        let mut p = p;
        p.discord.hide_offline = false;
        let offline = activity(&p, &e, false).unwrap().json();
        assert_eq!(offline["details"], "Disconnected");
        assert!(offline.get("timestamps").is_none());
        p.discord.country = false;
        p.discord.duration = false;
        p.discord.latency = false;
        p.discord.mode = false;
        p.discord.button = false;
        let limited = activity(&p, &e, true).unwrap().json();
        assert_eq!(limited["details"], "Connected");
        for key in ["state", "timestamps", "buttons"] {
            assert!(limited.get(key).is_none());
        }
    }

    #[test]
    fn ipc_sets_and_clears_activity() {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(async {
                let (pipe, mut peer) = tokio::io::duplex(8192);
                let p = Profile::default();
                let activity = activity(&p, &Engine::default(), true).unwrap();
                let (tx, mut rx) = watch::channel(Some(Snapshot {
                    settings: p.discord,
                    activity,
                }));
                let (status, _) = watch::channel("");
                let task = tokio::spawn(async move { session(pipe, &mut rx, &status).await });
                let (op, data) = read_frame(&mut peer).await.unwrap();
                assert_eq!(op, 0);
                assert_eq!(
                    serde_json::from_slice::<Value>(&data).unwrap()["client_id"],
                    APP_ID
                );
                send(&mut peer, 1, br#"{"evt":"READY"}"#).await.unwrap();
                for clear in [false, true] {
                    if clear {
                        tx.send(None).unwrap();
                    }
                    let (op, data) = read_frame(&mut peer).await.unwrap();
                    let cmd: Value = serde_json::from_slice(&data).unwrap();
                    assert_eq!(op, 1);
                    assert_eq!(cmd["cmd"], "SET_ACTIVITY");
                    assert_eq!(cmd["args"]["activity"].is_null(), clear);
                    send(&mut peer, 1, &data).await.unwrap();
                }
                task.await.unwrap().unwrap();
            });
    }
}
