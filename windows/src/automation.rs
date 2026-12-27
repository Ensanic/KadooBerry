//! Session-only, loopback-only control for local scripts and the popup.
//! Never expose Desktop::execute's profile or accept arbitrary commands.
use crate::{system, Request, Shared};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

struct Session {
    port: u16,
    live: Arc<AtomicBool>,
}

static CURRENT: Mutex<Option<Session>> = Mutex::new(None);

pub(crate) fn stop() {
    if let Ok(mut slot) = CURRENT.lock() {
        if let Some(session) = slot.take() {
            session.live.store(false, Ordering::Release);
        }
    }
}

pub fn local_control(action: String, state: &Shared) -> Result<Value, String> {
    let mut slot = CURRENT.lock().map_err(|_| "Unavailable")?;
    if state.stopping() {
        return Err("Unavailable".into());
    }
    if action == "status" {
        return Ok(
            json!({"port":slot.as_ref().filter(|s| s.live.load(Ordering::Acquire)).map(|s| s.port)}),
        );
    }
    if action != "start" && action != "stop" {
        return Err("Unknown action".into());
    }
    if let Some(old) = slot.take() {
        old.live.store(false, Ordering::Release);
    }
    if action == "stop" {
        return Ok(json!({}));
    }
    let listener =
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| "Local listener unavailable")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Local listener unavailable")?;
    let port = listener.local_addr().map_err(|_| "Unavailable")?.port();
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let response = json!({"port":port,"pair":format!("{port}:{token}")});
    let live = Arc::new(AtomicBool::new(true));
    let shared = state.clone();
    let active = live.clone();
    std::thread::Builder::new().name("local-control".into()).spawn(move || {
        let start=Instant::now();
        while active.load(Ordering::Acquire) && start.elapsed()<Duration::from_secs(8*3600) {
            match listener.accept() {
                Ok((mut stream,peer)) if peer.ip().is_loopback() => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    let result=serve(&mut stream,port,&token,&shared,&active);
                    let (status,body)=match result {
                        Some(value)=>("200 OK",value.to_string()),
                        None=>("403 Forbidden","{}".into())
                    };
                    let _=write!(stream,"HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\n\r\n{body}",body.len());
                }
                _ => std::thread::sleep(Duration::from_millis(150)),
            }
        }
        active.store(false,Ordering::Release);
    }).map_err(|_| "Local listener unavailable")?;
    *slot = Some(Session { port, live });
    Ok(response)
}

fn serve(
    stream: &mut TcpStream,
    port: u16,
    token: &str,
    shared: &Shared,
    active: &AtomicBool,
) -> Option<Value> {
    let started = Instant::now();
    let mut input = BufReader::new(stream.take(8192));
    let mut line = String::new();
    input.read_line(&mut line).ok()?;
    let cmd = match line.trim_end() {
        "POST /v1/status HTTP/1.1" => "status",
        "POST /v1/connect HTTP/1.1" => "connect",
        "POST /v1/disconnect HTTP/1.1" => "disconnect",
        "POST /v1/pause HTTP/1.1" => "pause",
        "POST /v1/resume HTTP/1.1" => "resume",
        _ => return None,
    };
    let mut host = false;
    let mut auth = false;
    loop {
        line.clear();
        if input.read_line(&mut line).ok()? == 0 || started.elapsed() > Duration::from_secs(3) {
            return None;
        }
        if line == "\r\n" {
            break;
        }
        let (key, value) = line.trim_end().split_once(':')?;
        let value = value.trim();
        match key.to_ascii_lowercase().as_str() {
            "host" if !host && value == format!("127.0.0.1:{port}") => host = true,
            "authorization" if !auth && value == format!("Bearer {token}") => auth = true,
            "origin"
                if value.starts_with("chrome-extension://")
                    || value.starts_with("moz-extension://") => {}
            "content-length" if value == "0" => {}
            "authorization" | "host" | "origin" | "content-length" | "transfer-encoding" => {
                return None
            }
            _ => {}
        }
    }
    if !host || !auth {
        return None;
    }
    let mut client = shared.lock().ok()?;
    if !active.load(Ordering::Acquire) || system::PRIVATE.load(Ordering::Relaxed) {
        return None;
    }
    let current = client.session_status();
    let phase = current["phase"].as_str()?;
    let request = match (cmd, phase) {
        ("status", _) => None,
        ("connect", "Disconnected" | "Connection failed") => Some(Request::Connect),
        ("disconnect", _) => Some(Request::Disconnect),
        ("pause", "Connected") => Some(Request::Pause),
        ("resume", "Paused") => Some(Request::Resume),
        _ => return None,
    };
    if let Some(request) = request {
        client.execute(request).ok()?;
        shared.wake();
    }
    let status = client.session_status();
    Some(json!({"phase":status["phase"], "blocked":status["blocked"]}))
}
