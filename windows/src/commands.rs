//! In-process command implementations. Run blocking calls on a host worker.
use crate::{
    atlas, engine, features, free_configs, leak, profile, seal, storage, subscriptions, system,
    updates, Client, Prepared, PreparedRequest, Request,
};
pub use crate::{
    automation::local_control,
    probe::network_echo,
    remote_backup::webdav_backup,
    updates::{install_update, Progress},
};
use serde_json::{json, Value};
use std::time::Instant;
use std::{
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};
pub fn dispatch(request: Request, state: &Client) -> Result<Value, String> {
    let shared = state.clone();
    if shared.stopping() {
        return Err("Session unavailable.".into());
    }
    let wake = !matches!(
        request,
        Request::Load | Request::Status | Request::DiscordPreview | Request::Log { clear: false }
    );
    // Fetch and parse off the session lock, so a slow feed never prevents disconnect.
    let request = match request {
        Request::Import {
            text,
            group,
            password,
        } => Request::Prepared(PreparedRequest(Prepared::Import(
            subscriptions::prepare_with_password(&text, &group, password.as_deref())?,
        ))),
        Request::Refresh { group } => {
            let (url, checkpoint) = {
                let client = shared.lock().map_err(|_| "Session unavailable.")?;
                let url = client
                    .profile
                    .subscriptions
                    .get(&group)
                    .cloned()
                    .ok_or("Subscription removed.")?;
                (url, subscriptions::checkpoint(&client.profile, &group))
            };
            let import = subscriptions::prepare(&url, &group)?;
            Request::Prepared(PreparedRequest(Prepared::Refreshed {
                import,
                url,
                checkpoint,
            }))
        }
        // Without a live TUN session there is no VPN to share the DNS with.
        Request::ConnectDns {
            id,
            leave_vpn: false,
        } => {
            let session = {
                let client = shared.lock().map_err(|_| "Session unavailable.")?;
                let prefs = &client.profile.preferences;
                if client.engine.paused() && prefs.tun {
                    return Err("Resume or disconnect the VPN first.".into());
                }
                if client.recovery.is_some() && prefs.tun {
                    return Err("Wait for the VPN to reconnect, or disconnect it first.".into());
                }
                if client.engine.running() && prefs.tun {
                    let chain: Vec<profile::Server> = client
                        .profile
                        .chain_servers()?
                        .into_iter()
                        .cloned()
                        .collect();
                    Some((
                        client.folder.clone(),
                        client.profile.current()?.clone(),
                        prefs.clone(),
                        client.find_dns(&id)?,
                        chain,
                    ))
                } else {
                    None
                }
            };
            match session {
                None => Request::ConnectDns {
                    id,
                    leave_vpn: false,
                },
                Some((folder, server, prefs, dns, chain)) => {
                    Request::Prepared(PreparedRequest(Prepared::VpnDns {
                        id,
                        verdict: match dns.vpn_block(prefs.ipv6) {
                            Some(reason) => Err(reason.into()),
                            None => engine::probe_dns(&folder, &server, &prefs, &dns, &chain),
                        },
                    }))
                }
            }
        }
        other => other,
    };
    let result = shared
        .lock()
        .map_err(|_| "Session unavailable.")?
        .execute(request);
    if wake {
        shared.wake();
    }
    result
}

pub fn validate_routes(mut rules: profile::Rules) -> Result<profile::Rules, String> {
    rules.validate()?;
    Ok(rules)
}

pub fn countries() -> Result<Value, String> {
    serde_json::from_str(profile::COUNTRIES).map_err(|e| e.to_string())
}

pub fn running_apps() -> Result<Vec<system::RunningApp>, String> {
    system::running_apps()
}

pub fn browse_app() -> Result<Option<String>, String> {
    system::browse_app()
}

pub fn copied_config(state: &Client) -> Result<Option<String>, String> {
    let shared = state.clone();
    let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) else {
        return Ok(None);
    };
    if !subscriptions::is_config_link(&text) {
        return Ok(None);
    }
    let client = shared.lock().map_err(|_| "Session unavailable.")?;
    Ok((!subscriptions::already_imported(&text, &client.profile)).then_some(text))
}

pub fn lan_info(state: &Client) -> Result<Value, String> {
    let port = state
        .lock()
        .map_err(|_| "Session unavailable.")?
        .profile
        .preferences
        .port;
    Ok(system::lan_info(port))
}

pub fn export_server(id: String, state: &Client) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    let server = client
        .profile
        .servers
        .iter()
        .find(|s| s.id == id)
        .ok_or("Unknown server.")?;
    if server.locked {
        return Err("Protected servers cannot be shared or exported.".into());
    }
    let link = server.export_share_link();
    let qr = qrcode::QrCode::new(link.as_bytes()).ok().map(|code| {
        use base64::Engine as _;
        let svg = code
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(480, 480)
            .build();
        format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(svg)
        )
    });
    Ok(json!({
        "qr":qr,
        "id": server.id,
        "name": server.name,
        "outbound": server.outbound,
        "shareLink": link,
        "qrPayload": link,
    }))
}

pub fn seal_peek(link: String) -> Result<Value, String> {
    seal::peek(&link).map(|p| json!(p))
}

pub fn seal_create(
    kind: String,
    payload: String,
    name: Option<String>,
    provider: Option<String>,
    user_password: Option<String>,
    creator_password: Option<String>,
) -> Result<String, String> {
    seal::create(
        &kind,
        &payload,
        name.as_deref().unwrap_or(""),
        provider.as_deref().unwrap_or(""),
        user_password.as_deref(),
        creator_password.as_deref(),
    )
}

pub fn seal_inspect(link: String, creator_password: String) -> Result<Value, String> {
    seal::inspect(&link, &creator_password).map(|c| json!(c))
}

pub fn free_scan(sources: Option<Vec<String>>, state: &Client) -> Result<Value, String> {
    let (folder, prefs) = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        (client.folder.clone(), client.profile.preferences.clone())
    };
    free_configs::scan(&folder, &prefs, sources).map(|r| json!(r))
}

pub fn free_dead_count(state: &Client) -> Result<usize, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(free_configs::dead_count(&client.folder))
}

pub fn free_clear_dead(state: &Client) -> Result<usize, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(free_configs::clear_dead_db(&client.folder))
}

pub fn free_sources() -> Vec<&'static str> {
    free_configs::DEFAULT_SOURCES.to_vec()
}

pub fn traffic(state: &Client) -> Result<Value, String> {
    let shared = state.clone();
    let mut client = shared.lock().map_err(|_| "Session unavailable.")?;
    Ok(client.sample_traffic_and_budget())
}

pub fn traffic_history(range: Option<String>, state: &Client) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(client
        .engine
        .traffic_history(range.as_deref().unwrap_or("session")))
}

pub fn simulate_route(target: String, state: &Client) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    features::simulate_route(&target, &client.profile.preferences)
}

pub fn list_profiles(state: &Client) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(json!({
        "presets": features::ConnectionProfile::builtin_presets(),
        "custom": client.profile.profiles,
    }))
}

pub fn list_budgets(state: &Client) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(json!(client.profile.budgets))
}

pub fn widget_state(state: &Client) -> Result<Value, String> {
    let mut client = state.lock().map_err(|_| "Session unavailable.")?;
    let status = client.session_status();
    let (up_bps, down_bps) = client.engine.last_bps();
    let server = client.profile.current().ok();
    let show_name = !client.host.is_native() || !system::private_session();
    let budget_pct = server
        .as_ref()
        .and_then(|s| client.profile.budgets.get(&s.id))
        .filter(|b| b.enabled && b.limit_bytes > 0)
        .map(|b| b.percent());
    Ok(json!({
        "phase": status["phase"],
        "blocked": status["blocked"],
        "elapsed": status["elapsed"],
        "resumeAtMs": status["resumeAtMs"],
        "pauseRemainingSec": status["pauseRemainingSec"],
        "serverId": server.as_ref().map(|s| &s.id),
        "serverName": server.filter(|_| show_name).map(|s| s.name.as_str()).unwrap_or(""),
        "upBps": up_bps,
        "downBps": down_bps,
        "ultraLowUsage": client.profile.preferences.ultra_low_usage,
        "budgetPercent": budget_pct,
    }))
}

pub fn timeline(limit: Option<usize>, state: &Client) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    Ok(json!(client.timeline.list(limit.unwrap_or(50))))
}

pub fn clear_timeline(state: &Client) -> Result<(), String> {
    let mut client = state.lock().map_err(|_| "Session unavailable.")?;
    client.timeline.clear();
    Ok(())
}

pub fn server_health(id: Option<String>, state: &Client) -> Result<Value, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    if let Some(sid) = id {
        let server = client
            .profile
            .servers
            .iter()
            .find(|s| s.id == sid)
            .ok_or("Unknown server.")?;
        let h = client.profile.health.get(&sid).cloned().unwrap_or_default();
        return Ok(h.summary(&server.id, &server.name));
    }
    let list: Vec<Value> = client
        .profile
        .servers
        .iter()
        .map(|s| {
            let h = client
                .profile
                .health
                .get(&s.id)
                .cloned()
                .unwrap_or_default();
            h.summary(&s.id, &s.name)
        })
        .collect();
    Ok(json!(list))
}

pub fn clear_server_health(id: Option<String>, state: &Client) -> Result<(), String> {
    let mut client = state.lock().map_err(|_| "Session unavailable.")?;
    if let Some(sid) = id {
        client.profile.health.remove(&sid);
    } else {
        client.profile.health.clear();
    }
    let _ = storage::save(&client.folder, &client.profile);
    Ok(())
}

pub fn save_backup(password: String, state: &Client) -> Result<bool, String> {
    let profile = state
        .lock()
        .map_err(|_| "Session unavailable.")?
        .profile
        .clone();
    let data = features::export_backup(&password, &profile)?;
    system::save_backup_file(&data)
}

pub fn export_backup(password: String, state: &Client) -> Result<String, String> {
    let client = state.lock().map_err(|_| "Session unavailable.")?;
    features::export_backup(&password, &client.profile)
}

pub fn check_update(state: &Client, beta: Option<bool>) -> Result<Value, String> {
    state.require_reference_updates()?;
    let route = updates::direct_route(state)?;
    updates::check(route.as_ref(), beta.unwrap_or(false)).map(|info| json!(info))
}

pub fn quality_check(state: &Client, service: String) -> Result<Value, String> {
    let error = "Test unavailable";
    let tunnel = {
        let client = state.lock().map_err(|_| error)?;
        if client.profile.preferences.ultra_low_usage || system::private_session() {
            return Err(error.into());
        }
        client.engine.tunnel().ok_or(error)?
    };
    if service == "quality" {
        let mut samples = Vec::new();
        let mut exits = Vec::new();
        let mut country = None;
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let answer = leak::public_ip(Some(&tunnel)).map_err(|_| error)?;
            samples.push(start.elapsed().as_millis() as u64);
            exits.push(answer.ip);
            country = answer.country;
        }
        let stable = exits.windows(2).all(|pair| pair[0] == pair[1]);
        let variation = (samples[1].abs_diff(samples[0]) + samples[2].abs_diff(samples[1])) / 2;
        samples.sort_unstable();
        return Ok(
            json!({"country":country,"median":samples[1],"variation":variation,"stable":stable}),
        );
    }
    let (url, expected) = match service.as_str() {
        "Telegram" => ("https://web.telegram.org/", 200),
        "X" => ("https://x.com/", 200),
        "Instagram" => ("https://www.instagram.com/", 200),
        "YouTube" => ("https://www.youtube.com/generate_204", 204),
        _ => return Err(error.into()),
    };
    let status = reqwest::blocking::Client::builder()
        .proxy(tunnel.proxy()?)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| error)?
        .get(url)
        .send()
        .map_err(|_| error)?
        .status();
    if status.as_u16() != expected
        && !(expected == 200 && matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308))
    {
        return Err(error.into());
    }
    Ok(json!({"reachable":true}))
}

pub fn path_test(state: &Client) -> Result<[Option<u64>; 3], String> {
    let tunnel = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        if client.profile.preferences.ultra_low_usage {
            return Err("Disabled in Ultra Low Usage mode.".into());
        }
        client.engine.tunnel().ok_or("Connect to a server first.")?
    };
    Ok(tunnel.path_test())
}

pub fn speed_sample(upload: bool, state: &Client) -> Result<f64, String> {
    let tunnel = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        if client.profile.preferences.ultra_low_usage {
            return Err("Disabled in Ultra Low Usage mode.".into());
        }
        client.engine.tunnel().ok_or("Connect to a server first.")?
    };
    use std::io::Read;
    let client = reqwest::blocking::Client::builder()
        .proxy(tunnel.proxy()?)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| "Test unavailable")?;
    let size = if upload { 1_000_000 } else { 4_000_000 };
    let request = if upload {
        client
            .post("https://speed.cloudflare.com/__up")
            .body(vec![0u8; size])
    } else {
        client.get("https://speed.cloudflare.com/__down?bytes=4000000")
    };
    let start = Instant::now();
    let response = request.send().map_err(|_| "Speed test failed")?;
    if !response.status().is_success() {
        return Err("Speed test failed".to_string());
    }
    if !upload {
        let copied = std::io::copy(&mut response.take(size as u64 + 1), &mut std::io::sink())
            .map_err(|_| "Download interrupted.")?;
        if copied != size as u64 {
            return Err("Download interrupted.".into());
        }
    }
    Ok(size as f64 * 8.0 / start.elapsed().as_secs_f64().max(0.001) / 1e6)
}

pub fn map_origin(state: &Client) -> Result<Value, String> {
    let (live_route, cached) = {
        let client = state.lock().map_err(|_| "Session unavailable.")?;
        let prefs = &client.profile.preferences;
        let cached = client.regular_ips.first().cloned();
        if !client.engine.running() || client.engine.recovering || prefs.ultra_low_usage {
            return Err("Origin unavailable.".into());
        }
        if prefs.kill_switch || client.holding_back() {
            (None, cached)
        } else if prefs.tun {
            (Some(client.engine.origin_route.clone()), cached)
        } else {
            (Some(None), cached)
        }
    };
    let found = match live_route {
        Some(Some(route)) => leak::origin(Some(&route)).ok().or(cached),
        Some(None) => leak::origin(None).ok().or(cached),
        None => cached,
    }
    .ok_or("Origin unavailable.")?;
    let place = atlas::lookup(found.ip);
    let country = found
        .country
        .or_else(|| Some(place.as_ref()?["code"].as_str()?.to_owned()));
    // The source IP itself stays out of the webview.
    Ok(json!({"country":country,"place":place}))
}

pub fn network_epoch() -> u64 {
    use std::{net::UdpSocket, sync::Mutex};
    static LAST: Mutex<(Option<std::net::IpAddr>, u64)> = Mutex::new((None, 0));
    let local = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("1.1.1.1:443")?;
            s.local_addr()
        })
        .ok()
        .map(|addr| addr.ip());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != local {
        last.0 = local;
        last.1 = last.1.wrapping_add(1);
    }
    last.1
}

pub fn public_ip(state: &Client) -> Result<Value, String> {
    let shared = state.clone();
    let tunnel = {
        let client = shared.lock().map_err(|_| "Session unavailable.")?;
        let tunnel = client.engine.tunnel();
        // Asking directly would go around the Kill Switch, or fail because of it.
        if tunnel.is_none() && (client.engine.recovering || client.holding_back()) {
            return Err("The VPN is down at the moment.".into());
        }
        tunnel
    };
    let found = leak::public_ip(tunnel.as_ref())?;
    if tunnel.is_none() {
        if let Ok(mut client) = shared.lock() {
            if !client.engine.running() && client.regular_ips.is_empty() {
                client.regular_ips.push(found.clone());
            }
        }
        std::thread::spawn(move || {
            let regular = leak::public_ips(None);
            if !regular.is_empty() {
                if let Ok(mut client) = shared.lock() {
                    // The session may have changed during the lookup.
                    if !client.engine.running() {
                        client.regular_ips = regular;
                    }
                }
            }
        });
    }
    let place = atlas::lookup(found.ip);
    let country = found
        .country
        .or_else(|| Some(place.as_ref()?["code"].as_str()?.to_owned()));
    Ok(json!({"ip":found.ip,"country":country,"vpn":tunnel.is_some(),"place":place}))
}

pub fn start_leak_test(state: &Client) -> Result<String, String> {
    let shared = state.clone();
    let (tunnel, mut regular, tun) = {
        let client = shared.lock().map_err(|_| "Session unavailable.")?;
        (
            client.engine.tunnel().ok_or("Connect to a server first.")?,
            client.regular_ips.clone(),
            client.profile.preferences.tun,
        )
    };
    // Beside a local proxy the regular connection is still there to ask.
    if !tun {
        regular = leak::public_ips(None);
    }
    let test = leak::Test::new(tunnel, regular)?;
    let url = test.url();
    shared.lock().map_err(|_| "Session unavailable.")?.leak_test = Some(test);
    system::browse(&url);
    Ok(url)
}

pub fn finish_leak_test(state: &Client) -> Result<leak::Report, String> {
    let shared = state.clone();
    let test = shared
        .lock()
        .map_err(|_| "Session unavailable.")?
        .leak_test
        .take();
    test.ok_or("Start the test again.")?.run()
}

pub fn core_version() -> Result<String, String> {
    engine::version()
}

pub fn ping(id: String, state: &Client) -> Result<u64, String> {
    let shared = state.clone();
    let result = (|| {
        let (host, port) = {
            let client = shared.lock().map_err(|_| "Session unavailable.")?;
            if client.profile.preferences.ultra_low_usage {
                return Err("Disabled in Ultra Low Usage mode.".into());
            }
            let server = client
                .profile
                .servers
                .iter()
                .find(|s| s.id == id)
                .ok_or("Unknown server.")?;
            if client.profile.preferences.url_test || server.outbound["protocol"] == "tuic" {
                let (folder, server, prefs) = (
                    client.folder.clone(),
                    server.clone(),
                    client.profile.preferences.clone(),
                );
                drop(client);
                return engine::delay(&folder, &server, &prefs);
            }
            (server.host.clone(), server.port)
        };
        let endpoints = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|_| "Address lookup failed.".to_owned())?;
        let start = Instant::now();
        for addr in endpoints.take(4) {
            if TcpStream::connect_timeout(&addr, Duration::from_secs(3)).is_ok() {
                return Ok(start.elapsed().as_millis() as u64);
            }
        }
        Err("Timeout".to_owned())
    })();
    if let Ok(mut client) = shared.lock() {
        if client.profile.preferences.no_history || system::private_session() {
            return result;
        }
        client
            .profile
            .health
            .entry(id)
            .or_default()
            .record_ping(result.as_ref().ok().copied());
        let _ = storage::save(&client.folder, &client.profile);
    }
    result
}

/// Apply frontend privacy through the same suppression used by the legacy tray.
pub fn set_privacy(state: &Client, hidden: bool) -> Result<(), String> {
    let client = state.lock()?;
    system::PRIVATE.store(hidden, std::sync::atomic::Ordering::Release);
    client
        .engine
        .set_private(hidden || client.profile.preferences.no_history);
    client
        .resolver
        .set_private(hidden || client.profile.preferences.no_history);
    client.discord.sync(&client.profile, &client.engine);
    Ok(())
}

/// Set the language of external backend-owned UI, such as the browser leak test.
pub fn set_language(persian: bool) {
    system::set_language(persian);
}
