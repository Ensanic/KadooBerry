//! Native split-tunneling editor. Drafts are validated and applied through the shared backend.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::LazyLock,
};

use gpui::{prelude::*, *};
use kadooberry::{Client, Preferences, Request, Rules, RunningApp, commands};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::design::{self, Button, Locale, Palette, input::TextInput};

#[derive(Deserialize)]
struct Country {
    code: String,
    name: String,
    prefixes: usize,
}

static SERVICES: LazyLock<BTreeMap<String, Vec<String>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../windows/web/i18n/services.json"))
        .expect("checked-in service rule catalog must be valid")
});

#[derive(Serialize, Deserialize)]
struct Preset {
    version: u8,
    countries: Vec<String>,
    networks: Vec<String>,
    direct: Vec<String>,
    blocked: Vec<String>,
}

impl Preset {
    fn from_rules(rules: &Rules) -> Self {
        Self {
            version: 1,
            countries: rules.countries.iter().cloned().collect(),
            networks: rules.networks.iter().cloned().collect(),
            direct: rules.direct.iter().cloned().collect(),
            blocked: rules.blocked.iter().cloned().collect(),
        }
    }

    fn read(text: &str, mut draft: Rules) -> Result<Rules, String> {
        let invalid = || "Could not read a valid routing preset".to_owned();
        if text.encode_utf16().take(256_001).count() > 256_000 {
            return Err(invalid());
        }
        let preset: Self = serde_json::from_str(text).map_err(|_| invalid())?;
        if preset.version != 1
            || [
                &preset.countries,
                &preset.networks,
                &preset.direct,
                &preset.blocked,
            ]
            .iter()
            .any(|list| list.len() > 4096)
        {
            return Err(invalid());
        }
        draft.countries = preset.countries.into_iter().collect();
        draft.networks = preset.networks.into_iter().collect();
        draft.direct = preset.direct.into_iter().collect();
        draft.blocked = preset.blocked.into_iter().collect();
        commands::validate_routes(draft).map_err(|_| invalid())
    }
}

#[derive(Clone, Copy)]
enum RuleList {
    Networks,
    Direct,
    Blocked,
    Apps,
}

impl RuleList {
    fn get(self, draft: &mut Rules) -> &mut BTreeSet<String> {
        match self {
            Self::Networks => &mut draft.networks,
            Self::Direct => &mut draft.direct,
            Self::Blocked => &mut draft.blocked,
            Self::Apps if draft.only_listed => &mut draft.only_apps,
            Self::Apps => &mut draft.bypass_apps,
        }
    }
}

enum Dialog {
    Services,
    Simulator(Value),
    Preset(Box<Rules>),
}

pub struct Split {
    client: Client,
    p: Palette,
    l: Locale,
    prefs: Option<Preferences>,
    draft: Rules,
    countries: Vec<Country>,
    apps: Vec<RunningApp>,
    row_focus: HashMap<String, FocusHandle>,
    fields: [Entity<TextInput>; 6],
    focus: HashMap<&'static str, FocusHandle>,
    tab: usize,
    direct: bool,
    service: usize,
    dialog: Option<Dialog>,
    live: bool,
    can_change_tun: bool,
    saving: bool,
    apps_busy: bool,
    loaded_apps: bool,
    running_test: bool,
    error: Option<String>,
    notice: Option<&'static str>,
    _field_subscriptions: [Subscription; 6],
}

const HINTS: [&str; 6] = [
    "IPv4, IPv6 or CIDR range",
    "Search by name or country code",
    "example.com",
    "Executable name, e.g. chrome.exe",
    "Search apps",
    "example.org",
];
const FOCUS: &[&str] = &[
    "ip-tab",
    "domain-tab",
    "app-tab",
    "ip-switch",
    "domains-switch",
    "apps-switch",
    "ads-switch",
    "add-range",
    "service-rules",
    "rule-direct",
    "rule-block",
    "add-domain",
    "copy-preset",
    "paste-preset",
    "use-tun",
    "bypass",
    "only",
    "browse",
    "refresh-apps",
    "add-exe",
    "manual-app",
    "open-test",
    "run-test",
    "save-rules",
    "close-dialog",
    "service-prev",
    "service-next",
    "service-direct",
    "service-block",
    "service-remove",
    "replace",
];

impl Split {
    pub fn new(client: Client, l: Locale, p: Palette, cx: &mut Context<Self>) -> Self {
        let fields = HINTS.map(|hint| cx.new(|cx| TextInput::new(l.text(hint), "".into(), p, cx)));
        let subscriptions = fields
            .each_ref()
            .map(|field| cx.observe(field, |_, _, cx| cx.notify()));
        let mut view = Self {
            client,
            l,
            p,
            prefs: None,
            draft: Rules::default(),
            countries: Vec::new(),
            apps: Vec::new(),
            row_focus: HashMap::new(),
            fields,
            focus: FOCUS.iter().map(|id| (*id, cx.focus_handle())).collect(),
            tab: 0,
            direct: true,
            service: 0,
            dialog: None,
            live: false,
            can_change_tun: false,
            saving: true,
            apps_busy: false,
            loaded_apps: false,
            running_test: false,
            error: None,
            notice: None,
            _field_subscriptions: subscriptions,
        };
        view.load(cx);
        view
    }

    pub fn appearance(&mut self, p: Palette, l: Locale, cx: &mut Context<Self>) {
        self.p = p;
        self.l = l;
        for (field, placeholder) in self.fields.iter().zip(HINTS) {
            field.update(cx, |field, cx| {
                field.appearance(p, l.text(placeholder));
                cx.notify();
            });
        }
        cx.notify();
    }

    pub fn dirty(&self) -> bool {
        self.prefs
            .as_ref()
            .is_some_and(|prefs| prefs.rules != self.draft)
    }

    fn read(value: Value) -> Result<(Preferences, bool, bool), String> {
        let mut value = value;
        let prefs = serde_json::from_value(value["preferences"].take())
            .map_err(|error| error.to_string())?;
        let phase = value["status"]["phase"].as_str().unwrap_or_default();
        let live = phase == "Connected";
        let can_change_tun = !(matches!(phase, "Connected" | "Paused" | "Reconnecting")
            || value["status"]["blocked"] == true);
        Ok((prefs, live, can_change_tun))
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(|client| {
                    let profile = Self::read(commands::dispatch(Request::Load, client)?)?;
                    let countries: Vec<Country> = serde_json::from_value(commands::countries()?)
                        .map_err(|error| error.to_string())?;
                    Ok((profile, countries))
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.saving = false;
                match result {
                    Ok(((prefs, live, change), countries)) => {
                        view.draft = prefs.rules.clone();
                        view.prefs = Some(prefs);
                        view.live = live;
                        view.can_change_tun = change;
                        view.countries = countries;
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn status(&mut self, phase: &str, blocked: bool, cx: &mut Context<Self>) {
        self.live = phase == "Connected";
        self.can_change_tun =
            !(blocked || matches!(phase, "Connected" | "Paused" | "Reconnecting"));
        cx.notify();
    }

    fn configure(&mut self, enable_tun: bool, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.saving = true;
        self.error = None;
        self.notice = None;
        let draft = self.draft.clone();
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| {
                    let (mut preferences, _, can_change) =
                        Self::read(commands::dispatch(Request::Load, client)?)?;
                    if enable_tun {
                        if !can_change {
                            return Err("Disconnect before changing connection mode.".into());
                        }
                        preferences.tun = true;
                        preferences.system_proxy = false;
                        preferences.vpn_bridge = false;
                    } else {
                        preferences.rules = draft;
                    }
                    Self::read(commands::dispatch(
                        Request::Configure { preferences },
                        client,
                    )?)
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.saving = false;
                match result {
                    Ok((prefs, live, change)) => {
                        if !enable_tun {
                            view.draft = prefs.rules.clone();
                        }
                        view.prefs = Some(prefs);
                        view.live = live;
                        view.can_change_tun = change;
                        view.notice = Some(if enable_tun {
                            "TUN mode is on for your next connection"
                        } else {
                            "Routing rules saved"
                        });
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn load_apps(&mut self, cx: &mut Context<Self>) {
        if self.apps_busy {
            return;
        }
        self.apps_busy = true;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(|_| commands::running_apps()).await;
            let _ = view.update(cx, |view, cx| {
                view.apps_busy = false;
                match result {
                    Ok(apps) => {
                        view.apps = apps;
                        view.loaded_apps = true;
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn browse(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(|_| commands::browse_app()).await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(Some(app)) if !view.saving => {
                        view.add_app(app);
                    }
                    Ok(_) => {}
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn add_app(&mut self, app: String) {
        let set = RuleList::Apps.get(&mut self.draft);
        if !set.iter().any(|item| item.eq_ignore_ascii_case(&app)) {
            set.insert(app);
        }
    }

    fn field(&self, i: usize, cx: &Context<Self>) -> String {
        self.fields[i].read(cx).value().trim().to_string()
    }

    fn clear(&mut self, i: usize, cx: &mut Context<Self>) {
        let field = &self.fields[i];
        field.update(cx, |field, cx| field.clear(cx));
    }

    fn submit_field(&mut self, i: usize, cx: &mut Context<Self>) {
        let value = self.field(i, cx);
        if value.is_empty() || self.saving {
            return;
        }
        match i {
            0 => {
                self.draft.networks.insert(value);
            }
            2 => {
                let value = value.trim_end_matches('.').to_ascii_lowercase();
                let mut check = Rules::default();
                check.direct.insert(value.clone());
                if let Err(error) = commands::validate_routes(check) {
                    self.error = Some(error);
                    cx.notify();
                    return;
                }
                let (target, other) = if self.direct {
                    (&mut self.draft.direct, &mut self.draft.blocked)
                } else {
                    (&mut self.draft.blocked, &mut self.draft.direct)
                };
                other.remove(&value);
                target.insert(value);
            }
            3 => self.add_app(value),
            _ => return,
        }
        self.error = None;
        self.clear(i, cx);
        cx.notify();
    }

    fn copy_preset(&mut self, cx: &mut Context<Self>) {
        match serde_json::to_string(&Preset::from_rules(&self.draft)) {
            Ok(text) => {
                cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
                self.notice = Some("Preset copied");
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn paste_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = cx
            .read_clipboard(ClipboardKind::Standard)
            .and_then(|item| item.text())
            .ok_or_else(|| "Clipboard unavailable".to_owned())
            .and_then(|text| Preset::read(&text, self.draft.clone()));
        self.error = None;
        match result {
            Ok(rules) => {
                self.dialog = Some(Dialog::Preset(Box::new(rules)));
                self.focus["close-dialog"].focus(window, cx);
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn simulate(&mut self, cx: &mut Context<Self>) {
        if self.dirty() || self.running_test {
            return;
        }
        self.running_test = true;
        self.error = None;
        let target = self.field(5, cx);
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| commands::simulate_route(target, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.running_test = false;
                if let Some(Dialog::Simulator(value)) = &mut view.dialog {
                    match result {
                        Ok(result) => *value = result,
                        Err(error) => {
                            *value = Value::Null;
                            view.error = Some(error);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn button(
        &self,
        id: &'static str,
        label: &str,
        style: Button,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let view = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                &self.focus[id],
                selected,
                disabled,
            ),
            disabled,
            move |window, cx| {
                let _ = view.update(cx, |view, cx| action(view, window, cx));
            },
        )
    }

    fn row_focus(&mut self, key: &str, cx: &Context<Self>) -> FocusHandle {
        self.row_focus
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn listing_row(
        &self,
        focus: &FocusHandle,
        label: SharedString,
        detail: String,
        icon: AnyElement,
        selected: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self) + 'static,
    ) -> Stateful<Div> {
        let p = self.p;
        let l = self.l;
        let row = design::button(
            "listing-row",
            l.text(if selected { "✓" } else { "○" }),
            p,
            Button::Secondary,
            focus,
            selected,
            self.saving,
        )
        .flex_row_reverse()
        .w_full()
        .justify_end()
        .gap(px(12.))
        .min_h(px(47.))
        .child(
            l.row().flex_1().min_w_0().child(icon).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(label))
                    .child(
                        div()
                            .text_size(gpui::rems((12.) / 16.))
                            .text_color(rgb(p.muted))
                            .truncate()
                            .child(detail),
                    ),
            ),
        );
        let view = cx.weak_entity();
        design::activate(row, self.saving, move |_, cx| {
            let _ = view.update(cx, |view, cx| {
                action(view);
                cx.notify();
            });
        })
    }

    fn section(
        &self,
        id: &'static str,
        heading: &str,
        description: &str,
        enabled: bool,
        cx: &Context<Self>,
        change: impl Fn(&mut Rules) + 'static,
    ) -> Div {
        let target = cx.weak_entity();
        let toggle = design::activate(
            design::toggle(self.p, self.l, enabled, &self.focus[id]),
            self.saving,
            move |_, cx| {
                let _ = target.update(cx, |view, cx| {
                    change(&mut view.draft);
                    cx.notify();
                });
            },
        );
        self.l
            .row()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.l.text(heading)),
                    )
                    .child(
                        div()
                            .text_color(rgb(self.p.muted))
                            .whitespace_normal()
                            .child(self.l.text(description)),
                    ),
            )
            .child(div().id(id).child(toggle))
    }

    fn tags(&mut self, which: RuleList, cx: &Context<Self>) -> Stateful<Div> {
        let group = match which {
            RuleList::Networks => "networks",
            RuleList::Direct => "direct",
            RuleList::Blocked => "blocked",
            RuleList::Apps => "apps",
        };
        let values: Vec<String> = which.get(&mut self.draft).iter().cloned().collect();
        let mut area = self.l.row().id(group).flex_wrap();
        for item in values {
            let key = format!("{group}:{item}");
            let focus = self.row_focus(&key, cx);
            let label = format!("{item} ×");
            let target = cx.weak_entity();
            let button = design::button(
                "remove-tag",
                label.into(),
                self.p,
                Button::Secondary,
                &focus,
                false,
                self.saving,
            );
            area = area.child(div().id(SharedString::from(key)).child(design::activate(
                button,
                self.saving,
                move |_, cx| {
                    let _ = target.update(cx, |view, cx| {
                        which.get(&mut view.draft).remove(&item);
                        cx.notify();
                    });
                },
            )));
        }
        area
    }

    fn entry(&self, i: usize, id: &'static str, label: &str, cx: &Context<Self>) -> Div {
        self.l
            .row()
            .child(div().flex_1().child(self.fields[i].clone()))
            .child(self.button(
                id,
                label,
                Button::Secondary,
                false,
                self.saving,
                cx,
                move |view, _, cx| view.submit_field(i, cx),
            ))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "enter" && !view.saving {
                    view.submit_field(i, cx);
                    cx.stop_propagation();
                }
            }))
    }

    fn ip(&mut self, cx: &Context<Self>) -> Div {
        let mut body = design::card(self.p).gap(px(12.)).child(self.section(
            "ip-switch",
            "Bypass the VPN",
            "These destinations connect directly and can see your regular IP address.",
            self.draft.ip_enabled,
            cx,
            |draft| draft.ip_enabled = !draft.ip_enabled,
        ));
        if !self.draft.ip_enabled {
            return body;
        }
        let query = self.field(1, cx).to_lowercase();
        let rows: Vec<_> = self
            .countries
            .iter()
            .filter_map(|country| {
                let title = self.l.text(&country.name);
                (query.is_empty()
                    || country.name.to_lowercase().contains(&query)
                    || title.contains(&query)
                    || country.code.eq_ignore_ascii_case(&query))
                .then(|| (country.code.clone(), title, country.prefixes))
            })
            .collect();
        let mut results = div()
            .id("country-list")
            .max_h(px(275.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.));
        if rows.is_empty() {
            results = results.child(self.l.text("No countries found"));
        }
        for (code, name, prefixes) in rows {
            let selected = self.draft.countries.contains(&code);
            let focus = self.row_focus(&code, cx);
            let detail = format!("{code} · {prefixes} {}", self.l.text("ranges"));
            results = results.child(div().id(SharedString::from(code.clone())).child(
                self.listing_row(
                    &focus,
                    name,
                    detail,
                    design::flag(&code).into_any_element(),
                    selected,
                    cx,
                    move |view| {
                        if !view.draft.countries.remove(&code) {
                            view.draft.countries.insert(code.clone());
                        }
                    },
                ),
            ));
        }
        body = body
            .child(self.entry(0, "add-range", "Add range", cx))
            .child(self.tags(RuleList::Networks, cx))
            .child(
                self.l
                    .row()
                    .child(self.l.text("Countries and territories"))
                    .child(div().text_color(rgb(self.p.muted)).child(format!(
                        "{} {}",
                        self.draft.countries.len(),
                        self.l.text("selected")
                    ))),
            )
            .child(self.fields[1].clone())
            .child(
                div()
                    .text_color(rgb(self.p.muted))
                    .text_size(gpui::rems((13.) / 16.))
                    .child(self.l.text(
                        "Offline IP data by DB-IP.com, December 2026. Locations are approximate.",
                    )),
            )
            .child(results);
        body
    }

    fn domains(&mut self, cx: &Context<Self>) -> Div {
        let body = design::card(self.p).gap(px(12.)).child(self.section("domains-switch", "Domain routing",
            "Includes subdomains when the hostname is visible. Blocking takes priority. Direct traffic exposes your regular IP.",
            self.draft.domains_enabled, cx, |draft| draft.domains_enabled = !draft.domains_enabled));
        if !self.draft.domains_enabled {
            return body;
        }
        let direct = self.button(
            "rule-direct",
            "Direct",
            Button::Tab,
            self.direct,
            false,
            cx,
            |view, _, cx| {
                view.direct = true;
                cx.notify();
            },
        );
        let blocked = self.button(
            "rule-block",
            "Block",
            Button::Tab,
            !self.direct,
            false,
            cx,
            |view, _, cx| {
                view.direct = false;
                cx.notify();
            },
        );
        body.child(self.section("ads-switch", "Block ads and trackers", "", self.draft.block_ads, cx, |draft| draft.block_ads = !draft.block_ads))
            .child(self.button("service-rules", "Service rules", Button::Plain, false, self.saving, cx, |view, window, cx| {
                view.dialog = Some(Dialog::Services);
                view.focus["close-dialog"].focus(window, cx);
                cx.notify();
            }))
            .child(design::tabs(self.p, self.l).child(direct).child(blocked))
            .child(self.entry(2, "add-domain", "Add", cx))
            .child(self.l.text("Direct")).child(self.tags(RuleList::Direct, cx))
            .child(self.l.text("Blocked")).child(self.tags(RuleList::Blocked, cx))
            .child(design::card(self.p).gap(px(8.)).child(self.l.text("Routing preset"))
                .child(div().text_color(rgb(self.p.muted)).child(self.l.text("Transfer countries, IP ranges and domain rules between devices. Server credentials and app lists stay here.")))
                .child(self.l.row()
                    .child(self.button("copy-preset", "Copy preset", Button::Secondary, false, false, cx, |view, _, cx| view.copy_preset(cx)))
                    .child(self.button("paste-preset", "Paste preset", Button::Secondary, false, self.saving, cx, Self::paste_preset))))
    }

    fn apps(&mut self, cx: &Context<Self>) -> Div {
        let mut body = design::card(self.p).gap(px(12.)).child(self.section(
            "apps-switch",
            "App routing",
            "Choose which apps use the VPN. Country and IP exceptions take priority.",
            self.draft.apps_enabled,
            cx,
            |draft| draft.apps_enabled = !draft.apps_enabled,
        ));
        if !self.prefs.as_ref().is_some_and(|prefs| prefs.tun) {
            body = body.child(self.l.row().justify_between()
                .child(div().flex_1().min_w_0().whitespace_normal().text_color(rgb(self.p.muted)).child(self.l.text("App routing needs TUN mode. In Local proxy mode, only apps you set up yourself use the VPN.")))
                .child(self.button("use-tun", "Use TUN mode", Button::Secondary, false, !self.can_change_tun || self.saving, cx,
                    |view, _, cx| view.configure(true, cx)).flex_none()));
        }
        if !self.draft.apps_enabled {
            return body;
        }
        let query = self.field(4, cx).to_lowercase();
        let rows: Vec<_> = self
            .apps
            .iter()
            .filter(|app| {
                query.is_empty()
                    || app.exe.to_lowercase().contains(&query)
                    || app.title.to_lowercase().contains(&query)
            })
            .map(|app| {
                (
                    app.exe.clone(),
                    app.title.clone(),
                    app.windowed,
                    app.running,
                )
            })
            .collect();
        let mut list = div()
            .id("running-apps-list")
            .max_h(px(225.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.));
        if rows.is_empty() {
            let hint = if self.apps_busy {
                "Loading…"
            } else if self.apps.is_empty() {
                "No apps found. Use Browse app to choose an executable."
            } else {
                "No matching apps"
            };
            list = list.child(self.l.text(hint));
        }
        for (exe, title, windowed, running) in rows {
            let selected = RuleList::Apps
                .get(&mut self.draft)
                .iter()
                .any(|item| item.eq_ignore_ascii_case(&exe));
            let key = format!("app:{exe}");
            let focus = self.row_focus(&key, cx);
            let detail = if running {
                format!("{exe} · {}", self.l.text("Running"))
            } else {
                exe.clone()
            };
            list = list.child(
                div().id(SharedString::from(key)).child(
                    self.listing_row(
                        &focus,
                        title.into(),
                        detail,
                        design::icon(
                            if windowed { "monitor" } else { "apps" },
                            self.l,
                            19.,
                            self.p.muted,
                        )
                        .into_any_element(),
                        selected,
                        cx,
                        move |view| {
                            if selected {
                                RuleList::Apps
                                    .get(&mut view.draft)
                                    .retain(|item| !item.eq_ignore_ascii_case(&exe));
                            } else {
                                view.add_app(exe.clone());
                            }
                        },
                    ),
                ),
            );
        }
        body.child(
            self.l
                .row()
                .flex_wrap()
                .child(
                    design::tabs(self.p, self.l)
                        .child(self.button(
                            "bypass",
                            "Bypass listed",
                            Button::Tab,
                            !self.draft.only_listed,
                            self.saving,
                            cx,
                            |view, _, cx| {
                                view.draft.only_listed = false;
                                cx.notify();
                            },
                        ))
                        .child(self.button(
                            "only",
                            "Tunnel only listed",
                            Button::Tab,
                            self.draft.only_listed,
                            self.saving,
                            cx,
                            |view, _, cx| {
                                view.draft.only_listed = true;
                                cx.notify();
                            },
                        )),
                )
                .child(self.button(
                    "browse",
                    "Browse app",
                    Button::Secondary,
                    false,
                    self.saving,
                    cx,
                    |view, _, cx| view.browse(cx),
                )),
        )
        .child(self.tags(RuleList::Apps, cx))
        .child(
            self.l
                .row()
                .justify_between()
                .child(self.l.text("Apps on this computer"))
                .child(self.button(
                    "refresh-apps",
                    "Refresh apps",
                    Button::Plain,
                    false,
                    self.apps_busy,
                    cx,
                    |view, _, cx| view.load_apps(cx),
                )),
        )
        .child(self.fields[4].clone())
        .child(list)
        .child(self.l.text("Or enter an executable name manually"))
        .child(self.entry(3, "add-exe", "Add", cx))
    }
}

impl Render for Split {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let mut content = div()
            .id("split-scroll")
            .flex()
            .flex_col()
            .gap(px(14.))
            .px(design::page_inset(window))
            .pt(px(26.))
            .pb(px(40.))
            .size_full()
            .overflow_y_scroll()
            .child(
                l.typography(div(), 26., 1.2, FontWeight::SEMIBOLD)
                    .child(l.text("Split tunneling")),
            );
        content = content.children(crate::guide::banner(cx));
        if self.prefs.is_none() {
            return div()
                .size_full()
                .child(content.child(l.text(self.error.as_deref().unwrap_or("Loading…"))));
        }
        let dirty = self.dirty();
        let tun = self.prefs.as_ref().is_some_and(|prefs| prefs.tun);
        let ip = if self.draft.ip_enabled {
            self.draft.networks.len() + self.draft.countries.len()
        } else {
            0
        };
        let direct = if self.draft.domains_enabled {
            self.draft.direct.len()
        } else {
            0
        };
        let blocked = if self.draft.domains_enabled {
            self.draft.blocked.len() + usize::from(self.draft.block_ads)
        } else {
            0
        };
        let apps = if self.draft.apps_enabled && tun {
            RuleList::Apps.get(&mut self.draft).len()
        } else {
            0
        };
        let (direct_apps, vpn_apps) = if self.draft.only_listed {
            (0, apps)
        } else {
            (apps, 0)
        };
        let summary = [
            (p.good, "Direct", ip + direct + direct_apps),
            (p.primary, "VPN", vpn_apps),
            (p.danger, "Blocked", blocked),
        ]
        .into_iter()
        .fold(l.row(), |row, (color, label, count)| {
            row.child(
                div()
                    .rounded_full()
                    .bg(rgb(p.surface))
                    .text_color(rgb(color))
                    .px(px(10.))
                    .child(format!("{} {count}", l.text(label))),
            )
        });
        content = content.child(l.row().justify_between().child(summary).child(self.button(
            "open-test",
            "Test route",
            Button::Secondary,
            false,
            dirty || self.saving,
            cx,
            |view, window, cx| {
                view.error = None;
                view.dialog = Some(Dialog::Simulator(Value::Null));
                view.fields[5].focus_handle(cx).focus(window, cx);
                cx.notify();
            },
        )));
        let tabs = [
            ("ip-tab", "IP ranges", ip),
            ("domain-tab", "Domains", direct + blocked),
            ("app-tab", "Apps", apps),
        ]
        .into_iter()
        .enumerate()
        .fold(design::tabs(p, l), |row, (i, (id, label, count))| {
            row.child(
                self.button(
                    id,
                    label,
                    Button::Tab,
                    self.tab == i,
                    false,
                    cx,
                    move |view, _, cx| {
                        view.tab = i;
                        if i == 2 && !view.loaded_apps {
                            view.load_apps(cx);
                        }
                        cx.notify();
                    },
                )
                .child(
                    div()
                        .text_size(gpui::rems((12.) / 16.))
                        .text_color(rgb(p.muted))
                        .child(format!(" {count}")),
                ),
            )
        });
        content = content
            .child(tabs)
            .child(match self.tab {
                0 => self.ip(cx),
                1 => self.domains(cx),
                _ => self.apps(cx),
            })
            .child(
                l.row()
                    .justify_between()
                    .child(div().text_color(rgb(p.muted)).child(l.text(if dirty {
                        "Unsaved changes"
                    } else {
                        "Saved on this device"
                    })))
                    .child(self.button(
                        "save-rules",
                        if self.live {
                            "Save and reconnect"
                        } else {
                            "Save rules"
                        },
                        Button::Primary,
                        false,
                        !dirty || self.saving,
                        cx,
                        |view, _, cx| view.configure(false, cx),
                    )),
            );
        if let Some(notice) = self.notice {
            content = content.child(div().text_color(rgb(p.good)).child(l.text(notice)));
        }
        if self.dialog.is_none() {
            if let Some(error) = &self.error {
                content = content.child(div().text_color(rgb(p.danger)).child(l.text(error)));
            }
            return div().size_full().child(content);
        }
        let dialog = self.dialog.as_ref().unwrap();
        let title = match dialog {
            Dialog::Services => "Service rules",
            Dialog::Simulator(_) => "Test a route",
            Dialog::Preset(_) => "Routing preset",
        };
        let mut sheet = div().flex().flex_col().gap(px(12.)).child(
            l.row()
                .justify_between()
                .child(
                    l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                        .child(l.text(title)),
                )
                .child(self.button(
                    "close-dialog",
                    "Close",
                    Button::Plain,
                    false,
                    false,
                    cx,
                    |view, _, cx| {
                        view.dialog = None;
                        cx.notify();
                    },
                )),
        );
        let keys: &[&str] = match dialog {
            Dialog::Services => {
                let services = &*SERVICES;
                let (name, domains) = services
                    .iter()
                    .nth(self.service)
                    .expect("valid service index");
                sheet = sheet
                    .child(l.text("Direct traffic exposes your regular IP. Reconnect to apply."))
                    .child(
                        l.row()
                            .justify_between()
                            .child(self.button(
                                "service-prev",
                                "Previous",
                                Button::Secondary,
                                false,
                                false,
                                cx,
                                |view, _, cx| {
                                    view.service =
                                        (view.service + SERVICES.len() - 1) % SERVICES.len();
                                    cx.notify();
                                },
                            ))
                            .child(l.text(name))
                            .child(self.button(
                                "service-next",
                                "Next",
                                Button::Secondary,
                                false,
                                false,
                                cx,
                                |view, _, cx| {
                                    view.service = (view.service + 1) % SERVICES.len();
                                    cx.notify();
                                },
                            )),
                    )
                    .child(div().text_color(rgb(p.muted)).child(domains.join(" · ")));
                let mut actions = l.row().flex_wrap();
                for (id, label, selection) in [
                    ("service-direct", "Direct", Some(RuleList::Direct)),
                    ("service-block", "Block", Some(RuleList::Blocked)),
                    ("service-remove", "Remove rules", None),
                ] {
                    actions = actions.child(self.button(
                        id,
                        label,
                        Button::Secondary,
                        false,
                        self.saving,
                        cx,
                        move |view, _, cx| {
                            let (_, domains) = SERVICES
                                .iter()
                                .nth(view.service)
                                .expect("valid service index");
                            for domain in domains {
                                view.draft.direct.remove(domain);
                                view.draft.blocked.remove(domain);
                            }
                            if let Some(selection) = selection {
                                selection
                                    .get(&mut view.draft)
                                    .extend(domains.iter().cloned());
                            }
                            view.dialog = None;
                            cx.notify();
                        },
                    ));
                }
                sheet = sheet.child(actions);
                &[
                    "close-dialog",
                    "service-prev",
                    "service-next",
                    "service-direct",
                    "service-block",
                    "service-remove",
                ]
            }
            Dialog::Simulator(result) => {
                sheet = sheet.child(l.text("Preview saved IP and domain rules offline. App rules, DNS lookups and country matches are excluded."))
                    .child(self.fields[5].clone()).child(self.button("run-test", "Test route", Button::Primary, false, self.running_test, cx,
                        |view, _, cx| view.simulate(cx)));
                if let Some(action) = result["action"].as_str() {
                    let (label, color) = match action {
                        "block" => ("Blocked", p.danger),
                        "direct" => ("Direct", p.good),
                        _ => ("VPN", p.primary),
                    };
                    sheet = sheet
                        .child(div().text_color(rgb(color)).child(format!(
                            "{} · {}",
                            l.text(label),
                            result["matchedRule"].as_str().unwrap_or_default()
                        )))
                        .child(l.text(result["reason"].as_str().unwrap_or_default()));
                }
                &["close-dialog", "run-test"]
            }
            Dialog::Preset(rules) => {
                sheet = sheet.child(format!("Replace destinations with {} countries, {} ranges, {} direct and {} blocked domains? Direct traffic can reveal your IP.",
                    rules.countries.len(), rules.networks.len(), rules.direct.len(), rules.blocked.len()))
                    .child(self.button("replace", "Replace", Button::Primary, false, false, cx, |view, _, cx| {
                        if let Some(Dialog::Preset(rules)) = view.dialog.take() {
                            view.draft = *rules;
                            view.notice = Some("Review and save the new rules");
                            cx.notify();
                        }
                    }));
                &["close-dialog", "replace"]
            }
        };
        if let Some(error) = &self.error {
            sheet = sheet.child(div().text_color(rgb(p.danger)).child(l.text(error)));
        }
        let mut focus: Vec<_> = keys.iter().map(|id| self.focus[id].clone()).collect();
        let simulator = matches!(dialog, Dialog::Simulator(_));
        if simulator {
            focus.insert(1, self.fields[5].focus_handle(cx));
        }
        let overlay = design::sheet(p, l, sheet).on_key_down(cx.listener(
            move |view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.dialog = None;
                    cx.notify();
                    cx.stop_propagation();
                } else if event.keystroke.key == "tab" {
                    let index = focus.iter().position(|handle| handle.is_focused(window));
                    let next = if event.keystroke.modifiers.shift {
                        index.map_or(focus.len() - 1, |i| (i + focus.len() - 1) % focus.len())
                    } else {
                        index.map_or(0, |i| (i + 1) % focus.len())
                    };
                    focus[next].focus(window, cx);
                    cx.stop_propagation();
                } else if event.keystroke.key == "enter" && simulator && focus[1].is_focused(window)
                {
                    view.simulate(cx);
                    cx.stop_propagation();
                }
            },
        ));
        div().relative().size_full().child(content).child(overlay)
    }
}

#[cfg(test)]
mod tests {
    use super::{Preset, Rules};
    #[test]
    fn preset_preserves_app_rules_and_uses_backend_validation() {
        let mut rules = Rules::default();
        rules.only_listed = true;
        rules.only_apps.insert("allowed.exe".into());
        let input = r#"{"version":1,"countries":[],"networks":["192.0.2.1/24"],"direct":["example.org"],"blocked":[]}"#;
        let parsed = Preset::read(input, rules.clone()).unwrap();
        assert_eq!(parsed.only_apps, rules.only_apps);
        assert!(parsed.networks.contains("192.0.2.0/24"));
        assert!(Preset::read(&input.replace("example.org", "invalid"), rules).is_err());
    }
}
