use crate::{logs::Level, subscriptions, Prepared, PreparedRequest, Request, Shared};
use std::{
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

pub(crate) type TrayUpdate = Box<dyn Fn(&Shared) + Send>;

pub(crate) fn start(
    state: Shared,
    startup: bool,
    dns: Option<String>,
    tray: Option<TrayUpdate>,
) -> Result<JoinHandle<()>, String> {
    std::thread::Builder::new()
        .name("session-monitor".into())
        .spawn(move || {
            if startup {
                if let Ok(mut client) = state.lock() {
                    if client.profile.selected.is_some() {
                        client.start_unattended();
                    }
                }
            }
            if let Some(id) = dns {
                if let Ok(mut client) = state.lock() {
                    if let Err(e) = client.start_dns(&id) {
                        client.engine.report(Level::Error, e);
                    }
                }
            }
            if let Ok(mut client) = state.lock() {
                client.publish();
            }
            let mut refresh_worker: Option<std::thread::JoinHandle<()>> = None;
            let mut last_attempt = std::collections::HashMap::<String, Instant>::new();
            let mut last_tick = SystemTime::now();
            let mut ticks: u64 = 0;
            let mut last_refresh: Option<Instant> = None;
            let mut last_sample = Instant::now();
            while !state.stopping() {
                let Some((active, refresh)) = state.lock().ok().map(|client| {
                    (
                        client.in_session()
                            || client.live
                            || client.resolver_id.is_some()
                            || client.holding_back(),
                        client.profile.preferences.sub_auto_refresh_hours > 0
                            && !client.profile.preferences.ultra_low_usage
                            && !client.profile.subscriptions.is_empty(),
                    )
                }) else {
                    return;
                };
                if active || tray.is_some() {
                    std::thread::park_timeout(Duration::from_secs(1));
                } else if refresh {
                    let wait = last_refresh.map_or(Duration::from_secs(1), |last| {
                        Duration::from_secs(60).saturating_sub(last.elapsed())
                    });
                    std::thread::park_timeout(wait);
                } else {
                    last_refresh = None;
                    std::thread::park();
                }
                if state.stopping() {
                    return;
                }
                ticks = ticks.wrapping_add(1);
                if let Some(tray) = &tray {
                    tray(&state);
                }
                // The clock jumps ahead when the computer wakes up.
                let woke_up = last_tick
                    .elapsed()
                    .is_ok_and(|gap| gap > Duration::from_secs(10));
                last_tick = SystemTime::now();
                let (check, due_subs) = {
                    let Ok(mut client) = state.lock() else { break };
                    if client.engine.due_auto_resume() {
                        client.record_timeline("resumed", "Temporary pause ended");
                        client.start_unattended();
                    }
                    // Drive the timer and process checks even while the webview is hidden.
                    let check = client.tick(Instant::now(), woke_up).map(|probe| {
                        let url = client.profile.preferences.ping_url.clone();
                        (probe, url)
                    });
                    let sample_due = if tray.is_some() {
                        ticks % 2 == 0
                    } else {
                        last_sample.elapsed() >= Duration::from_secs(2)
                    };
                    if client.engine.running() && sample_due {
                        last_sample = Instant::now();
                        let _ = client.sample_traffic_and_budget();
                    }
                    client.discord.sync(&client.profile, &client.engine);
                    if client.host.is_native() && client.resolver_id.is_some() {
                        let _ = client.dns_state();
                    }
                    client.publish();
                    let prefs = &client.profile.preferences;
                    let mut subs = Vec::new();
                    let refresh_due = if tray.is_some() {
                        ticks == 1 || ticks % 60 == 0 || woke_up
                    } else {
                        last_refresh.is_none_or(|last| last.elapsed() >= Duration::from_secs(60))
                            || (active && woke_up)
                    };
                    if refresh_due && prefs.sub_auto_refresh_hours > 0 && !prefs.ultra_low_usage {
                        last_refresh = Some(Instant::now());
                    }
                    if refresh_due
                        && prefs.sub_auto_refresh_hours > 0
                        && !prefs.ultra_low_usage
                        && refresh_worker
                            .as_ref()
                            .is_none_or(|worker| worker.is_finished())
                    {
                        let now = crate::features::now_ms();
                        last_attempt
                            .retain(|group, _| client.profile.subscriptions.contains_key(group));
                        for (group, url) in &client.profile.subscriptions {
                            if subscriptions::refresh_due(&client.profile, group, now)
                                && last_attempt
                                    .get(group)
                                    .is_none_or(|time| time.elapsed() >= Duration::from_secs(900))
                            {
                                last_attempt.insert(group.clone(), Instant::now());
                                subs.push((
                                    group.clone(),
                                    url.clone(),
                                    subscriptions::checkpoint(&client.profile, group),
                                ));
                            }
                        }
                    }
                    (check, subs)
                };
                if let Some((probe, url)) = check {
                    let state = state.clone();
                    std::thread::spawn(move || {
                        let ok = probe.tunnel.works(&url);
                        if let Ok(mut client) = state.lock() {
                            client.checked(probe.session, ok, Instant::now());
                            client.publish();
                        }
                    });
                }
                // A slow provider must not suspend connection health, budgets or timers.
                if !due_subs.is_empty() {
                    let state = state.clone();
                    refresh_worker = Some(std::thread::spawn(move || {
                        for (group, url, checkpoint) in due_subs {
                            let due = state.lock().is_ok_and(|client| {
                                client.profile.subscriptions.get(&group) == Some(&url)
                                    && subscriptions::refresh_due(
                                        &client.profile,
                                        &group,
                                        crate::features::now_ms(),
                                    )
                            });
                            if !due {
                                continue;
                            }
                            if let Ok(import) = subscriptions::prepare(&url, &group) {
                                if let Ok(mut client) = state.lock() {
                                    if client
                                        .execute(Request::Prepared(PreparedRequest(
                                            Prepared::Refreshed {
                                                import,
                                                url,
                                                checkpoint,
                                            },
                                        )))
                                        .is_ok()
                                    {
                                        client
                                            .engine
                                            .record(format!("Auto-refreshed subscription {group}"));
                                    }
                                }
                            }
                        }
                    }));
                }
            }
        })
        .map_err(|error| error.to_string())
}
#[cfg(windows)]
pub(crate) fn hotkeys(state: Shared) -> Result<JoinHandle<()>, String> {
    use crate::system::private_session;
    use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
    std::thread::Builder::new()
        .name("desktop-hotkeys".into())
        .spawn(move || {
            let mut registered = false;
            loop {
                let Ok(mut client) = state.lock() else { break };
                let enabled = client.profile.preferences.hotkeys;
                // Only reserved hotkey messages sent to this private thread are consumed.
                unsafe {
                    if registered != enabled {
                        let mut ok = true;
                        for id in 1..=3 {
                            if enabled {
                                ok &= RegisterHotKey(
                                    std::ptr::null_mut(),
                                    id,
                                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                                    VK_F9 as u32 + id as u32 - 1,
                                ) != 0;
                            } else {
                                UnregisterHotKey(std::ptr::null_mut(), id);
                            }
                        }
                        if !ok {
                            client.engine.report(
                                Level::Warning,
                                "Some keyboard shortcuts are in use".into(),
                            );
                        }
                        registered = enabled;
                    }
                    let mut msg = MSG::default();
                    while PeekMessageW(
                        &mut msg,
                        std::ptr::null_mut(),
                        WM_HOTKEY,
                        WM_HOTKEY,
                        PM_REMOVE,
                    ) != 0
                    {
                        if !enabled || private_session() {
                            continue;
                        }
                        let request = match msg.wParam {
                            1 if !client.engine.running() => Request::Connect,
                            2 => Request::Disconnect,
                            3 => {
                                let list = &client.profile.servers;
                                if list.len() < 2 {
                                    continue;
                                }
                                let index = list
                                    .iter()
                                    .position(|s| Some(&s.id) == client.profile.selected.as_ref())
                                    .map_or(0, |n| (n + 1) % list.len());
                                Request::Select {
                                    id: list[index].id.clone(),
                                }
                            }
                            _ => continue,
                        };
                        if let Err(e) = client.execute(request) {
                            client.engine.report(Level::Error, e);
                        }
                        state.wake_monitor();
                    }
                }
                drop(client);
                if registered {
                    std::thread::park_timeout(Duration::from_millis(100));
                } else {
                    std::thread::park();
                }
            }
            if registered {
                for id in 1..=3 {
                    unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
                }
            }
        })
        .map_err(|error| error.to_string())
}
