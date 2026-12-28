//! Native settings backed by the same profile and validation used by the reference host.
use std::collections::{BTreeSet, HashMap};

use gpui::{prelude::*, *};
use kadooberry::{Client, DiscordSettings, Preferences, Request, commands};
use serde_json::Value;

use crate::design::{self, Button, Locale, Palette, input::TextInput};

pub enum SettingsEvent {
    Language(Option<Locale>),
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
const GROUPS: [Group; 7] = [
    Group {
        id: "start",
        icon: "power",
        heading: "Start & stop",
        description: "Disconnect timer",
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

pub struct Settings {
    client: Client,
    p: Palette,
    l: Locale,
    language: Option<Locale>,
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
    _observer: Subscription,
}

impl Settings {
    pub fn new(
        client: Client,
        p: Palette,
        l: Locale,
        language: Option<Locale>,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields = HINTS.map(|hint| cx.new(|cx| TextInput::new(l.text(hint), "".into(), p, cx)));
        let observer = cx.observe(&fields[0], |_, _, cx| cx.notify());
        let mut settings = Self {
            client,
            p,
            l,
            language,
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
            _observer: observer,
        };
        settings.refresh(cx);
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
        for (field, hint) in self.fields.iter().zip(HINTS) {
            field.update(cx, |field, cx| {
                field.appearance(p, l.text(hint));
                cx.notify();
            });
        }
        cx.notify();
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
                                .text_size(px(13.))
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
            "start" => content.child(self.choice("Disconnect timer",
                &[("timer-off","Off",0),("timer-15","15 minutes",15),("timer-30","30 minutes",30),("timer-60","1 hour",60)],
                timer, cx, |p, v| p.timer = v))
                .child(div().text_size(px(13.)).text_color(rgb(p.muted))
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
            }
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
            .child(self.fields[0].clone());
        let Some(prefs) = &self.prefs else {
            return content.child(l.text(self.error.as_deref().unwrap_or("Loading…")));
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
                                        .text_size(px(12.))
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
        content.child(design::card(p).gap(px(8.)).child(design::brand(l,p))
            .child(l.text("KadooBerry Desktop"))
            .child(l.text("Profiles are encrypted on this device. KadooBerry uses a local Xray executable and is licensed under GPL v3 or later."))
            .children(self.core.as_ref().map(|core| div().text_color(rgb(p.muted)).child(core.clone()))))
    }
}
