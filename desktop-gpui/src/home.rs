//! Session dashboard and native traffic display.
use std::{
    cell::Cell,
    io::Read,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{prelude::*, *};
use kadooberry::{Client, Preferences, Request, commands};
use serde::Deserialize;
use serde_json::Value;

use crate::design::{self, Button, Locale, Palette, input::TextInput};
use crate::home_layout::{self, Card, Editor, EditorEvent, Layout};
use crate::profiles::{ProfileEvent, Profiles};
use crate::route_map::{self, MapRoute, ProjectionChanged, RouteMap};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    Connected,
    Paused,
    Reconnecting,
    Failed,
    #[default]
    Disconnected,
}

impl Phase {
    fn read(phase: &Value) -> Self {
        match phase.as_str() {
            Some("Connected") => Self::Connected,
            Some("Paused") => Self::Paused,
            Some("Reconnecting") => Self::Reconnecting,
            Some("Connection failed") => Self::Failed,
            _ => Self::Disconnected,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::Paused => "Paused",
            Self::Reconnecting => "Reconnecting",
            Self::Failed => "Connection failed",
            Self::Disconnected => "Disconnected",
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Traffic {
    points: Vec<Sample>,
    total_down_bytes: u64,
    total_up_bytes: u64,
    peak_up_bps: u64,
    peak_down_bps: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    ts_ms: u64,
    down_bps: u64,
    up_bps: u64,
}

impl Sample {
    fn tooltip(self) -> SharedString {
        let time = i64::try_from(self.ts_ms)
            .ok()
            .and_then(|time| jiff::Timestamp::from_millisecond(time).ok())
            .map(|stamp| {
                stamp
                    .to_zoned_datetime(jiff::tz::TimeZone::system())
                    .strftime("%H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|| "—".into());
        format!(
            "{time} · ↓ {} · ↑ {}",
            speed(self.down_bps),
            speed(self.up_bps)
        )
        .into()
    }
}

impl Traffic {
    fn span(&self, range: u64) -> u64 {
        if range != 0 {
            return range;
        }
        self.points
            .first()
            .zip(self.points.last())
            .map_or(2_000, |(first, last)| {
                last.ts_ms.saturating_sub(first.ts_ms).max(2_000)
            })
    }

    fn nearest_sample(&self, fraction: f32, range: u64) -> Option<Sample> {
        let last = self.points.last()?;
        let offset = ((1. - fraction.clamp(0., 1.)) * self.span(range) as f32) as u64;
        let time = last.ts_ms.saturating_sub(offset);
        self.points
            .iter()
            .min_by_key(|sample| sample.ts_ms.abs_diff(time))
            .copied()
    }
}

struct Profile {
    preferences: Preferences,
    status: Value,
    server: Option<Value>,
    budget: Value,
    empty: bool,
}

impl Profile {
    fn read(value: Value) -> Result<Self, String> {
        let mut value = value;
        let preferences = serde_json::from_value(value["preferences"].take())
            .map_err(|error| error.to_string())?;
        let selected = value["selected"].take();
        let server = value["servers"].as_array_mut().and_then(|servers| {
            servers
                .iter_mut()
                .find(|server| selected.is_string() && server["id"] == selected)
                .map(Value::take)
        });
        Ok(Self {
            preferences,
            status: value["status"].take(),
            server,
            budget: value["budget"].take(),
            empty: value["servers"].as_array().is_none_or(Vec::is_empty),
        })
    }
}

enum Dialog {
    Pause,
    Lan(Option<Value>),
    Import(Box<ImportForm>),
}

const IMPORT_HINTS: [&str; 8] = [
    "One link per line",
    "Group name (optional)",
    "Link password (if required)",
    "Name (optional)",
    "192.0.2.1",
    "1080",
    "Username (optional)",
    "Password (optional)",
];

#[derive(Clone, Copy)]
enum ProxyKind {
    Socks,
    Http,
    Https,
}
impl ProxyKind {
    fn scheme(self) -> &'static str {
        match self {
            Self::Socks => "socks5",
            Self::Http => "http",
            Self::Https => "https",
        }
    }
    fn link(
        self,
        name: &str,
        host: &str,
        port: &str,
        user: &str,
        password: &str,
    ) -> Result<String, String> {
        let host = host.trim().trim_start_matches('[').trim_end_matches(']');
        if host.is_empty()
            || host.len() > 253
            || host
                .chars()
                .any(|c| c.is_whitespace() || "/\\@?#%".contains(c))
        {
            return Err("A hostname or IP address, without http:// or a port".into());
        }
        let port = port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|port| *port != 0)
            .ok_or("Port must be between 1 and 65535.")?;
        let host = if host.contains(':') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        let scheme = self.scheme();
        let mut link = url::Url::parse(&format!("{scheme}://{host}:{port}"))
            .map_err(|_| "A hostname or IP address, without http:// or a port")?;
        if !user.is_empty() || !password.is_empty() {
            link.set_username(user)
                .map_err(|_| "Invalid proxy username.")?;
            link.set_password(Some(password))
                .map_err(|_| "Invalid proxy password.")?;
        }
        link.set_fragment(Some(name.trim()));
        // Preserve the explicit port and authority-only form used by the desktop parser.
        let serialized = link.as_str();
        let authority_end = serialized[scheme.len() + 3..]
            .find(['/', '?', '#'])
            .map_or(serialized.len(), |i| i + scheme.len() + 3);
        let authority = &serialized[..authority_end];
        let name = link.fragment().unwrap_or_default();
        if link.port().is_none() {
            Ok(format!("{authority}:{port}#{name}"))
        } else {
            Ok(format!("{authority}#{name}"))
        }
    }
}

struct ImportForm {
    fields: [Entity<TextInput>; 8],
    manual: bool,
    proxy: ProxyKind,
    picking: bool,
    _input: Subscription,
}

pub enum HomeEvent {
    Mini,
    Empty,
    Servers,
    Leak,
    Activity,
    Budget(String),
}
impl EventEmitter<HomeEvent> for Home {}

pub struct Home {
    client: Client,
    locale: Locale,
    palette: Palette,
    profile: Option<Profile>,
    map: Option<Entity<RouteMap>>,
    map_events: Option<Subscription>,
    globe: bool,
    projection_saving: bool,
    origin: Option<String>,
    profiles: Option<Entity<Profiles>>,
    layout: Layout,
    layout_loaded: bool,
    layout_pending: bool,
    layout_previous: Option<Layout>,
    layout_preview: Option<Layout>,
    layout_editor: Option<Entity<Editor>>,
    layout_subscription: Option<Subscription>,
    profile_subscription: Option<Subscription>,
    active: bool,
    private: bool,
    busy: Option<&'static str>,
    connecting: bool,
    refreshing: bool,
    mutations: u64,
    refresh_pending: bool,
    error: Option<String>,
    dialog: Option<Dialog>,
    focus: [FocusHandle; 40],
    restore_focus: Option<usize>,
    sampled_at: Instant,
    latency: Option<(String, u64)>,
    latency_pending: bool,
    address: Option<Value>,
    address_pending: bool,
    address_failed: bool,
    address_visible: bool,
    range: usize,
    traffic: Arc<Traffic>,
    chart_bounds: Rc<Cell<Bounds<Pixels>>>,
    chart_sample: Option<Sample>,
    chart_tooltip: design::PointerTooltip,
    _clock: Option<Task<()>>,
    _traffic: Option<Task<()>>,
    _activation: Subscription,
}

impl Home {
    pub fn new(
        client: Client,
        locale: Locale,
        palette: Palette,
        private: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let client_for_layout = client.clone();
        let view = Self {
            client,
            locale,
            palette,
            private,
            profile: None,
            map: None,
            map_events: None,
            globe: false,
            projection_saving: false,
            origin: None,
            profiles: None,
            layout: Layout::default(),
            layout_loaded: false,
            layout_pending: false,
            layout_previous: None,
            layout_preview: None,
            layout_editor: None,
            layout_subscription: None,
            profile_subscription: None,
            active: false,
            busy: None,
            connecting: false,
            refreshing: false,
            mutations: 0,
            refresh_pending: false,
            error: None,
            dialog: None,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            restore_focus: None,
            sampled_at: Instant::now(),
            latency: None,
            latency_pending: false,
            address: None,
            address_pending: false,
            address_failed: false,
            address_visible: false,
            range: 0,
            traffic: Arc::new(Traffic::default()),
            chart_bounds: Rc::new(Cell::new(Bounds::default())),
            chart_sample: None,
            chart_tooltip: design::PointerTooltip::default(),
            _clock: None,
            _traffic: None,
            _activation: cx.observe_window_activation(window, |view, window, cx| {
                if !window.is_window_active() && view.address_visible {
                    view.address_visible = false;
                    cx.notify();
                }
            }),
        };
        cx.spawn(async move |view, cx| {
            let result = client_for_layout
                .run(|client| {
                    Ok((
                        home_layout::load(client),
                        route_map::load_projection(client),
                    ))
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.layout_loaded = true;
                match result {
                    Ok((layout, globe)) => {
                        view.globe = globe;
                        match layout {
                            Ok(layout) => view.layout = layout,
                            Err(error) => view.error = Some(error),
                        }
                    }
                    Err(error) => view.error = Some(error),
                }
                view.schedule(cx);
                cx.notify();
            });
        })
        .detach();
        view
    }

    fn save_projection(&mut self, cx: &mut Context<Self>) {
        if self.projection_saving {
            return;
        }
        self.projection_saving = true;
        let globe = self.globe;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| route_map::save_projection(client, globe))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.projection_saving = false;
                if let Err(error) = result {
                    view.error = Some(error);
                    cx.notify();
                }
                if globe != view.globe {
                    view.save_projection(cx);
                }
            });
        })
        .detach();
    }

    pub fn appearance(&mut self, palette: Palette, locale: Locale, cx: &mut Context<Self>) {
        self.palette = palette;
        self.locale = locale;
        if let Some(map) = &self.map {
            map.update(cx, |map, cx| map.appearance(palette, locale, cx));
        }
        self.chart_tooltip.update(
            || self.chart_sample.map(Sample::tooltip).unwrap_or_default(),
            palette,
            locale,
            cx,
        );
        cx.notify();
    }

    pub fn active(&mut self, active: bool, cx: &mut Context<Self>) {
        self.active = active;
        if active {
            self.refresh(cx);
        } else {
            self._clock = None;
            self._traffic = None;
            self.set_chart_sample(None, cx);
            self.address_visible = false;
            self.dialog = None;
            self.restore_focus = None;
            self.profiles = None;
            self.profile_subscription = None;
            self.finish_layout(cx);
        }
    }

    pub fn privacy(&mut self, private: bool, cx: &mut Context<Self>) {
        self.private = private;
        if private {
            self.set_chart_sample(None, cx);
            self.address = None;
            self.origin = None;
            self.map = None;
            self.map_events = None;
            self.profiles = None;
            self.profile_subscription = None;
            self.finish_layout(cx);
            self.address_visible = false;
            self.dialog = None;
        }
        if !private && self.profile.as_ref().is_some_and(|profile| profile.empty) {
            cx.emit(HomeEvent::Empty);
        }
        self.schedule(cx);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        if self.refreshing || self.busy.is_some() {
            self.refresh_pending = true;
            return;
        }
        self.refreshing = true;
        let mutations = self.mutations;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(|client| commands::dispatch(Request::Load, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.refreshing = false;
                // A mutation's response is newer than a concurrently requested read.
                if view.mutations == mutations {
                    view.apply(result, false, cx);
                }
                view.refresh_if_needed(cx);
            });
        })
        .detach();
    }

    fn session(&self) -> Option<(u64, Phase, bool)> {
        let status = &self.profile.as_ref()?.status;
        Some((
            status["connectionId"].as_u64().unwrap_or_default(),
            Phase::read(&status["phase"]),
            status["blocked"].as_bool().unwrap_or_default(),
        ))
    }

    fn apply(&mut self, result: Result<Value, String>, close_dialog: bool, cx: &mut Context<Self>) {
        let before = self.session();
        match result.and_then(Profile::read) {
            Ok(profile) => {
                if !self.private && profile.empty {
                    cx.emit(HomeEvent::Empty);
                }
                self.profile = Some(profile);
                self.sampled_at = Instant::now();
                if close_dialog {
                    self.dialog = None;
                }
                if self.session() != before {
                    self.address_visible = false;
                    self.address = None;
                    self.address_failed = false;
                    self.traffic = Arc::new(Traffic::default());
                    self.set_chart_sample(None, cx);
                    self._traffic = None;
                }
                self.update_map(cx);
                self.schedule(cx);
            }
            Err(error) => {
                self.error = Some(error);
                self.update_map(cx);
            }
        }
        cx.notify();
    }

    fn refresh_if_needed(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_none() && std::mem::take(&mut self.refresh_pending) {
            self.refresh(cx);
        }
    }

    fn run(
        &mut self,
        request: Request,
        label: &'static str,
        close_dialog: bool,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.mutations = self.mutations.wrapping_add(1);
        self.busy = Some(label);
        self.error = None;
        self.connecting = matches!(&request, Request::Connect | Request::Resume);
        if self.connecting {
            self.update_map(cx);
        }
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| commands::dispatch(request, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = None;
                view.connecting = false;
                view.apply(result, close_dialog, cx);
                view.refresh_if_needed(cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        let Some(profile) = &self.profile else {
            return;
        };
        let phase = Phase::read(&profile.status["phase"]);
        let timed_pause = phase == Phase::Paused && profile.status["resumeAtMs"].is_number();
        let visible_clock = self.active && (phase == Phase::Connected || timed_pause);
        if visible_clock && self._clock.is_none() {
            self._clock = Some(cx.spawn(async move |view, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if view.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        } else if !visible_clock {
            self._clock = None;
        }

        if self.active
            && phase == Phase::Connected
            && !profile.preferences.ultra_low_usage
            && self.effective_layout().visible(Card::Traffic)
        {
            if self._traffic.is_none() {
                let client = self.client.clone();
                let range = ["1m", "5m", "session"][self.range];
                self._traffic = Some(cx.spawn(async move |view, cx| {
                    loop {
                        let data = client
                            .run(move |client| {
                                commands::traffic_history(Some(range.to_owned()), client)
                            })
                            .await;
                        if view
                            .update(cx, |view, cx| {
                                if let Ok(data) = data.and_then(|value| {
                                    serde_json::from_value(value).map_err(|error| error.to_string())
                                }) {
                                    view.traffic = Arc::new(data);
                                    cx.notify();
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                        cx.background_executor().timer(Duration::from_secs(2)).await;
                    }
                }));
            }
        } else {
            self._traffic = None;
        }
    }

    fn ping(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self
            .profile
            .as_ref()
            .and_then(|profile| profile.server.as_ref())
            .and_then(|server| server["id"].as_str())
            .map(str::to_owned)
        else {
            return;
        };
        self.latency_pending = true;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let request_id = id.clone();
            let result = client
                .run(move |client| commands::ping(request_id, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.latency_pending = false;
                match result {
                    Ok(delay) => view.latency = Some((id, delay)),
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn lookup(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        if session.2 || session.1 == Phase::Reconnecting || self.private || self.address_pending {
            return;
        }
        self.address_visible = false;
        self.address_pending = true;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(commands::public_ip).await;
            let _ = view.update(cx, |view, cx| {
                view.address_pending = false;
                if view.active && !view.private && view.session() == Some(session) {
                    let result = result
                        .ok()
                        .filter(|value| value["vpn"] == (session.1 == Phase::Connected));
                    view.address_failed = result.is_none();
                    if session.1 != Phase::Connected {
                        view.origin = result
                            .as_ref()
                            .and_then(|value| value["country"].as_str())
                            .map(str::to_owned);
                    }
                    view.address = result;
                    view.update_map(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn update_map(&self, cx: &mut Context<Self>) {
        if self.private {
            return;
        }
        let (Some(map), Some(profile)) = (&self.map, &self.profile) else {
            return;
        };
        let phase = Phase::read(&profile.status["phase"]);
        let fallback = profile
            .server
            .as_ref()
            .and_then(|server| server["name"].as_str())
            .and_then(crate::servers::country_code);
        let live = matches!(
            phase,
            Phase::Connected | Phase::Paused | Phase::Reconnecting
        );
        let to = if live && !self.connecting {
            self.address
                .as_ref()
                .and_then(|value| value["country"].as_str())
                .or(fallback)
        } else {
            fallback
        };
        let route = MapRoute {
            from: self.origin.clone(),
            to: to.map(str::to_owned),
            active: live || self.connecting,
            paused: phase == Phase::Paused && !self.connecting,
            failed: (phase == Phase::Failed && !self.connecting)
                || profile.status["blocked"] == true,
            connecting: self.connecting,
            reconnecting: phase == Phase::Reconnecting && !self.connecting,
            motion: !profile.preferences.ultra_low_usage,
        };
        map.update(cx, |view, cx| view.update_route(route, cx));
    }

    fn mode(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(profile) = &self.profile else {
            return;
        };
        let mut preferences = profile.preferences.clone();
        preferences.tun = index == 0;
        preferences.vpn_bridge = false;
        preferences.system_proxy = index == 2;
        preferences.local_lan &= index != 2;
        self.run(
            Request::Configure { preferences },
            "Applying settings…",
            false,
            cx,
        );
    }

    fn modal(
        &mut self,
        dialog: Dialog,
        from: usize,
        focus: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.restore_focus = Some(from);
        self.dialog = Some(dialog);
        self.error = None;
        self.focus[focus].focus(window, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        if let Some(index) = self.restore_focus.take() {
            self.focus[index].focus(window, cx);
        }
        cx.notify();
    }

    fn effective_layout(&self) -> Layout {
        self.layout_preview.unwrap_or(self.layout)
    }

    fn finish_layout(&mut self, cx: &mut Context<Self>) {
        self.layout_editor = None;
        self.layout_subscription = None;
        self.layout_preview = None;
        self.layout_previous = None;
        self.schedule(cx);
    }

    fn customize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layout = self.effective_layout();
        if self.private || !self.layout_loaded || self.layout_pending {
            return;
        }
        let view = cx.new(|cx| Editor::new(layout, self.locale, self.palette, window, cx));
        self.layout_preview = None;
        self.schedule(cx);
        self.layout_subscription = Some(cx.subscribe(&view, |home, _, event: &EditorEvent, cx| {
            home.layout_editor = None;
            home.layout_subscription = None;
            match event {
                EditorEvent::Close => home.restore_focus = Some(29),
                EditorEvent::Preview(layout) => {
                    home.layout_preview = Some(*layout);
                    home.restore_focus = Some(30);
                }
                EditorEvent::Save(layout) => home.commit_layout(*layout, true, cx),
            }
            home.schedule(cx);
            cx.notify();
        }));
        self.layout_editor = Some(view);
        cx.notify();
    }

    fn commit_layout(&mut self, layout: Layout, keep_undo: bool, cx: &mut Context<Self>) {
        if self.layout_pending {
            return;
        }
        self.layout_pending = true;
        let client = self.client.clone();
        let prior = self.layout;
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| home_layout::save(layout, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.layout_pending = false;
                match result {
                    Ok(()) => {
                        view.layout = layout;
                        view.layout_previous =
                            (keep_undo && view.active && !view.private).then_some(prior);
                    }
                    Err(error) => view.error = Some(error),
                }
                view.layout_preview = None;
                view.restore_focus = Some(29);
                view.schedule(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn profiles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view =
            cx.new(|cx| Profiles::new(self.client.clone(), self.locale, self.palette, window, cx));
        self.profile_subscription =
            Some(cx.subscribe(&view, |home, _, event: &ProfileEvent, cx| {
                home.profiles = None;
                home.profile_subscription = None;
                home.restore_focus = Some(27);
                if matches!(event, ProfileEvent::Applied) {
                    home.refresh(cx);
                }
                cx.notify();
            }));
        self.profiles = Some(view);
        cx.notify();
    }

    pub fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fields = std::array::from_fn(|i| {
            cx.new(|cx| {
                let field = TextInput::new(
                    self.locale.text(IMPORT_HINTS[i]),
                    "".into(),
                    self.palette,
                    cx,
                );
                match i {
                    0 => field.multiline(),
                    2 | 7 => field.secret(),
                    _ => field,
                }
            })
        });
        let focus = fields[0].focus_handle(cx);
        let observer = cx.subscribe(&fields[0], |_, _, _: &design::input::TextChanged, cx| {
            cx.notify();
        });
        self.modal(
            Dialog::Import(Box::new(ImportForm {
                fields,
                manual: false,
                proxy: ProxyKind::Socks,
                picking: false,
                _input: observer,
            })),
            0,
            14,
            window,
            cx,
        );
        focus.focus(window, cx);
    }

    fn pick_config(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Import(form)) = &mut self.dialog else {
            return;
        };
        if form.manual || form.picking {
            return;
        }
        form.picking = true;
        self.error = None;
        let target = form.fields[0].clone();
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.locale.text("Open file")),
        });
        cx.spawn(async move |view, cx| {
            let result = match prompt.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => {
                        cx.background_executor()
                            .spawn(async move {
                                let file =
                                    std::fs::File::open(path).map_err(|error| error.to_string())?;
                                let mut data = Vec::new();
                                file.take(4_000_001)
                                    .read_to_end(&mut data)
                                    .map_err(|error| error.to_string())?;
                                if data.len() > 4_000_000 {
                                    return Err("File must be smaller than 4 MB.".to_owned());
                                }
                                Ok(Some(String::from_utf8_lossy(&data).into_owned()))
                            })
                            .await
                    }
                    None => Ok(None),
                },
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = view.update(cx, |view, cx| {
                if let Some(Dialog::Import(form)) = &mut view.dialog {
                    if form.fields[0].entity_id() != target.entity_id() {
                        return;
                    }
                    form.picking = false;
                    match result {
                        Ok(Some(data)) => {
                            target.update(cx, |field, cx| field.set_value(data.into(), cx))
                        }
                        Ok(None) => {}
                        Err(error) => view.error = Some(error),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn submit_import(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Import(form)) = &self.dialog else {
            return;
        };
        if self.private || form.picking || self.busy.is_some() {
            return;
        }
        let [source, group, pin, name, host, port, user, password] =
            form.fields.each_ref().map(|field| field.read(cx).value());
        let text = if form.manual {
            match form.proxy.link(name, host, port, user, password) {
                Ok(link) => link,
                Err(error) => {
                    self.error = Some(error);
                    cx.notify();
                    return;
                }
            }
        } else {
            source.to_owned()
        };
        if text.trim().is_empty() {
            return;
        }
        let password =
            (!form.manual && text.trim_start().starts_with("kadooberry://v1/") && !pin.is_empty())
                .then(|| pin.to_owned());
        let group = group.to_owned();
        self.run(
            Request::Import {
                text,
                group,
                password,
            },
            "Importing…",
            true,
            cx,
        );
    }

    fn lan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal(Dialog::Lan(None), 6, 14, window, cx);
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(commands::lan_info).await;
            let _ = view.update(cx, |view, cx| {
                if let Some(Dialog::Lan(value)) = &mut view.dialog {
                    match result {
                        Ok(result) => *value = Some(result),
                        Err(error) => view.error = Some(error),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn button(
        &self,
        i: usize,
        label: &str,
        icon: Option<&str>,
        style: Button,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        const IDS: [&str; 40] = [
            "power",
            "alternate",
            "mode-tun",
            "mode-local",
            "mode-system",
            "test-latency",
            "lan",
            "server",
            "address-visibility",
            "address-refresh",
            "range-minute",
            "range-five",
            "range-session",
            "leak",
            "close",
            "option-first",
            "option-second",
            "option-third",
            "option-fourth",
            "import",
            "import-text",
            "import-proxy",
            "import-socks",
            "import-http",
            "import-https",
            "import-file",
            "import-cancel",
            "profiles",
            "server-shortcut",
            "customize",
            "layout-edit",
            "layout-cancel",
            "layout-save",
            "layout-undo",
            "home-tools-servers",
            "home-tools-profiles",
            "home-tools-import",
            "home-tools-activity",
            "home-open-budget",
            "home-mini",
        ];
        let mut element = design::button(
            IDS[i],
            self.locale.text(label),
            self.palette,
            style,
            &self.focus[i],
            selected,
            disabled,
        );
        if let Some(icon) = icon {
            element = element
                .gap(px(8.))
                .when(!self.locale.rtl(), |row| row.flex_row_reverse())
                .child(design::icon(
                    icon,
                    self.locale,
                    17.,
                    if matches!(style, Button::Primary) {
                        self.palette.on_primary
                    } else {
                        self.palette.primary
                    },
                ));
        }
        let target = cx.weak_entity();
        design::activate(element, disabled, move |window, cx| {
            let _ = target.update(cx, |view, cx| action(view, window, cx));
        })
    }

    fn metric(&self, icon: &str, label: &str, value: SharedString) -> Div {
        let l = self.locale;
        let p = self.palette;
        l.row()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex_none()
                    .size(px(38.))
                    .rounded(px(11.))
                    .bg(rgb(p.tonal))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(design::icon(icon, l, 19., p.primary)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(gpui::rems((12.5) / 16.))
                            .text_color(rgb(p.muted))
                            .child(l.text(label)),
                    )
                    .child(
                        div()
                            .text_size(gpui::rems((20.) / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(value),
                    ),
            )
    }

    fn controls(&self, profile: &Profile, cx: &Context<Self>) -> Div {
        let l = self.locale;
        let p = self.palette;
        let phase = Phase::read(&profile.status["phase"]);
        let blocked = profile.status["blocked"] == true;
        let server = profile
            .server
            .as_ref()
            .and_then(|value| value["name"].as_str());
        let busy = self.busy.is_some();
        let subtitle = match phase {
            Phase::Paused => l.text("Traffic can now go directly."),
            Phase::Reconnecting if blocked => l.text("Kill Switch is holding traffic back."),
            Phase::Reconnecting => l.text("Trying to restore the VPN."),
            _ if blocked => l.text("Kill Switch is blocking the internet."),
            Phase::Failed => l.text("Open the activity log for details."),
            Phase::Connected => server.unwrap_or_default().to_owned().into(),
            _ if server.is_some() => l.text("Ready to connect"),
            _ => l.text("Add your first server to get started."),
        };
        let (primary, icon) = match phase {
            Phase::Connected | Phase::Reconnecting => ("Disconnect", "power"),
            Phase::Paused => ("Resume", "play"),
            _ if server.is_some() => ("Connect", "power"),
            _ => ("Import server", "plus"),
        };
        let mut actions = l.row().flex_wrap();
        if !self.private || primary != "Import server" {
            actions = actions.child(self.button(
                0,
                primary,
                Some(icon),
                Button::Primary,
                false,
                busy,
                cx,
                move |view, window, cx| match primary {
                    "Connect" => view.run(Request::Connect, "Connecting…", false, cx),
                    "Disconnect" => view.run(Request::Disconnect, "Disconnecting…", false, cx),
                    "Resume" => view.run(Request::Resume, "Connecting…", false, cx),
                    _ => view.import(window, cx),
                },
            ));
        }
        if phase == Phase::Connected {
            actions = actions.child(self.button(
                1,
                "Pause",
                Some("pause"),
                Button::Secondary,
                false,
                busy,
                cx,
                |view, window, cx| view.modal(Dialog::Pause, 1, 15, window, cx),
            ));
        } else if phase == Phase::Paused || (blocked && phase != Phase::Reconnecting) {
            actions = actions.child(self.button(
                1,
                "Disconnect",
                Some("power"),
                Button::Secondary,
                false,
                busy,
                cx,
                |view, _, cx| view.run(Request::Disconnect, "Disconnecting…", false, cx),
            ));
        }
        div()
            .flex()
            .flex_col()
            .min_h(px(224.))
            .p(px(24.))
            .justify_center()
            .gap(px(8.))
            .child(
                l.typography(div(), 38., 1.14, FontWeight::BOLD)
                    .child(l.text(self.busy.unwrap_or(phase.title()))),
            )
            .when(!self.private, |card| {
                card.child(div().text_color(rgb(p.muted)).child(subtitle))
            })
            .child(actions.mt(px(8.)))
    }

    fn sample_at(&self, position: Point<Pixels>, span: u64) -> Option<Sample> {
        let bounds = self.chart_bounds.get();
        let width = f32::from(bounds.size.width);
        if width <= 0. {
            return None;
        }
        let fraction = f32::from(position.x - bounds.origin.x) / width;
        self.traffic.nearest_sample(fraction, span)
    }

    fn set_chart_sample(&mut self, sample: Option<Sample>, cx: &mut Context<Self>) {
        if self.chart_sample != sample {
            self.chart_sample = sample;
            self.chart_tooltip.update(
                || sample.map(Sample::tooltip).unwrap_or_default(),
                self.palette,
                self.locale,
                cx,
            );
        }
    }

    fn meter(&self, cx: &Context<Self>) -> Div {
        let l = self.locale;
        let p = self.palette;
        let series = self.traffic.clone();
        let span = [60_000, 300_000, 0][self.range];
        let last = series.points.last();
        let rates = l
            .row()
            .child(
                div()
                    .text_color(rgb(p.good))
                    .child(l.text("↓ Download"))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(last.map_or("—".into(), |s| speed(s.down_bps))),
                    ),
            )
            .child(
                div()
                    .text_color(rgb(p.primary))
                    .child(l.text("↑ Upload"))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(last.map_or("—".into(), |s| speed(s.up_bps))),
                    ),
            );
        let tabs = ["1m", "5m", "Session"].into_iter().enumerate().fold(
            design::tabs(p, l),
            |row, (i, title)| {
                row.child(self.button(
                    10 + i,
                    title,
                    None,
                    Button::Tab,
                    self.range == i,
                    false,
                    cx,
                    move |view, _, cx| {
                        if view.range != i {
                            view.range = i;
                            view.set_chart_sample(None, cx);
                            view._traffic = None;
                            view.schedule(cx);
                        }
                    },
                ))
            },
        );
        let totals = format!(
            "{} · ↓ {}  ↑ {}",
            l.text("Session"),
            bytes(series.total_down_bytes),
            bytes(series.total_up_bytes)
        );
        let peaks = if last.is_some() {
            format!(
                "{} · ↓ {}  ↑ {}",
                l.text("Peak"),
                speed(series.peak_down_bps),
                speed(series.peak_up_bps)
            )
        } else {
            l.text("Waiting for traffic").to_string()
        };
        let bounds = self.chart_bounds.clone();
        let target = cx.weak_entity();
        let has_samples = last.is_some();
        let chart = div()
            .id("traffic-chart")
            .relative()
            .w_full()
            .h(px(100.))
            .overflow_hidden()
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                let sample = view.sample_at(event.position, span);
                view.set_chart_sample(sample, cx);
            }))
            .on_hover(cx.listener(|view, over: &bool, _, cx| {
                if !over {
                    view.set_chart_sample(None, cx);
                }
            }))
            .when(has_samples, |chart| {
                chart.tooltip(move |window, cx| {
                    let cursor = window.mouse_position();
                    target
                        .update(cx, |view, cx| {
                            let sample = view.sample_at(cursor, span);
                            view.chart_sample = sample;
                            view.chart_tooltip.show(
                                sample.map(Sample::tooltip).unwrap_or_default(),
                                view.palette,
                                view.locale,
                                cx,
                            )
                        })
                        .unwrap_or_else(|_| cx.new(|_| design::Tooltip("".into(), p, l)).into())
                })
            })
            .child(
                canvas(
                    move |position, _, _| bounds.set(position),
                    move |position, _, window, _| paint_traffic(position, &series, span, p, window),
                )
                .size_full(),
            );
        design::card(p)
            .gap(px(10.))
            .child(
                l.row()
                    .justify_between()
                    .flex_wrap()
                    .child(rates)
                    .child(tabs),
            )
            .child(chart)
            .child(
                l.row()
                    .justify_between()
                    .text_size(gpui::rems((12.) / 16.))
                    .text_color(rgb(p.muted))
                    .child(totals)
                    .child(peaks),
            )
    }
}

fn bytes(value: u64) -> String {
    let mut amount = value as f64;
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut index = 0;
    while amount >= 1024. && index + 1 < units.len() {
        amount /= 1024.;
        index += 1;
    }
    if index == 0 {
        format!("{value} B")
    } else {
        format!("{amount:.1} {}", units[index])
    }
}

fn speed(value: u64) -> String {
    format!("{}/s", bytes(value))
}

fn clock(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn paint_traffic(
    bounds: Bounds<Pixels>,
    series: &Traffic,
    span: u64,
    p: Palette,
    window: &mut Window,
) {
    if bounds.size.width <= px(0.) {
        return;
    }
    for i in 0..4 {
        let y = bounds.origin.y + px(4.) + (bounds.size.height - px(8.)) * (i as f32 / 3.);
        let mut path = PathBuilder::stroke(px(1.));
        path.move_to(point(bounds.origin.x, y));
        path.line_to(point(bounds.origin.x + bounds.size.width, y));
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(p.line));
        }
    }
    let Some(last) = series.points.last() else {
        return;
    };
    let span = series.span(span);
    let peak = series.peak_up_bps.max(series.peak_down_bps).max(1) as f32;
    for (down, color) in [(true, p.good), (false, p.primary)] {
        let mut line = PathBuilder::stroke(px(2.));
        let mut area = PathBuilder::fill();
        let mut first_x = bounds.origin.x;
        let mut previous: Option<Point<Pixels>> = None;
        for sample in &series.points {
            let offset =
                (last.ts_ms.saturating_sub(sample.ts_ms) as f32 / span as f32).clamp(0., 1.);
            let rate = (if down { sample.down_bps } else { sample.up_bps }) as f32 / peak;
            let location = point(
                bounds.origin.x + bounds.size.width * (1. - offset),
                bounds.origin.y + bounds.size.height
                    - px(4.)
                    - (bounds.size.height - px(10.)) * rate,
            );
            if let Some(before) = previous {
                let midpoint = before.x + (location.x - before.x) * 0.5;
                let start_control = point(midpoint, before.y);
                let end_control = point(midpoint, location.y);
                line.cubic_bezier_to(location, start_control, end_control);
                area.cubic_bezier_to(location, start_control, end_control);
            } else {
                first_x = location.x;
                line.move_to(location);
                area.move_to(location);
            }
            previous = Some(location);
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, rgb(color));
        }
        if let Some(last) = previous.filter(|last| last.x > first_x) {
            let bottom = bounds.origin.y + bounds.size.height;
            area.line_to(point(last.x, bottom));
            area.line_to(point(first_x, bottom));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(
                    path,
                    linear_gradient(
                        180.,
                        linear_color_stop(rgba((color << 8) | 0x35), 0.),
                        linear_color_stop(rgba((color << 8) | 0x04), 1.),
                    ),
                );
            }
        }
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let l = self.locale;
        if self.dialog.is_none() {
            if let Some(index) = self.restore_focus.take() {
                let focus = self.focus[index].clone();
                window.on_next_frame(move |window, cx| focus.focus(window, cx));
            }
        }
        let mut content = div()
            .id("home-content")
            .size_full()
            .overflow_y_scroll()
            .px(design::page_inset(window))
            .pt(px(26.))
            .pb(px(40.))
            .flex()
            .flex_col()
            .gap(px(15.));
        let modal_open = self.dialog.is_some();
        let layout = self.effective_layout();
        if !self.private && self.layout_loaded && layout.map && self.map.is_none() {
            let map = cx.new(|cx| RouteMap::new(l, p, self.globe, window, cx));
            self.map_events = Some(cx.subscribe(
                &map,
                |home, _, changed: &ProjectionChanged, cx| {
                    home.globe = changed.0;
                    home.save_projection(cx);
                },
            ));
            self.map = Some(map);
            self.update_map(cx);
        }
        let Some(profile) = self.profile.as_ref() else {
            return div().size_full().child(
                content.child(l.text(self.error.as_deref().unwrap_or("Loading desktop settings…"))),
            );
        };
        let phase = Phase::read(&profile.status["phase"]);
        let connected = phase == Phase::Connected;
        let blocked = profile.status["blocked"] == true;
        let private = self.private;
        let prefs = &profile.preferences;
        let elapsed_since = self.sampled_at.elapsed().as_secs();
        let elapsed = profile.status["elapsed"].as_u64().unwrap_or_default()
            + if connected { elapsed_since } else { 0 };
        let pause = profile.status["pauseRemainingSec"]
            .as_u64()
            .unwrap_or_default()
            .saturating_sub(elapsed_since);
        let live_controls = self.busy.is_some()
            || blocked
            || matches!(
                phase,
                Phase::Connected | Phase::Paused | Phase::Reconnecting
            );
        let ping = match &self.latency {
            Some((id, delay))
                if profile
                    .server
                    .as_ref()
                    .is_some_and(|server| server["id"] == id.as_str()) =>
            {
                format!("{delay} ms")
            }
            _ => "— ms".to_owned(),
        };
        let ping = if self.latency_pending {
            l.text("Checking…")
        } else {
            ping.into()
        };
        content = content
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 26., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Home")),
                    )
                    .when(!private, |header| {
                        header.child(
                            l.row()
                                .child(self.button(
                                    29,
                                    "Customize home",
                                    Some("tune"),
                                    Button::Plain,
                                    false,
                                    !self.layout_loaded || self.layout_pending,
                                    cx,
                                    Home::customize,
                                ))
                                .child(
                                    self.button(
                                        39,
                                        "",
                                        Some("mini"),
                                        Button::Plain,
                                        false,
                                        false,
                                        cx,
                                        |_, _, cx| cx.emit(HomeEvent::Mini),
                                    )
                                    .tooltip(move |_, cx| {
                                        cx.new(|_| {
                                            design::Tooltip(l.text("Floating dashboard"), p, l)
                                        })
                                        .into()
                                    }),
                                )
                                .when(!p.simple, |tools| {
                                    tools.child(self.button(
                                        27,
                                        "Profiles",
                                        Some("profiles"),
                                        Button::Secondary,
                                        false,
                                        self.busy.is_some(),
                                        cx,
                                        Home::profiles,
                                    ))
                                })
                                .child(self.button(
                                    7,
                                    "Import",
                                    Some("plus"),
                                    Button::Secondary,
                                    false,
                                    self.busy.is_some(),
                                    cx,
                                    Home::import,
                                )),
                        )
                    }),
            )
            .children(crate::guide::banner(cx))
            .when(self.layout_preview.is_some(), |content| {
                content.child(
                    l.row()
                        .justify_end()
                        .flex_wrap()
                        .child(self.button(
                            30,
                            "Back to editor",
                            None,
                            Button::Secondary,
                            false,
                            self.layout_pending,
                            cx,
                            Home::customize,
                        ))
                        .child(self.button(
                            31,
                            "Cancel",
                            None,
                            Button::Plain,
                            false,
                            self.layout_pending,
                            cx,
                            |view, _, cx| {
                                view.layout_preview = None;
                                view.schedule(cx);
                                view.restore_focus = Some(29);
                                cx.notify();
                            },
                        ))
                        .child(self.button(
                            32,
                            "Save",
                            None,
                            Button::Primary,
                            false,
                            self.layout_pending,
                            cx,
                            |view, _, cx| {
                                if let Some(layout) = view.layout_preview {
                                    view.commit_layout(layout, true, cx);
                                }
                            },
                        )),
                )
            })
            .when(self.layout_previous.is_some() && !private, |content| {
                content.child(
                    l.row()
                        .justify_between()
                        .child(l.text("Home updated"))
                        .child(self.button(
                            33,
                            "Undo",
                            None,
                            Button::Plain,
                            false,
                            self.layout_pending,
                            cx,
                            |view, _, cx| {
                                if let Some(layout) = view.layout_previous {
                                    view.commit_layout(layout, false, cx);
                                }
                            },
                        )),
                )
            })
            .child(
                l.row()
                    .gap(px(0.))
                    .flex_none()
                    .rounded(px(22.))
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.surface))
                    .overflow_hidden()
                    .child(div().min_w_0().flex_1().child(self.controls(profile, cx)))
                    .children(
                        self.map
                            .clone()
                            .filter(|_| layout.map && !private)
                            .map(|map| div().w(relative(0.55)).min_w_0().p(px(10.)).child(map)),
                    ),
            );
        if profile.status["rulesPresent"] == false {
            content = content.child(
                design::card(p)
                    .text_color(rgb(p.danger))
                    .child(l.text("Kill Switch firewall rules are missing.")),
            );
        }
        if profile.status["resumeAtMs"].is_number() && phase == Phase::Paused {
            content = content.child(
                l.row()
                    .text_color(rgb(p.muted))
                    .child(l.text("Resuming in"))
                    .child(clock(pause)),
            );
        } else if prefs.ultra_low_usage {
            content = content.child(
                div()
                    .text_color(rgb(p.muted))
                    .child(l.text("Ultra Low Usage · Tests and data budgets are paused")),
            );
        }
        let mut cards: [Option<AnyElement>; 7] = std::array::from_fn(|_| None);
        cards[Card::Readings as usize] = Some(
            l.row()
                .child(design::card(p).flex_1().min_w_0().child(self.metric(
                    "clock",
                    "Session time",
                    clock(elapsed).into(),
                )))
                .child(
                    design::card(p).flex_1().min_w_0().child(
                        l.row()
                            .child(self.metric(
                                "signal",
                                if prefs.url_test {
                                    "URL latency"
                                } else {
                                    "TCP latency"
                                },
                                ping,
                            ))
                            .child(self.button(
                                5,
                                "Test latency",
                                Some("refresh"),
                                Button::Plain,
                                false,
                                self.latency_pending
                                    || prefs.ultra_low_usage
                                    || profile.server.is_none(),
                                cx,
                                |view, _, cx| view.ping(cx),
                            )),
                    ),
                )
                .into_any_element(),
        );
        if !private {
            let address = self
                .address
                .as_ref()
                .and_then(|result| result["ip"].as_str());
            let address_text = if self.address_pending {
                l.text("Checking…")
            } else if let Some(address) = address {
                if self.address_visible {
                    address.to_owned().into()
                } else {
                    "••••••••".into()
                }
            } else if self.address_failed {
                l.text("Unavailable")
            } else if blocked || phase == Phase::Reconnecting {
                l.text("Not connected")
            } else {
                l.text("Not checked")
            };
            cards[Card::Address as usize] = Some(
                design::card(p)
                    .child(
                        l.row()
                            .flex_wrap()
                            .child(self.metric(
                                "globe",
                                if connected {
                                    "VPN IP address"
                                } else {
                                    "Your IP address"
                                },
                                address_text,
                            ))
                            .children(
                                self.address
                                    .as_ref()
                                    .and_then(|value| value["country"].as_str())
                                    .map(|code| l.text(code)),
                            )
                            .child(self.button(
                                8,
                                if self.address_visible {
                                    "Hide IP address"
                                } else {
                                    "Show IP address"
                                },
                                Some(if self.address_visible {
                                    "eyeOff"
                                } else {
                                    "eye"
                                }),
                                Button::Plain,
                                self.address_visible,
                                address.is_none() || self.address_pending,
                                cx,
                                |view, _, cx| {
                                    view.address_visible = !view.address_visible;
                                    cx.notify();
                                },
                            ))
                            .child(self.button(
                                9,
                                "Look up IP address",
                                Some("refresh"),
                                Button::Plain,
                                false,
                                blocked || phase == Phase::Reconnecting || self.address_pending,
                                cx,
                                |view, _, cx| view.lookup(cx),
                            ))
                            .child(self.button(
                                13,
                                "Leak test",
                                Some("shield"),
                                Button::Secondary,
                                false,
                                !connected || self.busy.is_some(),
                                cx,
                                |_, _, cx| cx.emit(HomeEvent::Leak),
                            )),
                    )
                    .into_any_element(),
            );
        }
        if connected && !prefs.ultra_low_usage {
            cards[Card::Traffic as usize] = Some(self.meter(cx).into_any_element());
        }
        let server = profile
            .server
            .as_ref()
            .and_then(|value| value["name"].as_str());
        let server_detail = profile.server.as_ref().map(|value| {
            let protocol = value["protocol"]
                .as_str()
                .unwrap_or_default()
                .to_uppercase();
            let group = value["group"].as_str().unwrap_or_default();
            if group.is_empty() {
                protocol
            } else {
                format!("{protocol} · {group}")
            }
        });
        let server_card = design::card(p).child(
            l.row()
                .child(self.metric(
                    "globe",
                    "Server",
                    server.map_or_else(|| l.text("No server selected"), |s| s.to_owned().into()),
                ))
                .child(div().text_color(rgb(p.muted)).child(
                    server_detail.map_or_else(|| l.text("Choose a configuration"), Into::into),
                ))
                .child(self.button(
                    28,
                    "",
                    Some("arrow"),
                    Button::Plain,
                    false,
                    false,
                    cx,
                    |view, window, cx| {
                        if view
                            .profile
                            .as_ref()
                            .is_some_and(|profile| profile.server.is_some())
                        {
                            cx.emit(HomeEvent::Servers);
                        } else {
                            view.import(window, cx);
                        }
                    },
                )),
        );
        if !private {
            cards[Card::Server as usize] = Some(server_card.into_any_element());
            let mode = if prefs.tun {
                0
            } else if prefs.system_proxy {
                2
            } else {
                1
            };
            let proxy = !prefs.tun || prefs.tun_proxy;
            let lan = proxy
                && if prefs.tun {
                    prefs.tun_lan
                } else {
                    prefs.local_lan
                };
            let mode_help = if prefs.tun {
                l.text("Device traffic via TUN · Administrator access required")
            } else if lan {
                l.text("LAN sharing on")
            } else {
                l.text("This device only")
            };
            let options = [
                ("TUN", "shield"),
                ("Local proxy", "router"),
                ("System proxy", "settings"),
            ]
            .into_iter()
            .enumerate()
            .fold(design::tabs(p, l).flex_wrap(), |row, (i, (label, icon))| {
                row.child(self.button(
                    2 + i,
                    label,
                    Some(icon),
                    Button::Tab,
                    mode == i,
                    live_controls,
                    cx,
                    move |view, _, cx| view.mode(i, cx),
                ))
            });
            cards[Card::Mode as usize] = Some(
                design::card(p)
                    .gap(px(8.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(l.text("Connection mode")),
                    )
                    .child(options)
                    .child(
                        l.row()
                            .justify_between()
                            .flex_wrap()
                            .child(div().text_color(rgb(p.muted)).child(mode_help).when(
                                proxy,
                                |el| {
                                    el.child(format!(
                                        " · SOCKS5 {} · HTTP {}",
                                        prefs.port,
                                        u32::from(prefs.port) + 1
                                    ))
                                },
                            ))
                            .when(lan, |row| {
                                row.child(self.button(
                                    6,
                                    "LAN details",
                                    None,
                                    Button::Plain,
                                    false,
                                    false,
                                    cx,
                                    Home::lan,
                                ))
                            }),
                    )
                    .into_any_element(),
            );
        }
        if !private && layout.visible(Card::Tools) {
            cards[Card::Tools as usize] = Some(
                l.row()
                    .flex_wrap()
                    .child(self.button(
                        34,
                        "Servers",
                        None,
                        Button::Secondary,
                        false,
                        false,
                        cx,
                        |_, _, cx| cx.emit(HomeEvent::Servers),
                    ))
                    .child(self.button(
                        35,
                        "Profiles",
                        None,
                        Button::Secondary,
                        false,
                        false,
                        cx,
                        Home::profiles,
                    ))
                    .child(self.button(
                        36,
                        "Import",
                        None,
                        Button::Secondary,
                        false,
                        self.busy.is_some(),
                        cx,
                        Home::import,
                    ))
                    .child(self.button(
                        37,
                        "Activity",
                        None,
                        Button::Secondary,
                        false,
                        false,
                        cx,
                        |_, _, cx| cx.emit(HomeEvent::Activity),
                    ))
                    .into_any_element(),
            );
        }
        if !private && !prefs.ultra_low_usage && profile.budget["enabled"] == true {
            if let Some(id) = profile
                .server
                .as_ref()
                .and_then(|server| server["id"].as_str())
                .map(str::to_owned)
            {
                let used = profile.budget["usedBytes"].as_u64().unwrap_or_default();
                let limit = profile.budget["limitBytes"].as_u64().unwrap_or_default();
                let percent = (u128::from(used) * 100 / u128::from(limit.max(1))).min(100);
                let label = format!(
                    "{} · {} / {} · {percent}%",
                    l.text("Data budget"),
                    bytes(used),
                    bytes(limit)
                );
                let target = cx.weak_entity();
                let control = design::button(
                    "home-open-budget",
                    label.into(),
                    p,
                    Button::Secondary,
                    &self.focus[38],
                    false,
                    false,
                )
                .w_full()
                .justify_between()
                .text_color(rgb(if percent >= 80 { p.warn } else { p.text }))
                .child(design::icon("arrow", l, 16., p.muted));
                cards[Card::Budget as usize] = Some(
                    design::activate(control, false, move |_, cx| {
                        let _ = target.update(cx, |_, cx| cx.emit(HomeEvent::Budget(id.clone())));
                    })
                    .into_any_element(),
                );
            }
        }
        for card in layout.cards {
            if card.visible {
                if let Some(element) = cards[card.id as usize].take() {
                    content = content.child(element);
                }
            }
        }
        if !modal_open {
            if let Some(error) = &self.error {
                content = content.child(div().text_color(rgb(p.danger)).child(l.text(error)));
            }
        }
        let mut root = div().relative().size_full().child(content);
        if let Some(dialog) = &self.dialog {
            let (title, detail) = match dialog {
                Dialog::Pause => (
                    "Pause connection",
                    "Traffic can go directly while paused. Choose when to resume.",
                ),
                Dialog::Lan(_) => (
                    "LAN proxy",
                    if connected {
                        "Use these endpoints on your local network."
                    } else {
                        "Connect first to use these endpoints."
                    },
                ),
                Dialog::Import(_) => (
                    "Import servers",
                    "Paste share links, HTTP or SOCKS proxy links, an HTTPS subscription URL, Xray or sing-box JSON, Clash YAML, or a WireGuard file.",
                ),
            };
            let mut panel = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    l.row()
                        .justify_between()
                        .child(
                            l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                                .child(l.text(title)),
                        )
                        .child(self.button(
                            14,
                            "Close",
                            None,
                            Button::Plain,
                            false,
                            self.busy.is_some(),
                            cx,
                            Home::close,
                        )),
                )
                .child(div().text_color(rgb(p.muted)).child(l.text(detail)));
            match dialog {
                Dialog::Pause => {
                    for (i, (minutes, label)) in [
                        (5, "5 minutes"),
                        (15, "15 minutes"),
                        (30, "30 minutes"),
                        (0, "Until I resume"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        panel = panel.child(self.button(
                            15 + i,
                            label,
                            None,
                            Button::Secondary,
                            false,
                            self.busy.is_some(),
                            cx,
                            move |view, _, cx| {
                                view.run(
                                    if minutes == 0 {
                                        Request::Pause
                                    } else {
                                        Request::PauseFor { minutes }
                                    },
                                    "Pausing…",
                                    true,
                                    cx,
                                )
                            },
                        ));
                    }
                }
                Dialog::Lan(addresses) => {
                    if let Some(addresses) = addresses {
                        for (i, (label, key)) in [("SOCKS5", "socksUrl"), ("HTTP", "httpUrl")]
                            .into_iter()
                            .enumerate()
                        {
                            if let Some(url) = addresses[key].as_str().map(str::to_owned) {
                                panel = panel.child(
                                    l.row()
                                        .justify_between()
                                        .child(div().child(label).child(
                                            div().text_color(rgb(p.muted)).child(url.clone()),
                                        ))
                                        .child(self.button(
                                            15 + i,
                                            "Copy",
                                            Some("copy"),
                                            Button::Secondary,
                                            false,
                                            false,
                                            cx,
                                            move |view, window, cx| {
                                                cx.write_clipboard(
                                                    ClipboardKind::Standard,
                                                    ClipboardItem::new_string(url.clone()),
                                                );
                                                view.close(window, cx);
                                            },
                                        )),
                                );
                            }
                        }
                    }
                }
                Dialog::Import(form) => {
                    let locked = self.busy.is_some() || form.picking;
                    panel = panel.child(
                        design::tabs(p, l)
                            .child(self.button(
                                20,
                                "Links or file",
                                None,
                                Button::Tab,
                                !form.manual,
                                locked,
                                cx,
                                |view, _, cx| {
                                    if let Some(Dialog::Import(form)) = &mut view.dialog {
                                        form.manual = false;
                                        cx.notify();
                                    }
                                },
                            ))
                            .child(self.button(
                                21,
                                "Manual proxy",
                                None,
                                Button::Tab,
                                form.manual,
                                locked,
                                cx,
                                |view, _, cx| {
                                    if let Some(Dialog::Import(form)) = &mut view.dialog {
                                        form.manual = true;
                                        cx.notify();
                                    }
                                },
                            )),
                    );
                    if form.manual {
                        let mut options = design::tabs(p, l).flex_wrap();
                        for (i, kind, label) in [
                            (22, ProxyKind::Socks, "SOCKS5"),
                            (23, ProxyKind::Http, "HTTP"),
                            (24, ProxyKind::Https, "HTTPS (TLS to the proxy)"),
                        ] {
                            options = options.child(self.button(
                                i,
                                label,
                                None,
                                Button::Tab,
                                kind.scheme() == form.proxy.scheme(),
                                locked,
                                cx,
                                move |view, _, cx| {
                                    if let Some(Dialog::Import(form)) = &mut view.dialog {
                                        form.proxy = kind;
                                        cx.notify();
                                    }
                                },
                            ));
                        }
                        panel = panel.child(options);
                        for (i, label) in [
                            "Name (optional)",
                            "Host",
                            "Port",
                            "Username (optional)",
                            "Password (optional)",
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            panel = panel.child(
                                div().child(l.text(label)).child(form.fields[3 + i].clone()),
                            );
                        }
                    } else {
                        panel = panel.child(form.fields[0].clone());
                    }
                    panel = panel.child(form.fields[1].clone());
                    if !form.manual
                        && form.fields[0]
                            .read(cx)
                            .value()
                            .trim_start()
                            .starts_with("kadooberry://v1/")
                    {
                        panel = panel.child(form.fields[2].clone());
                    }
                    panel = panel.child(
                        l.row()
                            .justify_between()
                            .flex_wrap()
                            .when(!form.manual, |row| {
                                row.child(self.button(
                                    25,
                                    "Open file",
                                    Some("file"),
                                    Button::Plain,
                                    false,
                                    locked,
                                    cx,
                                    |view, _, cx| view.pick_config(cx),
                                ))
                            })
                            .child(self.button(
                                26,
                                "Cancel",
                                None,
                                Button::Plain,
                                false,
                                locked,
                                cx,
                                Home::close,
                            ))
                            .child(self.button(
                                19,
                                "Import",
                                Some("plus"),
                                Button::Primary,
                                false,
                                locked,
                                cx,
                                |view, _, cx| view.submit_import(cx),
                            )),
                    );
                }
            }
            if let Some(error) = &self.error {
                panel = panel.child(div().text_color(rgb(p.danger)).child(l.text(error)));
            }
            let focus: Vec<_> = match dialog {
                Dialog::Pause => self.focus[14..19].to_vec(),
                Dialog::Lan(_) => self.focus[14..17].to_vec(),
                Dialog::Import(form) => {
                    let mut focus = vec![
                        self.focus[14].clone(),
                        self.focus[20].clone(),
                        self.focus[21].clone(),
                    ];
                    if form.manual {
                        focus.extend(self.focus[22..25].iter().cloned());
                        focus.extend(form.fields[3..].iter().map(|field| field.focus_handle(cx)));
                    } else {
                        focus.push(form.fields[0].focus_handle(cx));
                    }
                    focus.push(form.fields[1].focus_handle(cx));
                    if !form.manual {
                        if form.fields[0]
                            .read(cx)
                            .value()
                            .trim_start()
                            .starts_with("kadooberry://v1/")
                        {
                            focus.push(form.fields[2].focus_handle(cx));
                        }
                        focus.push(self.focus[25].clone());
                    }
                    focus.extend([self.focus[26].clone(), self.focus[19].clone()]);
                    focus
                }
            };
            let busy = self.busy.is_some();
            root = root.child(design::sheet(p, l, panel).on_key_down(cx.listener(
                move |view, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && !busy {
                        view.close(window, cx);
                        cx.stop_propagation();
                    } else if event.keystroke.key == "tab" {
                        if !busy {
                            let index = focus.iter().position(|handle| handle.is_focused(window));
                            let next = if event.keystroke.modifiers.shift {
                                index.map_or(focus.len() - 1, |i| {
                                    (i + focus.len() - 1) % focus.len()
                                })
                            } else {
                                index.map_or(0, |i| (i + 1) % focus.len())
                            };
                            focus[next].focus(window, cx);
                        }
                        cx.stop_propagation();
                    }
                },
            )));
        }
        root.children(self.profiles.clone())
            .children(self.layout_editor.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{ProxyKind, Sample, Traffic, clock, speed};
    use serde_json::json;

    #[test]
    fn chart_hover_selects_the_closest_sample() {
        let series = Traffic {
            points: [5_000, 6_000, 8_000]
                .map(|ts_ms| Sample {
                    ts_ms,
                    down_bps: 0,
                    up_bps: 0,
                })
                .into(),
            ..Traffic::default()
        };
        assert_eq!(series.nearest_sample(0., 0).unwrap().ts_ms, 5_000);
        assert_eq!(series.nearest_sample(0.55, 0).unwrap().ts_ms, 6_000);
        assert_eq!(series.nearest_sample(1., 0).unwrap().ts_ms, 8_000);
        assert!(Traffic::default().nearest_sample(0.5, 0).is_none());
    }

    #[test]
    fn traffic_data_follows_backend_field_names() {
        let traffic: Traffic = serde_json::from_value(json!({
            "points":[{"tsMs": 2500, "upBps": 2048, "downBps": 1024}],
            "peakUpBps": 2048, "peakDownBps": 1024, "totalUpBytes": 4096, "totalDownBytes": 2048,
        }))
        .unwrap();
        assert_eq!(traffic.points[0].ts_ms, 2500);
        assert_eq!(speed(traffic.points[0].up_bps), "2.0 KB/s");
        assert_eq!(traffic.total_down_bytes, 2048);
        assert_eq!(clock(3603), "01:00:03");
    }

    #[test]
    fn manual_proxy_keeps_the_default_port_and_encodes_credentials() {
        let secure = ProxyKind::Https
            .link("Test box", "example.org", "443", "", "")
            .unwrap();
        assert_eq!(secure, "https://example.org:443#Test%20box");
        let socks = ProxyKind::Socks
            .link("", "[2001:db8::1]", "1080", "a@b", "p#q")
            .unwrap();
        assert_eq!(socks, "socks5://a%40b:p%23q@[2001:db8::1]:1080#");
        assert!(
            ProxyKind::Http
                .link("", "https://example.org", "3128", "", "")
                .is_err()
        );
    }
}
