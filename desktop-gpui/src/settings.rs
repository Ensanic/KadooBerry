//! Native settings backed by the same profile and validation used by the reference host.
use std::{
    collections::{BTreeSet, HashMap},
    time::{Duration, Instant},
};

use gpui::{prelude::*, *};
use kadooberry::{Client, DiscordSettings, Preferences, Request, commands};
use serde_json::Value;

use crate::appearance_preferences::AppearancePreferences;
use crate::design::{self, Button, Locale, Palette, input::TextInput};
use crate::display_settings::{self, DisplaySettings};
use crate::preview_updates::{self, PreviewUpdates};
use crate::schedule::{self, Schedule, ScheduleSheet};
use crate::settings_guard::{self, PinAction};
use crate::support::{self, Support};

pub enum SettingsEvent {
    ReplayGuide,
    Appearance(AppearancePreferences),
    Language(Option<Locale>),
    Schedule(Schedule),
}
impl EventEmitter<SettingsEvent> for Settings {}

#[derive(Clone, Copy)]
struct Switch {
    id: &'static str,
    label: &'static str,
    detail: &'static str,
    enabled: fn(&Preferences) -> bool,
    flip: fn(&mut Preferences),
}
macro_rules! switch {
    ($field:ident, $label:literal, $detail:literal) => {
        Switch {
            id: stringify!($field),
            label: $label,
            detail: $detail,
            enabled: |prefs| prefs.$field,
            flip: |prefs| prefs.$field = !prefs.$field,
        }
    };
}
const START: &[Switch] = &[
    switch!(auto_connect, "Connect when KadooBerry opens", ""),
    switch!(login, "Open at sign-in", ""),
    switch!(tray, "Keep running in the tray when closed", ""),
    switch!(tray_servers, "Quick server selection in the tray", ""),
];
const PROTECTION: &[Switch] = &[
    switch!(
        kill_switch,
        "Kill Switch",
        "If the VPN drops in TUN mode, holds back all internet traffic until it returns or you disconnect. Your local network stays available."
    ),
    switch!(
        auto_reconnect,
        "Auto Reconnect",
        "Checks that the server still answers and connects again if it stops. Ultra Low Usage pauses the checks."
    ),
];
const DATA: &[Switch] = &[
    switch!(
        ultra_low_usage,
        "Ultra Low Usage",
        "Pauses speed tracking, budgets, latency tests, failover and scheduled refresh. Changing this setting restarts an active connection."
    ),
    switch!(auto_failover, "Switch servers if the connection drops", ""),
];
const PROXY: &[Switch] = &[
    switch!(tun_proxy, "Run SOCKS5 and HTTP in TUN mode", ""),
    switch!(tun_lan, "Share TUN proxy on LAN", ""),
    switch!(local_lan, "Share in Local proxy mode", ""),
    switch!(
        system_proxy,
        "Use Windows system proxy in local proxy mode",
        ""
    ),
];
const NETWORK: &[Switch] = &[
    Switch {
        id: "vpn-doh",
        label: "DNS over HTTPS",
        detail: "For tunnel DNS only. Each resolver must support HTTPS at its IP on /dns-query. Reconnect after changing this.",
        enabled: |p| p.vpn_doh,
        flip: |p| {
            p.vpn_doh = !p.vpn_doh;
            p.vpn_doq &= !p.vpn_doh;
        },
    },
    Switch {
        id: "vpn-doq",
        label: "DNS over QUIC via AdGuard DNS",
        detail: "Uses AdGuard DNS through your tunnel instead of the selected resolver. Requires UDP support.",
        enabled: |p| p.vpn_doq,
        flip: |p| {
            p.vpn_doq = !p.vpn_doq;
            p.vpn_doh &= !p.vpn_doq;
        },
    },
    switch!(ipv6, "Enable IPv6", ""),
    switch!(block_quic, "Block QUIC on UDP port 443", ""),
];
const PRIVACY: &[Switch] = &[switch!(
    no_history,
    "Pause activity history",
    "Clear the local log, timeline and server tests. Data budgets continue to work."
)];

#[derive(Clone, Copy)]
struct Group {
    id: &'static str,
    icon: &'static str,
    heading: &'static str,
    description: &'static str,
    switches: &'static [Switch],
}
const GROUPS: [Group; 9] = [
    Group {
        id: "display",
        icon: "eye",
        heading: "Display & accessibility",
        description: "Color, text size, contrast and motion",
        switches: &[],
    },
    Group {
        id: "start",
        icon: "power",
        heading: "Start & stop",
        description: "Disconnect timer · Connection schedule",
        switches: START,
    },
    Group {
        id: "protection",
        icon: "shield",
        heading: "Connection protection",
        description: "Kill Switch · Auto Reconnect",
        switches: PROTECTION,
    },
    Group {
        id: "data",
        icon: "refresh",
        heading: "Data & automation",
        description: "Refresh subscriptions",
        switches: DATA,
    },
    Group {
        id: "proxy",
        icon: "router",
        heading: "Proxy access",
        description: "SOCKS5 · HTTP",
        switches: PROXY,
    },
    Group {
        id: "network",
        icon: "globe",
        heading: "Network & latency",
        description: "DNS · TCP · HTTPS",
        switches: NETWORK,
    },
    Group {
        id: "privacy",
        icon: "eyeOff",
        heading: "Privacy & activity",
        description: "History and diagnostics",
        switches: PRIVACY,
    },
    Group {
        id: "backup",
        icon: "shield",
        heading: "Encrypted backup",
        description: "Transfer your setup between devices",
        switches: &[],
    },
    Group {
        id: "discord",
        icon: "signal",
        heading: "Discord Rich Presence",
        description: "Share my connection on Discord",
        switches: &[],
    },
];

const HINTS: [&str; 4] = [
    "Search settings",
    "SOCKS5 port",
    "DNS server inside the VPN",
    "Test URL",
];

struct PinDialog {
    action: PinAction,
    input: Entity<TextInput>,
    confirmation: Option<Entity<TextInput>>,
}

#[derive(Default)]
struct Guard {
    available: Option<bool>,
    unlocked: bool,
    attempts: u8,
    retry_at: Option<Instant>,
    pending: bool,
    epoch: u64,
    error: Option<String>,
    dialog: Option<PinDialog>,
}

pub struct Settings {
    client: Client,
    p: Palette,
    l: Locale,
    language: Option<Locale>,
    visual: AppearancePreferences,
    display: Option<Entity<DisplaySettings>>,
    display_events: Option<Subscription>,
    schedule: Schedule,
    schedule_sheet: Option<Entity<ScheduleSheet>>,
    schedule_event: Option<Subscription>,
    preview_updates: Option<Entity<PreviewUpdates>>,
    preview_event: Option<Subscription>,
    prefs: Option<Preferences>,
    discord: DiscordSettings,
    preview: Option<Value>,
    fields: [Entity<TextInput>; 4],
    focus: HashMap<String, FocusHandle>,
    expanded: BTreeSet<&'static str>,
    live: bool,
    busy: bool,
    error: Option<String>,
    core: Option<String>,
    guard: Guard,
    support: Option<Entity<Support>>,
    support_event: Option<Subscription>,
    notice: Option<&'static str>,
    _observer: Subscription,
    _activation: Subscription,
}

impl Settings {
    pub fn new(
        client: Client,
        p: Palette,
        l: Locale,
        language: Option<Locale>,
        visual: AppearancePreferences,
        schedule: Schedule,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields = HINTS.map(|hint| cx.new(|cx| TextInput::new(l.text(hint), "".into(), p, cx)));
        let observer = cx.observe(&fields[0], |_, _, cx| cx.notify());
        let activation = cx.observe_window_activation(window, |view: &mut Self, window, cx| {
            if !window.is_window_active() {
                view.lock(cx);
            }
        });
        let mut settings = Self {
            client,
            p,
            l,
            language,
            visual,
            display: None,
            display_events: None,
            schedule,
            schedule_sheet: None,
            schedule_event: None,
            preview_updates: None,
            preview_event: None,
            prefs: None,
            discord: DiscordSettings::default(),
            preview: None,
            fields,
            focus: HashMap::new(),
            expanded: BTreeSet::new(),
            live: false,
            busy: false,
            error: None,
            core: None,
            guard: Guard::default(),
            support: None,
            support_event: None,
            notice: None,
            _observer: observer,
            _activation: activation,
        };
        settings.refresh(cx);
        settings.load_guard(cx);
        settings
    }

    pub fn appearance(
        &mut self,
        p: Palette,
        l: Locale,
        language: Option<Locale>,
        cx: &mut Context<Self>,
    ) {
        self.p = p;
        self.l = l;
        self.language = language;
        if let Some(display) = &self.display {
            display.update(cx, |display, cx| display.update(self.visual, p, l, cx));
        }
        for (field, hint) in self.fields.iter().zip(HINTS) {
            field.update(cx, |field, cx| {
                field.appearance(p, l.text(hint));
                cx.notify();
            });
        }
        cx.notify();
    }

    pub fn change_visual(&mut self, visual: AppearancePreferences, cx: &mut Context<Self>) {
        self.visual = visual;
        if let Some(display) = &self.display {
            display.update(cx, |display, cx| display.update(visual, self.p, self.l, cx));
        }
        cx.notify();
    }

    fn show_display(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| DisplaySettings::new(self.visual, self.p, self.l, window, cx));
        self.display_events = Some(cx.subscribe_in(
            &view,
            window,
            |settings, _, event: &display_settings::Event, window, cx| {
                match event {
                    display_settings::Event::Close => {
                        settings.display = None;
                        settings.display_events = None;
                        if let Some(handle) = settings.focus.get("style-options") {
                            handle.focus(window, cx);
                        }
                    }
                    display_settings::Event::Update(visual) => {
                        cx.emit(SettingsEvent::Appearance(*visual))
                    }
                }
                cx.notify();
            },
        ));
        self.display = Some(view);
        cx.notify();
    }

    pub fn set_schedule(&mut self, schedule: Schedule, cx: &mut Context<Self>) {
        self.schedule = schedule;
        cx.notify();
    }

    fn show_schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| ScheduleSheet::new(self.schedule, self.l, self.p, window, cx));
        self.schedule_event = Some(cx.subscribe_in(
            &view,
            window,
            |settings, _, event: &schedule::Event, window, cx| {
                settings.schedule_sheet = None;
                settings.schedule_event = None;
                if let Some(handle) = settings.focus.get("schedule") {
                    handle.focus(window, cx);
                }
                if let schedule::Event::Save(schedule) = event {
                    cx.emit(SettingsEvent::Schedule(*schedule));
                }
                cx.notify();
            },
        ));
        self.schedule_sheet = Some(view);
        cx.notify();
    }

    fn show_preview_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view =
            cx.new(|cx| PreviewUpdates::new(self.client.clone(), self.p, self.l, window, cx));
        self.preview_event = Some(cx.subscribe_in(
            &view,
            window,
            |settings, _, _: &preview_updates::Close, window, cx| {
                settings.preview_updates = None;
                settings.preview_event = None;
                if let Some(handle) = settings.focus.get("preview-updates") {
                    handle.focus(window, cx);
                }
                cx.notify();
            },
        ));
        self.preview_updates = Some(view);
        cx.notify();
    }

    fn support(&mut self, kind: support::Kind, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| Support::new(self.client.clone(), kind, self.l, self.p, window, cx));
        self.notice = None;
        self.support_event = Some(cx.subscribe(
            &view,
            |settings, _, outcome: &support::Outcome, cx| {
                settings.support = None;
                settings.support_event = None;
                match outcome {
                    support::Outcome::Close => {}
                    support::Outcome::Copied => settings.notice = Some("Copied"),
                    support::Outcome::Saved => settings.notice = Some("Encrypted backup saved"),
                    support::Outcome::Restored => {
                        settings.notice = Some("Backup restored");
                        settings.refresh(cx);
                    }
                }
                cx.notify();
            },
        ));
        self.support = Some(view);
        cx.notify();
    }

    fn load_guard(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(settings_guard::enabled).await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(enabled) => view.guard.available = Some(enabled),
                    Err(error) => view.guard.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn show_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.lock(cx);
        self.display = None;
        self.display_events = None;
        self.schedule_sheet = None;
        self.schedule_event = None;
        self.preview_updates = None;
        self.preview_event = None;
        self.support = None;
        self.support_event = None;
        cx.notify();
    }

    pub fn lock(&mut self, cx: &mut Context<Self>) {
        if let Some(support) = &self.support {
            support.update(cx, Support::remask);
        }
        if self.guard.available == Some(true) || self.guard.dialog.is_some() {
            self.guard.unlocked = false;
            self.display = None;
            self.display_events = None;
            self.schedule_sheet = None;
            self.schedule_event = None;
            self.preview_updates = None;
            self.preview_event = None;
            self.support = None;
            self.support_event = None;
            self.guard.dialog = None;
            self.guard.epoch = self.guard.epoch.wrapping_add(1);
            cx.notify();
        }
    }

    fn pin_dialog(&mut self, action: PinAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.guard.pending {
            return;
        }
        let p = self.p;
        let l = self.l;
        let input = cx.new(|cx| TextInput::new(l.text("PIN"), "".into(), p, cx).secret());
        let confirmation = (action == PinAction::Setup)
            .then(|| cx.new(|cx| TextInput::new(l.text("Confirm PIN"), "".into(), p, cx).secret()));
        input.focus_handle(cx).focus(window, cx);
        self.guard.error = None;
        self.guard.dialog = Some(PinDialog {
            action,
            input,
            confirmation,
        });
        cx.notify();
    }

    fn submit_pin(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = &self.guard.dialog else {
            return;
        };
        if self.guard.pending {
            return;
        }
        let pin = dialog.input.read(cx).value().to_owned();
        let error = if self
            .guard
            .retry_at
            .is_some_and(|time| time > Instant::now())
        {
            Some("Too many attempts. Wait a minute.")
        } else if !settings_guard::valid_pin(&pin) {
            Some("Use 6 to 12 digits.")
        } else if dialog
            .confirmation
            .as_ref()
            .is_some_and(|field| field.read(cx).value() != pin)
        {
            Some("PINs do not match.")
        } else {
            None
        };
        if let Some(error) = error {
            self.guard.error = Some(error.into());
            cx.notify();
            return;
        }
        let action = dialog.action;
        let epoch = self.guard.epoch;
        let client = self.client.clone();
        self.guard.pending = true;
        self.guard.error = None;
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| settings_guard::apply(action, &pin, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.guard.pending = false;
                match result {
                    Ok(true) => {
                        view.guard.attempts = 0;
                        view.guard.retry_at = None;
                        view.guard.available = Some(action != PinAction::Remove);
                        view.guard.unlocked = view.guard.epoch == epoch;
                        view.guard.dialog = None;
                    }
                    Ok(false) => {
                        view.guard.attempts += 1;
                        if view.guard.attempts >= 5 {
                            view.guard.attempts = 0;
                            view.guard.retry_at = Some(Instant::now() + Duration::from_secs(60));
                        }
                        view.guard.error = Some("Incorrect PIN.".into());
                        if let Some(dialog) = &view.guard.dialog {
                            dialog.input.update(cx, TextInput::clear);
                        }
                    }
                    Err(error) => view.guard.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn remove_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pin_dialog(PinAction::Remove, window, cx);
    }

    fn guard_panel(&mut self, cx: &Context<Self>) -> Option<Div> {
        let dialog = self.guard.dialog.as_ref()?;
        let l = self.l;
        let p = self.p;
        let (action, input, repeat) = (
            dialog.action,
            dialog.input.clone(),
            dialog.confirmation.clone(),
        );
        let detail = match action {
            PinAction::Setup => "Use 6 to 12 digits. This locks the Settings screen only.",
            PinAction::Verify => "Enter your Settings PIN.",
            PinAction::Remove => "Remove Settings PIN?",
        };
        let pending = self.guard.pending;
        let cancel = self.button(
            "pin-cancel",
            "Cancel",
            Button::Plain,
            false,
            pending,
            cx,
            |view, _, cx| {
                view.guard.dialog = None;
                view.guard.error = None;
                cx.notify();
            },
        );
        let submit = self.button(
            "pin-submit",
            match action {
                PinAction::Setup => "Save",
                PinAction::Verify => "Unlock settings",
                PinAction::Remove => "Remove",
            },
            if action == PinAction::Remove {
                Button::Danger
            } else {
                Button::Primary
            },
            false,
            pending,
            cx,
            |view, _, cx| view.submit_pin(cx),
        );
        let mut handles = vec![input.focus_handle(cx)];
        if let Some(repeat) = &repeat {
            handles.push(repeat.focus_handle(cx));
        }
        for key in ["pin-cancel", "pin-submit"] {
            if let Some(focus) = self.focus.get(key) {
                handles.push(focus.clone());
            }
        }
        let key_target = cx.weak_entity();
        Some(
            design::sheet(
                p,
                l,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Settings PIN")),
                    )
                    .child(l.text(detail))
                    .child(input)
                    .children(repeat)
                    .children(
                        self.guard
                            .error
                            .as_ref()
                            .map(|error| div().text_color(rgb(p.danger)).child(l.text(error))),
                    )
                    .child(l.row().justify_end().child(cancel).child(submit)),
            )
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if key == "tab" {
                    let current = handles
                        .iter()
                        .position(|handle| handle.is_focused(window))
                        .unwrap_or(0);
                    let next = if event.keystroke.modifiers.shift {
                        (current + handles.len() - 1) % handles.len()
                    } else {
                        (current + 1) % handles.len()
                    };
                    handles[next].focus(window, cx);
                } else if key == "enter" && handles[0].is_focused(window) {
                    let _ = key_target.update(cx, Settings::submit_pin);
                } else if key == "escape" && !pending {
                    let _ = key_target.update(cx, |view, cx| {
                        view.guard.dialog = None;
                        view.guard.error = None;
                        cx.notify();
                    });
                } else {
                    return;
                }
                cx.stop_propagation();
            }),
        )
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.execute(|_| Ok(Request::Load), true, cx);
        if self.core.is_none() {
            let client = self.client.clone();
            cx.spawn(async move |view, cx| {
                let result = client.run(|_| commands::core_version()).await.ok();
                let _ = view.update(cx, |view, cx| {
                    view.core = result;
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn refresh_presence(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(|client| commands::dispatch(Request::DiscordPreview, client))
                .await
                .ok();
            let _ = view.update(cx, |view, cx| {
                if view.expanded.contains("discord") {
                    view.preview = result;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn execute(
        &mut self,
        action: impl FnOnce(&Client) -> Result<Request, String> + Send + 'static,
        fill_fields: bool,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| {
                    let mut value = commands::dispatch(action(client)?, client)?;
                    let prefs = serde_json::from_value(value["preferences"].take())
                        .map_err(|error| error.to_string())?;
                    let discord = serde_json::from_value(value["discord"].take())
                        .map_err(|error| error.to_string())?;
                    Ok((prefs, discord, value["status"]["phase"] == "Connected"))
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match result {
                    Ok((prefs, discord, live)) => {
                        let prefs: Preferences = prefs;
                        if fill_fields {
                            for (field, value) in view.fields[1..].iter().zip([
                                prefs.port.to_string(),
                                prefs.dns.clone(),
                                prefs.ping_url.clone(),
                            ]) {
                                field.update(cx, |field, cx| field.set_value(value.into(), cx));
                            }
                        }
                        view.prefs = Some(prefs);
                        view.discord = discord;
                        view.live = live;
                        if view.expanded.contains("discord") {
                            view.refresh_presence(cx);
                        }
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn configure(
        &mut self,
        action: impl FnOnce(&mut Preferences) + Send + 'static,
        fill_fields: bool,
        cx: &mut Context<Self>,
    ) {
        self.execute(
            move |client| {
                let mut model = commands::dispatch(Request::Load, client)?;
                let mut preferences = serde_json::from_value(model["preferences"].take())
                    .map_err(|error| error.to_string())?;
                action(&mut preferences);
                Ok(Request::Configure { preferences })
            },
            fill_fields,
            cx,
        );
    }

    fn button(
        &mut self,
        id: &'static str,
        label: &str,
        style: Button,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let focus = self
            .focus
            .entry(id.into())
            .or_insert_with(|| cx.focus_handle());
        let target = cx.weak_entity();
        let button = design::button(
            id,
            self.l.text(label),
            self.p,
            style,
            focus,
            selected,
            disabled,
        );
        design::activate(button, disabled, move |window, cx| {
            let _ = target.update(cx, |view, cx| action(view, window, cx));
        })
    }

    fn switch(&mut self, spec: Switch, cx: &Context<Self>) -> Stateful<Div> {
        self.toggle(
            spec.id,
            spec.label,
            spec.detail,
            self.prefs.as_ref().is_some_and(spec.enabled),
            cx,
            move |view, cx| view.configure(spec.flip, false, cx),
        )
    }

    fn toggle(
        &mut self,
        id: &'static str,
        label: &str,
        detail: &str,
        checked: bool,
        cx: &Context<Self>,
        change: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let focus = self
            .focus
            .entry(id.into())
            .or_insert_with(|| cx.focus_handle());
        let target = cx.weak_entity();
        let busy = self.busy;
        let p = self.p;
        let l = self.l;
        let toggle = design::activate(design::toggle(p, l, checked, focus), busy, move |_, cx| {
            let _ = target.update(cx, |view, cx| change(view, cx));
        });
        l.row()
            .id(id)
            .justify_between()
            .py(px(5.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().child(l.text(label)))
                    .when(!detail.is_empty(), |el| {
                        el.child(
                            div()
                                .whitespace_normal()
                                .text_color(rgb(p.muted))
                                .text_size(gpui::rems((13.) / 16.))
                                .child(l.text(detail)),
                        )
                    }),
            )
            .child(toggle)
    }

    fn choice(
        &mut self,
        label: &str,
        options: &[(&'static str, &'static str, u16)],
        current: u16,
        cx: &Context<Self>,
        apply: fn(&mut Preferences, u16),
    ) -> Div {
        let mut row = design::tabs(self.p, self.l).flex_wrap();
        for (id, title, value) in options.iter().copied() {
            row = row.child(self.button(
                id,
                title,
                Button::Tab,
                current == value,
                self.busy,
                cx,
                move |view, _, cx| view.configure(move |prefs| apply(prefs, value), false, cx),
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(self.l.text(label))
            .child(row)
    }

    fn text_field(&self, i: usize) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(self.l.text(HINTS[i]))
            .child(self.fields[i].clone())
    }

    fn body(&mut self, group: Group, cx: &Context<Self>) -> Div {
        let l = self.l;
        let p = self.p;
        let mut content = div().flex().flex_col().gap(px(8.));
        let prefs = self.prefs.as_ref().expect("settings loaded");
        let (target_tun, tun_proxy, port, timer, refresh, url_test) = (
            prefs.tun,
            prefs.tun_proxy,
            prefs.port,
            prefs.timer,
            prefs.sub_auto_refresh_hours,
            prefs.url_test,
        );
        let active_level = serde_json::to_value(&prefs.log_level).unwrap_or_default();
        if group.id == "proxy" {
            content = content.child(div().whitespace_normal().text_color(rgb(p.muted)).child(l.text(
                "LAN sharing has no password and listens on all IPv4 interfaces. Use only on a trusted network. Changes to the active proxy reconnect your session.")));
        }
        for toggle in group.switches {
            if (toggle.id == "tun_lan" && !tun_proxy)
                || (toggle.id == "system_proxy" && (!cfg!(windows) || target_tun))
            {
                continue;
            }
            content = content.child(self.switch(*toggle, cx));
        }
        match group.id {
            "display"=>content.child(self.button("style-options","Color & text size",Button::Secondary,false,false,cx,Self::show_display))
                .child(self.toggle("high-contrast","High contrast","",self.visual.contrast,cx,|view,cx|
                    cx.emit(SettingsEvent::Appearance(AppearancePreferences{contrast:!view.visual.contrast,..view.visual}))))
                .child(self.toggle("reduce-motion","Reduce motion","",self.visual.reduce_motion,cx,|view,cx|
                    cx.emit(SettingsEvent::Appearance(AppearancePreferences{reduce_motion:!view.visual.reduce_motion,..view.visual})))),

            "start" => content.child(self.button("schedule","Connection schedule",Button::Plain,false,false,cx,Self::show_schedule))
                .child(self.choice("Disconnect timer",
                &[("timer-off","Off",0),("timer-15","15 minutes",15),("timer-30","30 minutes",30),("timer-60","1 hour",60)],
                timer, cx, |p, v| p.timer = v))
                .child(div().text_size(gpui::rems((13.) / 16.)).text_color(rgb(p.muted))
                    .child(l.text("The timer resets when you connect or resume. Traffic may go directly when it ends.")))
                .when(cfg!(windows), |el| el.child(self.switch(switch!(hotkeys, "Global shortcuts",
                    "Ctrl + Alt + F9 connects, F10 disconnects and F11 picks the next server."), cx))),
            "data" => content.child(self.choice("Refresh subscriptions",
                &[("refresh-manual","Manually",0),("refresh-6","Every 6 hours",6),("refresh-12","Every 12 hours",12),("refresh-24","Daily",24)],
                refresh, cx, |p, v| p.sub_auto_refresh_hours = v)),
            "proxy" => content.child(self.text_field(1)).child(div().text_color(rgb(p.muted)).child(format!("HTTP · {}", u32::from(port)+1)))
                .child(self.button("save-proxy", if self.live {"Save port and reconnect"} else {"Save port"},
                    Button::Primary, false, self.busy, cx, |view, _, cx| {
                        match view.fields[1].read(cx).value().trim().parse::<u16>() {
                            Ok(value) => view.configure(move |prefs| prefs.port = value, true, cx),
                            Err(_) => { view.error = Some("Use a port from 1024 to 65534.".into()); cx.notify(); }
                        }
                    })),
            "network" => content
                .when(cfg!(windows), |content| content.child(self.switch(switch!(udp_priority, "Prioritize UDP traffic",
                    "Gaming enables temporary UDP priority. Windows requires administrator access. Networks may ignore priority markings."), cx)))
                .child(self.text_field(2))
                .child(self.choice("Latency test", &[("tcp","TCP connection",0),("https","URL through server",1)],
                    u16::from(url_test), cx, |p, value| p.url_test = value != 0))
                .child(self.text_field(3))
                .child(self.button("save-network", "Save", Button::Primary, false, self.busy, cx, |view, _, cx| {
                    let dns = view.fields[2].read(cx).value().trim().to_owned();
                    let url = view.fields[3].read(cx).value().trim().to_owned();
                    view.configure(move |p| {p.dns = dns; p.ping_url = url;}, true, cx);
                })),
            "privacy" => {
                let mut choices = design::tabs(p, l).flex_wrap();
                for (id, key, label) in [("level-error","error","Errors"),("level-warning","warning","Warnings"),
                    ("level-info","info","Info"),("level-debug","debug","Debug")] {
                    choices = choices.child(self.button(id, label, Button::Tab, active_level == key, self.busy, cx,
                        move |view, _, cx| view.configure(move |p| {
                            if let Ok(level) = serde_json::from_value(Value::String(key.to_owned())) { p.log_level = level; }
                        }, false, cx)));
                }
                content.child(l.text("Log level")).child(choices).child(div().whitespace_normal().text_color(rgb(p.muted))
                    .child(l.text("How much Xray writes to the activity log. Info and Debug can include the addresses you visit.")))
                    .child(self.button("settings-pin","Settings PIN",Button::Plain,false,self.guard.pending,cx,|view,window,cx| {
                        if view.guard.available==Some(true) {view.remove_pin(window,cx);}
                        else {view.pin_dialog(PinAction::Setup,window,cx);}
                    }))

                    .child(self.button("local-control","Browser & local control",Button::Plain,false,false,cx,|view,window,cx|view.support(support::Kind::Local,window,cx)))
                    .child(self.button("report","Data & diagnostics",Button::Plain,false,false,cx,|view,window,cx|view.support(support::Kind::Diagnostics,window,cx)))

            }
            "backup"=>content.child(l.text("Move servers, subscriptions, routing rules, profiles and budgets between Android, Windows and Linux. Restoring a backup turns off TUN proxy and LAN sharing."))
                .child(l.row().flex_wrap()
                    .child(self.button("save-backup","Save backup",Button::Primary,false,false,cx,|view,window,cx|view.support(support::Kind::Save,window,cx)))
                    .child(self.button("restore-backup","Restore from file",Button::Secondary,false,false,cx,|view,window,cx|view.support(support::Kind::Restore,window,cx)))),
            "discord" => self.discord_body(content, cx),
            _ => content,
        }
    }

    fn discord_body(&mut self, mut content: Div, cx: &Context<Self>) -> Div {
        type OptionChange = (&'static str, &'static str, bool, fn(&mut DiscordSettings));
        let ds = &self.discord;
        let toggles: [OptionChange; 8] = [
            (
                "presence",
                "Share my connection on Discord",
                ds.enabled,
                |d| d.enabled = !d.enabled,
            ),
            ("country", "Country and flag", ds.country, |d| {
                d.country = !d.country
            }),
            ("latency", "Recent latency", ds.latency, |d| {
                d.latency = !d.latency
            }),
            ("mode", "Connection mode", ds.mode, |d| d.mode = !d.mode),
            ("duration", "Session duration", ds.duration, |d| {
                d.duration = !d.duration
            }),
            ("traffic", "Live download and upload", ds.traffic, |d| {
                d.traffic = !d.traffic
            }),
            ("discord-button", "Get KadooBerry button", ds.button, |d| {
                d.button = !d.button
            }),
            (
                "hide-offline",
                "Hide when disconnected",
                ds.hide_offline,
                |d| d.hide_offline = !d.hide_offline,
            ),
        ];
        for (i, (id, title, enabled, flip)) in toggles.into_iter().enumerate() {
            let description = if i == 0 {
                "People who can see your Discord activity can see the fields below. Server names, addresses and credentials stay private. Requires Discord desktop."
            } else {
                ""
            };
            content =
                content.child(
                    self.toggle(id, title, description, enabled, cx, move |view, cx| {
                        let mut settings = view.discord.clone();
                        flip(&mut settings);
                        view.execute(move |_| Ok(Request::Discord { settings }), false, cx);
                    }),
                );
        }
        if let Some(preview) = &self.preview {
            let l = self.l;
            let p = self.p;
            let state = preview["status"].as_str().unwrap_or_default();
            let activity = &preview["activity"];
            content = content.child(
                design::card(p)
                    .child(l.text(if preview["example"] == true {
                        "Example while connected"
                    } else {
                        "Preview"
                    }))
                    .child(design::brand(l, p))
                    .children(activity["details"].as_str().map(|value| l.text(value)))
                    .children(activity["state"].as_str().map(|value| l.text(value)))
                    .child(div().text_color(rgb(p.muted)).child(l.text(state))),
            );
        }
        content
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let mut content = div()
            .id("settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .px(design::page_inset(window))
            .pt(px(26.))
            .pb(px(40.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                l.typography(div(), 26., 1.2, FontWeight::SEMIBOLD)
                    .child(l.text("Settings")),
            )
            .children(crate::guide::banner(cx))
            .child(self.fields[0].clone());
        let guard_known = self.guard.available.is_some();
        let locked = self.guard.available == Some(true) && !self.guard.unlocked;
        if !guard_known || locked {
            let message = self.guard.error.as_deref().unwrap_or(if locked {
                "Enter your Settings PIN."
            } else {
                "Loading…"
            });
            let mut card = design::card(p).child(l.text(message));
            if locked {
                card = card.child(self.button(
                    "unlock-pin",
                    "Unlock settings",
                    Button::Primary,
                    false,
                    self.guard.pending,
                    cx,
                    |view, window, cx| view.pin_dialog(PinAction::Verify, window, cx),
                ));
            }
            let overlay = self.guard_panel(cx);
            return div()
                .relative()
                .size_full()
                .child(content.child(card))
                .children(overlay);
        }
        let Some(prefs) = &self.prefs else {
            return div()
                .size_full()
                .child(content.child(l.text(self.error.as_deref().unwrap_or("Loading…"))));
        };
        let current_theme = prefs.theme.clone();
        let query = self.fields[0].read(cx).value().trim().to_lowercase();
        if query.is_empty()
            || ["Appearance", "Language", "Theme", "English", "Persian"]
                .into_iter()
                .any(|value| {
                    value.to_lowercase().contains(&query) || l.text(value).contains(&query)
                })
        {
            let theme = [
                ("system-theme", "System", "system"),
                ("light-theme", "Light", "light"),
                ("dark-theme", "Dark", "dark"),
            ]
            .into_iter()
            .fold(design::tabs(p, l), |row, (id, text, value)| {
                row.child(self.button(
                    id,
                    text,
                    Button::Tab,
                    current_theme == value,
                    self.busy,
                    cx,
                    move |view, _, cx| {
                        view.configure(move |prefs| prefs.theme = value.to_owned(), false, cx)
                    },
                ))
            });
            let language = [
                ("system-language", "System", None),
                ("english", "English", Some(Locale::English)),
                ("persian", "فارسی", Some(Locale::Persian)),
            ]
            .into_iter()
            .fold(design::tabs(p, l), |row, (id, label, value)| {
                row.child(self.button(
                    id,
                    label,
                    Button::Tab,
                    self.language == value,
                    false,
                    cx,
                    move |_, _, cx| cx.emit(SettingsEvent::Language(value)),
                ))
            });
            content = content.child(
                design::card(p)
                    .gap(px(12.))
                    .child(l.text("Appearance"))
                    .child(theme)
                    .child(l.text("Language"))
                    .child(language),
            );
        }
        let mut groups = design::card(p).gap(px(0.));
        for group in GROUPS {
            let mut labels = group
                .switches
                .iter()
                .flat_map(|toggle| [toggle.label, toggle.detail]);
            if !(query.is_empty()
                || [group.heading, group.description]
                    .into_iter()
                    .chain(&mut labels)
                    .any(|label| {
                        label.to_lowercase().contains(&query) || l.text(label).contains(&query)
                    }))
            {
                continue;
            }
            let open = self.expanded.contains(group.id) || !query.is_empty();
            let header = self
                .button(
                    group.id,
                    "",
                    Button::Plain,
                    open,
                    false,
                    cx,
                    move |view, _, cx| {
                        if !view.expanded.remove(group.id) {
                            view.expanded.insert(group.id);
                            if group.id == "discord" {
                                view.refresh_presence(cx);
                            }
                        }
                        cx.notify();
                    },
                )
                .w_full()
                .child(
                    l.row()
                        .w_full()
                        .gap(px(10.))
                        .child(
                            div()
                                .size(px(34.))
                                .flex_none()
                                .rounded(px(9.))
                                .bg(rgb(p.tonal))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(design::icon(group.icon, l, 18., p.primary)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_color(rgb(p.text))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(l.text(group.heading)),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(gpui::rems((12.) / 16.))
                                        .text_color(rgb(p.muted))
                                        .child(l.text(group.description)),
                                ),
                        )
                        .child(design::icon("select-chevron", l, 16., p.muted)),
                );
            groups = groups.child(
                div()
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .py(px(4.))
                    .child(header)
                    .when(open, |row| {
                        row.child(div().px(px(12.)).py(px(8.)).child(self.body(group, cx)))
                    }),
            );
        }
        content = content.child(groups);
        if let Some(error) = &self.error {
            content = content.child(div().text_color(rgb(p.danger)).child(l.text(error)));
        }
        let content = content.children(
            self.notice
                .map(|notice| div().text_color(rgb(p.good)).child(l.text(notice))),
        );
        let replay = self.button(
            "replay-guide",
            "Replay guide",
            Button::Plain,
            false,
            false,
            cx,
            |_, _, cx| cx.emit(SettingsEvent::ReplayGuide),
        );
        let updates = self.button(
            "preview-updates",
            "Check for updates",
            Button::Plain,
            false,
            false,
            cx,
            Self::show_preview_updates,
        );
        let content = content.child(design::card(p).gap(px(8.)).child(design::brand(l,p))
            .child(l.text("KadooBerry Desktop"))
            .child(updates)
            .child(replay)
            .child(l.text("Profiles are encrypted on this device. KadooBerry uses a local Xray executable and is licensed under GPL v3 or later."))
            .children(self.core.as_ref().map(|core| div().text_color(rgb(p.muted)).child(core.clone()))));
        div()
            .relative()
            .size_full()
            .child(content)
            .children(self.guard_panel(cx))
            .children(self.support.clone())
            .children(self.display.clone())
            .children(self.schedule_sheet.clone())
            .children(self.preview_updates.clone())
    }
}
