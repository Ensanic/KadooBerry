//! Native Tests page. Network work uses the backend scheduler and the existing restrictions.
use gpui::{prelude::*, *};
use kadooberry::{Client, Request, commands};
use serde_json::Value;

use crate::design::{self, Button, Locale, Palette};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sheet {
    Leak,
    Connection,
    Speed,
    Network,
}

impl Sheet {
    fn label(self) -> &'static str {
        match self {
            Self::Leak => "Leak test",
            Self::Connection => "Connection test",
            Self::Speed => "Speed test",
            Self::Network => "Network path",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Leak => {
                "Checks whether your default browser reveals your real address or DNS servers while the VPN is on. A test page opens in the browser for about ten seconds."
            }
            Self::Connection => {
                "Measures tunnel setup, certificate verification and the first HTTP response from Cloudflare."
            }
            Self::Speed => {
                "Uses about 5 MB through the current tunnel. Measures a 4 MB download and a 1 MB upload to Cloudflare, including connection time."
            }
            Self::Network => {
                "Uses system ICMP to Cloudflare (1.1.1.1) outside KadooBerry. Routers may ignore probes. Results stay here."
            }
        }
    }
}

const SERVICES: [&str; 5] = ["quality", "YouTube", "Telegram", "X", "Instagram"];
const PROBES: [&str; 3] = ["ICMP packet loss", "Trace route", "Check MTU"];
const LEAK_NOTICE: &str = "The test contacts bash.ws, Cloudflare and Google. It works best without other VPN or proxy extensions.";

#[derive(Default, PartialEq, Eq)]
struct Access {
    revision: i64,
    session: Value,
    connected: bool,
    low: bool,
    blocked: bool,
}

pub struct Diagnostics {
    client: Client,
    locale: Locale,
    palette: Palette,
    access: Access,
    focus: [FocusHandle; 16],
    sheet: Option<Sheet>,
    result: Vec<(String, String)>,
    quality: Vec<(String, String)>,
    report: Option<Value>,
    reveal: [bool; 2],
    url: Option<String>,
    busy: bool,
    leak_in_flight: bool,
    sheet_generation: u64,
    quality_busy: bool,
    run: Option<Task<()>>,
    quality_run: Option<Task<()>>,
    _activation: Subscription,
}

impl Diagnostics {
    pub fn new(
        client: Client,
        locale: Locale,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let activation = cx.observe_window_activation(window, |view: &mut Self, window, cx| {
            if !window.is_window_active() {
                view.reveal = [false; 2];
                if view.sheet == Some(Sheet::Network) {
                    view.run.take();
                    view.busy = false;
                }
                cx.notify();
            }
        });
        let mut view = Self {
            client,
            locale,
            palette,
            access: Access::default(),
            focus: std::array::from_fn(|_| cx.focus_handle()),
            sheet: None,
            result: vec![],
            quality: vec![],
            report: None,
            reveal: [false; 2],
            url: None,
            busy: false,
            leak_in_flight: false,
            sheet_generation: 0,
            quality_busy: false,
            run: None,
            quality_run: None,
            _activation: activation,
        };
        view.refresh(cx);
        view
    }

    pub fn appearance(&mut self, palette: Palette, locale: Locale, cx: &mut Context<Self>) {
        self.palette = palette;
        self.locale = locale;
        cx.notify();
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.sheet = None;
        self.sheet_generation = self.sheet_generation.wrapping_add(1);
        self.run.take();
        self.quality_run.take();
        self.busy = false;
        self.quality_busy = false;
        self.reveal = [false; 2];
        self.url = None;
        self.report = None;
        self.quality.clear();
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let Ok(model) = client
                .run(|client| commands::dispatch(Request::Load, client))
                .await
            else {
                return;
            };
            let access = Access {
                revision: model["revision"].as_i64().unwrap_or_default(),
                session: model["status"]["connectionId"].clone(),
                connected: model["status"]["phase"] == "Connected",
                low: model["preferences"]["ultraLowUsage"]
                    .as_bool()
                    .unwrap_or(false),
                blocked: model["status"]["blocked"].as_bool().unwrap_or(false),
            };
            let _ = view.update(cx, |view, cx| {
                if access.revision < view.access.revision {
                    return;
                }
                if view.access.session != access.session
                    || view.access.connected != access.connected
                {
                    view.leave(cx);
                }
                view.access = access;
                cx.notify();
            });
        })
        .detach();
    }

    fn control(
        &self,
        i: usize,
        id: &'static str,
        label: &str,
        kind: Button,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let view = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.locale.text(label),
                self.palette,
                kind,
                &self.focus[i],
                false,
                disabled,
            ),
            disabled,
            move |window, cx| {
                let _ = view.update(cx, |view, cx| {
                    action(view, window, cx);
                    cx.notify();
                });
            },
        )
    }

    pub fn open_leak(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Sheet::Leak, window, cx);
        cx.notify();
    }

    fn open(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = Some(sheet);
        self.sheet_generation = self.sheet_generation.wrapping_add(1);
        self.result.clear();
        self.report = None;
        self.reveal = [false; 2];
        self.url = None;
        window.focus(&self.focus[10], cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = self.sheet.take() else {
            return;
        };
        self.sheet_generation = self.sheet_generation.wrapping_add(1);
        self.run.take();
        self.busy = false;
        self.url = None;
        self.report = None;
        self.reveal = [false; 2];
        window.focus(
            &self.focus[match sheet {
                Sheet::Leak => 0,
                Sheet::Connection => 1,
                Sheet::Speed => 2,
                Sheet::Network => 3,
            }],
            cx,
        );
    }

    fn quality(&mut self, service: &'static str, cx: &mut Context<Self>) {
        if self.quality_busy || !self.access.connected || self.access.low {
            return;
        }
        self.quality_busy = true;
        self.quality = vec![(String::new(), "Testing…".into())];
        let client = self.client.clone();
        let session = self.access.session.clone();
        self.quality_run = Some(cx.spawn(async move |view, cx| {
            let output = client
                .run(move |client| {
                    let result = commands::quality_check(client, service.into())?;
                    same_session(client, &session)?;
                    Ok(result)
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.quality_busy = false;
                view.quality = match output {
                    Ok(data) if service == "quality" => {
                        let mut lines = Vec::new();
                        if let Some(country) = data["country"].as_str() {
                            lines.push(("Exit country".into(), country.into()));
                        }
                        lines.push((
                            String::new(),
                            if data["stable"] == true {
                                "Same IP across three checks"
                            } else {
                                "IP changed during the test"
                            }
                            .into(),
                        ));
                        for (label, key) in
                            [("Median response", "median"), ("Variation", "variation")]
                        {
                            lines.push((
                                label.into(),
                                format!("{} ms", data[key].as_u64().unwrap_or_default()),
                            ));
                        }
                        lines
                    }
                    Ok(_) => vec![(service.into(), "Reachable".into())],
                    Err(_) => vec![(String::new(), "Test unavailable".into())],
                };
                cx.notify();
            });
        }));
    }

    fn run_sheet(&mut self, sheet: Sheet, mode: usize, cx: &mut Context<Self>) {
        if self.busy || (sheet == Sheet::Leak && self.leak_in_flight) {
            return;
        }
        self.busy = true;
        self.report = None;
        self.reveal = [false; 2];
        self.result = vec![(
            String::new(),
            if sheet == Sheet::Leak {
                "Preparing the test…"
            } else {
                "Testing…"
            }
            .into(),
        )];
        let client = self.client.clone();
        let session = self.access.session.clone();
        // Leak completion owns the server cleanup after preparation, even after the sheet closes.
        if sheet == Sheet::Leak {
            self.leak_in_flight = true;
            let generation = self.sheet_generation;
            cx.spawn(async move |view, cx| {
                let result = async {
                    let url = client.run(commands::start_leak_test).await?;
                    let _ = view.update(cx, |view, cx| {
                        if view.sheet_generation == generation {
                            view.url = Some(url);
                            view.result = vec![(String::new(), "Testing in your browser…".into())];
                            cx.notify();
                        }
                    });
                    client
                        .run(move |client| {
                            let report = commands::finish_leak_test(client)?;
                            same_session(client, &session)?;
                            serde_json::to_value(report).map_err(|error| error.to_string())
                        })
                        .await
                }
                .await;
                let _ = view.update(cx, |view, cx| {
                    view.leak_in_flight = false;
                    if view.sheet_generation != generation {
                        cx.notify();
                        return;
                    }
                    view.busy = false;
                    view.url = None;
                    view.result.clear();
                    match result {
                        Ok(data) if data["dns"] != "unknown" || data["webrtc"] != "unknown" => {
                            view.report = Some(data)
                        }
                        _ => view.result.push((String::new(), "Test unavailable".into())),
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        self.run = Some(cx.spawn(async move |view, cx| {
            let out = match sheet {
                Sheet::Connection => {
                    client
                        .run(move |client| {
                            let values = commands::path_test(client)?;
                            same_session(client, &session)?;
                            let mut rows = Vec::new();
                            for (name, value) in
                                ["TCP + CONNECT", "TLS", "HTTP"].into_iter().zip(values)
                            {
                                rows.push((
                                    name.into(),
                                    value.map_or_else(|| "Failed".into(), |n| format!("{n} ms")),
                                ));
                                if value.is_none() {
                                    break;
                                }
                            }
                            Ok(rows)
                        })
                        .await
                }
                Sheet::Speed => {
                    let first_session = session.clone();
                    match client
                        .run(move |client| {
                            let down = commands::speed_sample(false, client)?;
                            same_session(client, &first_session)?;
                            Ok(down)
                        })
                        .await
                    {
                        Ok(down) => {
                            let _ = view.update(cx, |view, cx| {
                                view.result =
                                    vec![("↓ Download".into(), format!("{down:.1} Mbps"))];
                                cx.notify();
                            });
                            client
                                .run(move |client| {
                                    same_session(client, &session)?;
                                    let up = commands::speed_sample(true, client)?;
                                    same_session(client, &session)?;
                                    Ok(vec![
                                        ("↓ Download".into(), format!("{down:.1} Mbps")),
                                        ("↑ Upload".into(), format!("{up:.1} Mbps")),
                                    ])
                                })
                                .await
                        }
                        Err(error) => Err(error),
                    }
                }
                Sheet::Network => network(client, mode, cx).await,
                Sheet::Leak => unreachable!(),
            };
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                view.result = out.unwrap_or_else(|error| vec![(String::new(), error)]);
                cx.notify();
            });
        }));
    }

    fn result_rows(&self, rows: &[(String, String)]) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(rows.iter().map(|(label, value)| {
                self.locale
                    .row()
                    .justify_between()
                    .child(self.locale.text(label))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.locale.text(value)),
                    )
            }))
    }

    fn report(&self, report: &Value, cx: &Context<Self>) -> Div {
        let l = self.locale;
        let p = self.palette;
        let cards = [("DNS","dns","dnsServers"),("WebRTC","webrtc","webrtcAddresses")].into_iter().enumerate().map(|(i,(title,key,addresses))| {
            let verdict = report[key].as_str().unwrap_or("unknown");
            let (label,color) = match verdict { "safe"=>("No leak found",p.good), "check"=>("Worth a look",p.warn), "leak"=>("Leak found",p.danger), _=>("Test unavailable",p.muted) };
            let addresses = report[addresses].as_array().map(Vec::as_slice).unwrap_or_default();
            let guidance = match (key,verdict) {
                ("dns","safe") => "Your browser uses the same DNS servers as the VPN.",
                ("dns","check") => "Your browser uses DNS servers that the VPN does not. A secure DNS setting in the browser can cause this.",
                ("dns","leak") => "DNS servers in your own country handle your browser’s lookups, so they can see which sites you open.",
                ("webrtc","safe") => "Sites cannot get your real address through WebRTC.",
                ("webrtc","check") => "WebRTC shows an address that is neither the VPN’s nor one known to be yours.",
                ("webrtc","leak") => "Sites can see your real address through WebRTC. Use TUN mode, or turn WebRTC off in the browser.",
                _ => "Test unavailable",
            };
            design::card(p).py(px(12.)).child(l.row().justify_between().child(l.text(title)).child(div().text_color(rgb(color)).child(l.text(label))))
                .child(div().text_size(gpui::rems((13.) / 16.)).text_color(rgb(p.muted)).child(l.text(guidance)))
                .when(!addresses.is_empty(), |card| card.child(self.control(13+i, if i==0 {"show-dns"} else {"show-webrtc"},
                    if self.reveal[i] {"Hide IP address"} else {"Show IP address"},Button::Plain,false,cx,move |view,_,_| view.reveal[i] = !view.reveal[i])))
                .when(self.reveal[i], |card| card.children(addresses.iter().map(|seen|
                    l.row().child(seen["ip"].as_str().unwrap_or_default().to_owned())
                        .child(div().text_color(rgb(p.muted)).child(seen["network"].as_str().unwrap_or_default().to_owned())))))
        });
        div().flex().flex_col().gap(px(10.)).children(cards)
    }
}

impl Render for Diagnostics {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let p = self.palette;
        let menu = [
            (
                Sheet::Leak,
                "shield",
                "Compare browser DNS and WebRTC with your tunnel.",
            ),
            (
                Sheet::Connection,
                "route",
                "Time the tunnel, certificate check and first response.",
            ),
            (
                Sheet::Speed,
                "bolt",
                "Uses about 5 MB through the current tunnel.",
            ),
            (
                Sheet::Network,
                "signal",
                "Packet loss, route and MTU outside the VPN.",
            ),
        ];
        let rows = menu
            .into_iter()
            .enumerate()
            .filter(|(_, (sheet, _, _))| {
                *sheet != Sheet::Network
                    || (cfg!(windows)
                        && !self.access.connected
                        && !self.access.blocked
                        && !self.access.low)
            })
            .map(|(i, (sheet, icon, hint))| {
                let disabled = sheet != Sheet::Network
                    && (!self.access.connected || (self.access.low && sheet != Sheet::Leak));
                let weak = cx.weak_entity();
                let row = l
                    .row()
                    .id(sheet.label())
                    .w_full()
                    .min_h(px(58.))
                    .p(px(8.))
                    .rounded(px(10.))
                    .child(
                        div()
                            .size(px(38.))
                            .flex_none()
                            .rounded(px(10.))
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
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(l.text(sheet.label())),
                            )
                            .child(
                                div()
                                    .text_color(rgb(p.muted))
                                    .text_size(gpui::rems((13.) / 16.))
                                    .child(l.text(hint)),
                            ),
                    )
                    .child(design::icon("arrow", l, 19., p.muted));
                design::activate(
                    if disabled {
                        row.opacity(0.5)
                    } else {
                        row.track_focus(&self.focus[i])
                            .tab_stop(true)
                            .cursor_pointer()
                            .hover(move |style| style.bg(rgb(p.hover)))
                            .focus_visible(move |style| style.bg(rgb(p.tonal)))
                    },
                    disabled,
                    move |window, cx| {
                        let _ = weak.update(cx, |view, cx| {
                            view.open(sheet, window, cx);
                            cx.notify();
                        });
                    },
                )
            });
        let controls =
            SERVICES
                .into_iter()
                .enumerate()
                .fold(l.row().flex_wrap(), |row, (i, service)| {
                    row.child(self.control(
                        4 + i,
                        service,
                        if i == 0 { "Check quality" } else { service },
                        if i == 0 {
                            Button::Primary
                        } else {
                            Button::Secondary
                        },
                        self.quality_busy || !self.access.connected || self.access.low,
                        cx,
                        move |view, _, cx| view.quality(service, cx),
                    ))
                });
        let root = div().relative().size_full().child(div().id("tests-scroll").size_full().overflow_y_scroll()
            .child(l.body(div()).w(relative(0.95)).max_w(px(980.)).mx_auto().px(px(12.)).pt(px(24.)).pb(px(40.))
                .flex().flex_col().gap(px(12.)).child(l.title("Tests",26.))
                        .children(crate::guide::banner(cx))
                .when(!self.access.connected || self.access.low,|view| view.child(l.text(if !self.access.connected {"Connect to a server first."} else {"Disabled while saving data"})))
                .child(design::card(p).gap(px(4.)).children(rows))
                .child(design::card(p).child(l.title("IP & connection quality",15.))
                    .child(l.text("Three checks via Cloudflare or Amazon measure IP stability and response time. Access checks only test the selected website."))
                    .child(controls).child(self.result_rows(&self.quality)))));
        let Some(sheet) = self.sheet else {
            return root;
        };
        let mut modal = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(l.title(sheet.label(), 20.))
            .child(l.text(sheet.hint()));
        if sheet == Sheet::Leak {
            modal = modal.child(div().text_color(rgb(p.muted)).child(l.text(LEAK_NOTICE)));
        }
        modal = modal.child(self.result_rows(&self.result));
        if let Some(report) = &self.report {
            modal = modal.child(self.report(report, cx));
        }
        if let Some(url) = &self.url {
            let url = url.clone();
            modal = modal.child(self.control(
                15,
                "copy-link",
                "Copy test link",
                Button::Plain,
                false,
                cx,
                move |_, _, cx| {
                    cx.write_clipboard(
                        ClipboardKind::Standard,
                        ClipboardItem::new_string(url.clone()),
                    )
                },
            ));
        }
        let weak = cx.weak_entity();
        let mut actions = l.row().flex_wrap().child(self.control(
            10,
            "close",
            "Close",
            Button::Secondary,
            false,
            cx,
            Self::close,
        ));
        let mut order = vec![10];
        if sheet == Sheet::Network {
            for (i, label) in PROBES.into_iter().enumerate() {
                order.push(11 + i);
                actions = actions.child(self.control(
                    11 + i,
                    label,
                    label,
                    Button::Secondary,
                    self.busy,
                    cx,
                    move |view, _, cx| view.run_sheet(sheet, i, cx),
                ));
            }
        } else {
            order.push(11);
            actions = actions.child(self.control(
                11,
                "start",
                if self.report.is_some() {
                    "Test again"
                } else {
                    "Start test"
                },
                Button::Primary,
                self.busy || (sheet == Sheet::Leak && self.leak_in_flight),
                cx,
                move |view, _, cx| view.run_sheet(sheet, 0, cx),
            ));
        }
        if self.url.is_some() {
            order.push(15);
        }
        if let Some(report) = &self.report {
            if report["dnsServers"]
                .as_array()
                .is_some_and(|v| !v.is_empty())
            {
                order.push(13);
            }
            if report["webrtcAddresses"]
                .as_array()
                .is_some_and(|v| !v.is_empty())
            {
                order.push(14);
            }
        }
        root.child(design::sheet(
            p,
            l,
            modal
                .child(actions)
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if !matches!(event.keystroke.key.as_str(), "escape" | "tab") {
                        return;
                    }
                    let _ = weak.update(cx, |view, cx| {
                        if event.keystroke.key == "escape" {
                            view.close(window, cx);
                        } else {
                            let len = order.len();
                            let current = order
                                .iter()
                                .position(|&i| view.focus[i].is_focused(window))
                                .unwrap_or(len - 1);
                            let offset = if event.keystroke.modifiers.shift {
                                len - 1
                            } else {
                                1
                            };
                            let next = order[(current + offset) % len];
                            window.focus(
                                &view.focus[if view.busy && (11..=13).contains(&next) {
                                    10
                                } else {
                                    next
                                }],
                                cx,
                            );
                        }
                        cx.stop_propagation();
                        cx.notify();
                    });
                }),
        ))
    }
}

fn same_session(client: &Client, session: &Value) -> Result<(), String> {
    let status = commands::dispatch(Request::Status, client)?;
    if status["connectionId"] == *session && status["phase"] == "Connected" {
        Ok(())
    } else {
        Err("The connection changed. Try again.".into())
    }
}

async fn network(
    client: Client,
    mode: usize,
    cx: &mut AsyncApp,
) -> Result<Vec<(String, String)>, String> {
    let sizes: &[u16] = match mode {
        2 => &[1280, 1360, 1400, 1420, 1450, 1492, 1500],
        1 => &[0; 16],
        _ => &[0; 5],
    };
    let mut lines = Vec::new();
    let mut received = 0;
    let mut max = 0;
    for (i, &size) in sizes.iter().enumerate() {
        let ttl = if mode == 1 { (i + 1) as u8 } else { 64 };
        let (reply, hop) = client
            .run(move |client| commands::network_echo(client, ttl, size))
            .await?;
        if reply {
            received += 1;
            max = size;
        }
        if mode == 1 {
            lines.push(((i + 1).to_string(), hop.unwrap_or_else(|| "*".into())));
            if reply {
                break;
            }
        }
        if i + 1 != sizes.len() {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
        }
    }
    if mode == 0 {
        lines.push((PROBES[0].into(), format!("{}%", 100 - received * 20)));
    }
    if mode == 2 {
        lines.push((
            "Largest acknowledged IPv4 packet".into(),
            if max == 0 {
                "—".into()
            } else {
                max.to_string()
            },
        ));
    }
    Ok(lines)
}
