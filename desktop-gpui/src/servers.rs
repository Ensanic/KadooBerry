//! Server list, subscription history, and compatible chain editor.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, LazyLock},
};

use base64::Engine as _;
use futures::{StreamExt, stream};
use gpui::{prelude::*, *};
use kadooberry::{Client, Request, ServerEdit, commands};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::design::{self, Button, Locale, Palette, input::TextInput};
use crate::free_configs::{Connected, FreeConfigs};
use crate::protected_links::{self, ProtectedLinks};

#[derive(Deserialize)]
struct Country {
    code: String,
    name: String,
}
static COUNTRIES: LazyLock<Vec<Country>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../app/src/main/assets/countries.json"))
        .expect("valid checked-in country catalog")
});

fn country(name: &str) -> Option<&'static Country> {
    let regional = |ch: char| (0x1f1e6..=0x1f1ff).contains(&(ch as u32));
    let mut following = name.chars().skip(1);
    let emoji = name
        .chars()
        .zip(&mut following)
        .find_map(|(first, second)| {
            (regional(first) && regional(second)).then(|| {
                [first, second]
                    .map(|ch| (b'A' + (ch as u32 - 0x1f1e6) as u8) as char)
                    .into_iter()
                    .collect::<String>()
            })
        });
    let code = emoji
        .as_deref()
        .or_else(|| {
            let prefix = name.strip_prefix('[')?;
            let (code, _) = prefix.split_once(']')?;
            Some(code)
        })
        .or_else(|| {
            let code = name.get(..2)?;
            name.get(2..)?
                .trim_start()
                .starts_with(['-', '|', '·'])
                .then_some(code)
        });
    COUNTRIES.iter().find(|country| match code {
        Some(code) => country.code == code,
        None => {
            name == country.name
                || name
                    .strip_prefix(&country.name)
                    .is_some_and(|rest| rest.starts_with(' '))
        }
    })
}

pub(crate) fn country_name(code: &str) -> Option<&'static str> {
    COUNTRIES
        .iter()
        .find(|country| country.code == code)
        .map(|country| country.name.as_str())
}

pub(crate) fn country_code(name: &str) -> Option<&'static str> {
    country(name).map(|country| country.code.as_str())
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Model {
    servers: Vec<Server>,
    selected: Option<String>,
    subscriptions: Vec<String>,
    subscription_history: BTreeMap<String, Vec<Value>>,
    usage: BTreeMap<String, Value>,
    chain: Vec<String>,
    preferences: Value,
    status: Value,
}

impl Model {
    fn quiet(&self) -> bool {
        self.preferences["ultraLowUsage"] == true
    }
    fn active(&self) -> bool {
        self.status["blocked"] == true
            || matches!(
                self.status["phase"].as_str(),
                Some("Connected" | "Paused" | "Reconnecting")
            )
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Server {
    id: String,
    name: String,
    group: String,
    protocol: String,
    notes: String,
    tags: String,
    favorite: bool,
    locked: bool,
    chain_compatible: bool,
    #[serde(default)]
    host: String,
    port: u16,
    sni: String,
    fingerprint: String,
}

impl Server {
    fn detail(&self, l: Locale) -> String {
        if self.locked {
            return format!("{} · {}", self.protocol, l.text("Protected"));
        }
        if self.host.contains(':') {
            format!("{} · [{}]:{}", self.protocol, self.host, self.port)
        } else {
            format!("{} · {}:{}", self.protocol, self.host, self.port)
        }
    }

    fn tags(&self) -> BTreeSet<String> {
        self.tags
            .split_whitespace()
            .map(str::to_owned)
            .chain(
                self.notes
                    .split_whitespace()
                    .filter_map(|tag| tag.strip_prefix('#'))
                    .filter(|tag| {
                        !tag.is_empty()
                            && tag.chars().count() <= 32
                            && tag.chars().all(|ch| {
                                ch.is_alphanumeric() || matches!(ch, '_' | '-' | '\u{200c}')
                            })
                    })
                    .map(str::to_lowercase),
            )
            .collect()
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default)]
struct ListPreferences {
    sort_by_ping: bool,
    auto_clean: bool,
}
impl ListPreferences {
    const FILE: &str = "ui-server-list.json";
    fn load(client: &Client) -> Result<Self, String> {
        let path = client.native_ui_directory()?.join(Self::FILE);
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }
    fn save(self, client: &Client) -> Result<(), String> {
        let folder = client.native_ui_directory()?;
        let data = serde_json::to_vec(&self).map_err(|error| error.to_string())?;
        crate::settings_guard::save_file(&folder, Self::FILE, &data)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BatchMode {
    Test,
    Fastest,
    FirstReply,
    Country,
}

impl BatchMode {
    fn connects(self) -> bool {
        matches!(self, Self::FirstReply | Self::Country)
    }
}

#[derive(Clone)]
struct DragHop {
    id: String,
    name: String,
    palette: Palette,
}

impl Render for DragHop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(9.))
            .bg(rgb(self.palette.tonal))
            .text_color(rgb(self.palette.text))
            .child(self.name.clone())
    }
}

enum Sheet {
    Manage(String),
    Edit(String, [Entity<TextInput>; 7]),
    Share {
        link: String,
        qr: Option<Arc<Image>>,
    },
    Health {
        id: String,
        report: Value,
    },
    Outbound {
        id: String,
        original: String,
        editor: Entity<TextInput>,
    },
    Budget {
        id: String,
        data: Value,
        limit: Entity<TextInput>,
        enabled: bool,
    },
    History(String),
    Chain,
}
#[derive(Clone, Copy)]
enum Detail {
    Share,
    Health,
    Outbound,
    Budget,
}

const EDIT_FIELDS: [&str; 7] = [
    "Name",
    "Host",
    "Port",
    "TLS server name (SNI)",
    "TLS fingerprint",
    "Tags",
    "Notes",
];
const FILTERS: [&str; 4] = ["All groups", "All countries", "All protocols", "All tags"];
const FILTER_IDS: [&str; 4] = ["group", "country", "protocol", "tag"];

pub enum ServerEvent {
    Import,
    Connected,
}
pub struct Servers {
    client: Client,
    model: Model,
    l: Locale,
    p: Palette,
    search: Entity<TextInput>,
    chain_search: Entity<TextInput>,
    free_open: bool,
    free: Option<Entity<FreeConfigs>>,
    protected_links: Option<Entity<ProtectedLinks>>,
    protected_events: Option<Subscription>,
    _activation: Subscription,
    _free_observer: Option<Subscription>,
    filters: [String; 4],
    menu: Option<usize>,
    favorites: bool,
    list_preferences: ListPreferences,
    preference_write: bool,
    preferences_loaded: bool,
    failures: HashMap<String, u8>,
    more: bool,
    ping: HashMap<String, Result<u64, String>>,
    pending: BTreeSet<String>,
    focus: HashMap<String, FocusHandle>,
    busy: bool,
    error: Option<String>,
    notice: Option<String>,
    sheet: Option<Sheet>,
    chain: Vec<String>,
    batch: Option<Batch>,
    _probe: Option<Task<()>>,
    _health_probe: Option<Task<()>>,
    health_running: bool,
    health_status: Option<String>,
    focus_sheet: bool,
    queued_budget: Option<String>,
    _fields: [Subscription; 2],
}
impl EventEmitter<ServerEvent> for Servers {}

#[derive(Default)]
struct Batch {
    done: usize,
    total: usize,
    best: Option<(u64, String)>,
}

impl Servers {
    pub fn new(
        client: Client,
        l: Locale,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::new(l.text("Search servers"), "".into(), p, cx));
        let chain_search = cx.new(|cx| TextInput::new(l.text("Search servers"), "".into(), p, cx));
        let fields =
            [&search, &chain_search].map(|field| cx.observe(field, |_, _, cx| cx.notify()));
        let activation = cx.observe_window_activation(window, |view: &mut Self, window, cx| {
            if !window.is_window_active() {
                if let Some(raw) = &view.protected_links {
                    raw.update(cx, ProtectedLinks::mask);
                }
            }
        });
        let mut view = Self {
            client,
            l,
            p,
            model: Model::default(),
            search,
            chain_search,
            free_open: false,
            free: None,
            protected_links: None,
            protected_events: None,
            _activation: activation,
            _free_observer: None,
            filters: Default::default(),
            menu: None,
            favorites: false,
            list_preferences: ListPreferences::default(),
            preference_write: false,
            preferences_loaded: false,
            failures: HashMap::new(),
            more: false,
            ping: HashMap::new(),
            pending: BTreeSet::new(),
            focus: HashMap::new(),
            busy: false,
            error: None,
            notice: None,
            sheet: None,
            chain: Vec::new(),
            batch: None,
            _probe: None,
            _health_probe: None,
            health_running: false,
            health_status: None,
            focus_sheet: false,
            queued_budget: None,
            _fields: fields,
        };
        let client = view.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(ListPreferences::load).await;
            let _ = view.update(cx, |view, cx| {
                view.preferences_loaded = true;
                match result {
                    Ok(preferences) => view.list_preferences = preferences,
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        view.run(Request::Load, false, cx);
        view
    }

    pub fn appearance(&mut self, p: Palette, l: Locale, cx: &mut Context<Self>) {
        self.p = p;
        self.l = l;
        if let Some(view) = &self.free {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        if let Some(view) = &self.protected_links {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        for field in [&self.search, &self.chain_search] {
            field.update(cx, |field, cx| {
                field.appearance(p, l.text("Search servers"));
                cx.notify();
            });
        }
        cx.notify();
    }

    pub fn enter(&mut self, cx: &mut Context<Self>) {
        self.run(Request::Load, false, cx);
    }

    pub fn open_budget(&mut self, id: String, cx: &mut Context<Self>) {
        self.free_open = false;
        if self.busy {
            self.queued_budget = Some(id);
        } else if self.server(&id).is_some() {
            self.sheet = Some(Sheet::Manage(id.clone()));
            self.detail(id, Detail::Budget, cx);
        }
    }

    fn show_protected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view =
            cx.new(|cx| ProtectedLinks::new(self.client.clone(), self.l, self.p, window, cx));
        self.more = false;
        self.protected_events = Some(cx.subscribe_in(
            &view,
            window,
            |servers, _, _: &protected_links::Close, window, cx| {
                servers.protected_links = None;
                servers.protected_events = None;
                servers.focus("protected-links", cx).focus(window, cx);
                cx.notify();
            },
        ));
        self.protected_links = Some(view);
        cx.notify();
    }

    fn open_free(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.free.is_none() {
            let client = self.client.clone();
            let view = cx.new(|cx| FreeConfigs::new(client, self.p, self.l, window, cx));
            self._free_observer = Some(cx.subscribe(&view, |_, _, _: &Connected, cx| {
                cx.emit(ServerEvent::Connected)
            }));
            self.free = Some(view);
        }
        self.stop(cx);
        self.free_open = true;
        cx.notify();
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) {
        if let Some(free) = &self.free {
            free.update(cx, FreeConfigs::save_sources);
        }
        self.stop(cx);
        self.clear_health_task();
        self.queued_budget = None;
        self.protected_links = None;
        self.protected_events = None;
        self.more = false;
        self.sheet = None;
    }

    fn run(&mut self, request: Request, close: bool, cx: &mut Context<Self>) {
        self.run_operation(
            move |client| commands::dispatch(request, client),
            close,
            false,
            cx,
        );
    }

    fn run_operation(
        &mut self,
        operation: impl FnOnce(&Client) -> Result<Value, String> + Send + 'static,
        close: bool,
        connected: bool,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(operation).await;
            let _ = view.update(cx, |view, cx| {
                let success = result.is_ok();
                view.complete(result, close, cx);
                if success && connected {
                    cx.emit(ServerEvent::Connected);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn change_list_preferences(&mut self, next: ListPreferences, cx: &mut Context<Self>) {
        if self.preference_write || !self.preferences_loaded {
            return;
        }
        self.preference_write = true;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(move |client| next.save(client)).await;
            let _ = view.update(cx, |view, cx| {
                view.preference_write = false;
                match result {
                    Ok(()) => {
                        if next.auto_clean != view.list_preferences.auto_clean {
                            view.failures.clear();
                        }
                        view.list_preferences = next;
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_cleanup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = !self.list_preferences.auto_clean;
        let next = ListPreferences {
            auto_clean: enabled,
            ..self.list_preferences
        };
        if !enabled {
            self.change_list_preferences(next, cx);
            return;
        }
        let question=self.l.text("Permanently remove manual servers after three failed batches in this session. Each batch needs a successful reply. Favorites, grouped and selected servers are kept.");
        let choices = [
            PromptButton::cancel(self.l.text("Cancel")),
            PromptButton::Other(self.l.text("Enable cleanup")),
        ];
        let answer = window.prompt(PromptLevel::Warning, &question, None, &choices, cx);
        cx.spawn(async move |view, cx| {
            if answer.await == Ok(1) {
                let _ = view.update(cx, |view, cx| view.change_list_preferences(next, cx));
            }
        })
        .detach();
    }

    fn complete(&mut self, result: Result<Value, String>, close: bool, cx: &mut Context<Self>) {
        self.busy = false;
        match result.and_then(|value| serde_json::from_value(value).map_err(|err| err.to_string()))
        {
            Ok(model) => {
                self.model = model;
                if close {
                    self.sheet = None;
                }
            }
            Err(error) => self.error = Some(error),
        }
        if let Some(id) = self.queued_budget.take() {
            self.open_budget(id, cx);
        }
        cx.notify();
    }

    fn matches(&self, cx: &Context<Self>) -> Vec<usize> {
        let query = self.search.read(cx).value().to_lowercase();
        let [group, code, protocol, tag] = &self.filters;
        let mut rows: Vec<_> = self
            .model
            .servers
            .iter()
            .enumerate()
            .filter_map(|(index, server)| {
                if (self.favorites && !server.favorite)
                    || (!group.is_empty() && &server.group != group)
                    || (!protocol.is_empty() && &server.protocol != protocol)
                    || (!tag.is_empty() && !server.tags().contains(tag))
                {
                    return None;
                }
                let location = country(&server.name);
                if !code.is_empty() && location.is_none_or(|country| &country.code != code) {
                    return None;
                }
                if query.trim().is_empty() {
                    return Some(index);
                }
                let detail = server.detail(self.l);
                let tags = server
                    .tags()
                    .into_iter()
                    .map(|tag| format!("#{tag}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                let geo = location.map_or("", |found| found.name.as_str());
                let text = [
                    &server.name,
                    &detail,
                    &server.group,
                    &server.notes,
                    &server.tags,
                    &tags,
                    geo,
                ]
                .join(" ")
                .to_lowercase();
                query
                    .split_whitespace()
                    .all(|word| text.contains(word))
                    .then_some(index)
            })
            .collect();
        if self.list_preferences.sort_by_ping {
            rows.sort_by_key(|i| {
                self.ping
                    .get(&self.model.servers[*i].id)
                    .and_then(|result| result.as_ref().ok())
                    .copied()
                    .unwrap_or(u64::MAX)
            });
        }
        rows
    }

    fn ping(&mut self, id: String, cx: &mut Context<Self>) {
        if self.model.quiet() || !self.pending.insert(id.clone()) {
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let target = id.clone();
            let result = client
                .run(move |client| commands::ping(target, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.pending.remove(&id);
                view.ping.insert(id, result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn batch(&mut self, mode: BatchMode, cx: &mut Context<Self>) {
        if self.batch.is_some()
            || self.model.quiet()
            || self.busy
            || (mode.connects() && self.model.active())
        {
            return;
        }
        let targets: Vec<_> = self
            .matches(cx)
            .into_iter()
            .map(|i| &self.model.servers[i].id)
            .filter(|id| !self.pending.contains(*id))
            .cloned()
            .collect();
        if targets.is_empty() {
            return;
        }
        self.batch = Some(Batch {
            total: targets.len(),
            ..Batch::default()
        });
        self.notice = None;
        let client = self.client.clone();
        let concurrency = if self.model.preferences["urlTest"] == true {
            3
        } else {
            6
        };
        let country = self.filters[1].clone();
        self._probe = Some(cx.spawn(async move |view, cx| {
            let mut work = stream::iter(targets.iter().cloned().map(|id| {
                let client = client.clone();
                async move {
                    let target = id.clone();
                    let result = client
                        .run(move |client| commands::ping(target, client))
                        .await;
                    (id, result)
                }
            }))
            .buffer_unordered(concurrency);
            while let Some((id, result)) = work.next().await {
                let answered = result.is_ok();
                let active = view
                    .update(cx, |view, cx| {
                        let Some(batch) = &mut view.batch else {
                            return false;
                        };
                        batch.done += 1;
                        if let Ok(delay) = result {
                            view.failures.remove(&id);
                            if batch.best.as_ref().is_none_or(|(best, _)| delay < *best) {
                                batch.best = Some((delay, id.clone()));
                            }
                        }
                        view.ping.insert(id, result);
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !active {
                    return;
                }
                if answered && mode == BatchMode::FirstReply {
                    break;
                }
            }
            drop(work);
            let _ = view.update(cx, |view, cx| {
                let Some(batch) = view.batch.take() else {
                    return;
                };
                if view.model.quiet() || view.busy || view.free_open {
                    cx.notify();
                    return;
                }
                if let Some((delay, id)) = batch.best {
                    match mode {
                        BatchMode::Test
                            if batch.done == batch.total && view.list_preferences.auto_clean =>
                        {
                            view.cleanup_batch(&targets, cx);
                        }
                        BatchMode::Fastest => {
                            if let Some(server) = view.server(&id) {
                                view.notice = Some(format!(
                                    "{} · {} · {delay} ms",
                                    view.l.text("Fastest"),
                                    server.name
                                ));
                                view.run(Request::Select { id }, false, cx);
                            }
                        }
                        _ if mode.connects()
                            && !view.model.active()
                            && (mode != BatchMode::Country
                                || (view.filters[1] == country
                                    && !country.is_empty()
                                    && view
                                        .matches(cx)
                                        .into_iter()
                                        .any(|i| view.model.servers[i].id == id))) =>
                        {
                            view.run_operation(
                                move |client| connect_selected(client, Request::Select { id }),
                                true,
                                true,
                                cx,
                            );
                        }
                        _ => {}
                    }
                } else if mode != BatchMode::Test {
                    view.notice = Some(view.l.text("None of these servers responded").to_string());
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn cleanup_batch(&mut self, targets: &[String], cx: &mut Context<Self>) {
        let ids = targets
            .iter()
            .filter_map(|id| {
                let excluded = self
                    .server(id)
                    .is_none_or(|server| server.favorite || !server.group.is_empty())
                    || self.model.chain.contains(id)
                    || self.model.selected.as_ref() == Some(id)
                    || self.ping.get(id).is_none_or(|result| result.is_ok());
                if excluded {
                    self.failures.remove(id);
                    return None;
                }
                let count = self.failures.entry(id.clone()).or_default();
                *count = count.saturating_add(1);
                (*count >= 3).then(|| id.clone())
            })
            .collect::<Vec<_>>();
        if !ids.is_empty() {
            for id in &ids {
                self.failures.remove(id);
            }
            self.run(Request::CleanFailed { ids }, false, cx);
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self._probe = None;
        self.batch = None;
        cx.notify();
    }

    fn server(&self, id: &str) -> Option<&Server> {
        self.model.servers.iter().find(|server| server.id == id)
    }

    fn edit(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(server) = self.server(&id).filter(|server| !server.locked) else {
            return;
        };
        let values = [
            server.name.clone(),
            server.host.clone(),
            server.port.to_string(),
            server.sni.clone(),
            server.fingerprint.clone(),
            server.tags.clone(),
            server.notes.clone(),
        ];
        let fields = values
            .into_iter()
            .zip(EDIT_FIELDS)
            .map(|(value, hint)| {
                cx.new(|cx| TextInput::new(self.l.text(hint), value.into(), self.p, cx))
            })
            .collect::<Vec<_>>()
            .try_into()
            .expect("number of server editor fields");
        self.open(Sheet::Edit(id, fields), window, cx);
    }

    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(Sheet::Edit(id, fields)) = &self.sheet else {
            return;
        };
        let [name, host, port, sni, fingerprint, tags, notes] = fields
            .each_ref()
            .map(|field| field.read(cx).value().to_owned());
        let Ok(port) = port.trim().parse::<u16>() else {
            self.error = Some("Port must be between 1 and 65535.".into());
            cx.notify();
            return;
        };
        self.run(
            Request::EditServer {
                edit: ServerEdit {
                    id: id.clone(),
                    name,
                    host,
                    port,
                    sni: Some(sni),
                    fingerprint: Some(fingerprint),
                    tags,
                    notes,
                    username: None,
                    password: None,
                },
            },
            true,
            cx,
        );
    }

    fn detail(&mut self, id: String, detail: Detail, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.health_status = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let target = id.clone();
            let result = client
                .run(move |client| match detail {
                    Detail::Share | Detail::Outbound => commands::export_server(target, client),
                    Detail::Health => commands::server_health(Some(target), client),
                    Detail::Budget => Ok(commands::list_budgets(client)?[target].take()),
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                if !matches!(&view.sheet,Some(Sheet::Manage(current)) if current==&id) {
                    return;
                }
                match result {
                    Ok(data) => {
                        view.sheet = Some(match detail {
                            Detail::Share => {
                                let link =
                                    data["shareLink"].as_str().unwrap_or_default().to_owned();
                                let qr = data["qr"]
                                    .as_str()
                                    .and_then(|data| {
                                        data.strip_prefix("data:image/svg+xml;base64,")
                                    })
                                    .and_then(|encoded| {
                                        base64::engine::general_purpose::STANDARD
                                            .decode(encoded)
                                            .ok()
                                    })
                                    .map(|bytes| {
                                        Arc::new(Image::from_bytes(ImageFormat::SVG, bytes))
                                    });
                                Sheet::Share { link, qr }
                            }
                            Detail::Outbound => {
                                let original = serde_json::to_string_pretty(&data["outbound"])
                                    .expect("JSON value serializes");
                                let editor = cx.new(|cx| {
                                    TextInput::new(
                                        view.l.text("Xray outbound"),
                                        original.clone().into(),
                                        view.p,
                                        cx,
                                    )
                                    .preserve_lines()
                                });
                                Sheet::Outbound {
                                    id,
                                    original,
                                    editor,
                                }
                            }
                            Detail::Health => Sheet::Health { id, report: data },
                            Detail::Budget => {
                                let enabled = data["enabled"].as_bool().unwrap_or(true);
                                let value = data["limitBytes"]
                                    .as_u64()
                                    .map_or(100, |bytes| bytes / 1_048_576);
                                let limit = cx.new(|cx| {
                                    TextInput::new(
                                        view.l.text("Limit in MB"),
                                        value.to_string().into(),
                                        view.p,
                                        cx,
                                    )
                                });
                                Sheet::Budget {
                                    id,
                                    data,
                                    limit,
                                    enabled,
                                }
                            }
                        });
                        view.focus_sheet = true;
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn save_outbound(&mut self, cx: &mut Context<Self>) {
        let Some(Sheet::Outbound { id, editor, .. }) = &self.sheet else {
            return;
        };
        let data = editor.read(cx).value().to_owned();
        let id = id.clone();
        self.run(Request::EditOutbound { id, data }, true, cx);
    }

    fn save_budget(&mut self, cx: &mut Context<Self>) {
        let Some(Sheet::Budget {
            id, limit, enabled, ..
        }) = &self.sheet
        else {
            return;
        };
        let value = limit.read(cx).value().trim().parse::<u64>();
        let Ok(limit_mb @ 1..=1_000_000_000) = value else {
            self.error = Some("Use a positive whole number of MB up to 1 billion.".into());
            cx.notify();
            return;
        };
        self.run(
            Request::SetDataBudget {
                server_id: id.clone(),
                limit_mb,
                enabled: *enabled,
            },
            true,
            cx,
        );
    }

    fn clear_health_task(&mut self) {
        self._health_probe = None;
        self.health_running = false;
        self.health_status = None;
    }

    fn probe_health(&mut self, cx: &mut Context<Self>) {
        let Some(Sheet::Health { id, .. }) = &self.sheet else {
            return;
        };
        if self.health_running || self.model.quiet() {
            return;
        }
        self.health_running = true;
        self.health_status = None;
        let id = id.clone();
        let client = self.client.clone();
        self._health_probe =
            Some(cx.spawn(async move |view, cx| {
                let mut samples = Vec::new();
                for index in 0..5 {
                    let alive=view.update(cx,|view,cx|{
                    if matches!(&view.sheet,Some(Sheet::Health{id:current,..}) if current==&id){
                        view.health_status=Some(format!("{}/5…",index+1));
                        cx.notify();
                        true
                    }else{false}
                }).unwrap_or(false);
                    if !alive {
                        return;
                    }
                    let target = id.clone();
                    if let Ok(delay) = client
                        .run(move |client| commands::ping(target, client))
                        .await
                    {
                        samples.push(delay);
                    }
                    if index < 4 {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(200))
                            .await;
                    }
                }
                let target = id.clone();
                let result = client
                    .run(move |client| commands::server_health(Some(target), client))
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.health_running = false;
                    if let Some(Sheet::Health {
                        id: current,
                        report,
                    }) = &mut view.sheet
                    {
                        if current == &id {
                            let missed = (5 - samples.len()) * 20;
                            view.health_status = Some(if samples.is_empty() {
                                view.l.text("Loss 100% · No reply").to_string()
                            } else {
                                let mean =
                                    samples.iter().copied().sum::<u64>() / samples.len() as u64;
                                let jitter = samples
                                    .windows(2)
                                    .map(|pair| pair[0].abs_diff(pair[1]))
                                    .sum::<u64>()
                                    / samples.len().saturating_sub(1).max(1) as u64;
                                format!(
                                    "{mean} ms · {} {jitter} ms · {} {missed}%",
                                    view.l.text("Jitter"),
                                    view.l.text("Loss")
                                )
                            });
                            if let Ok(result) = result {
                                *report = result;
                            }
                            cx.notify();
                        }
                    }
                });
            }));
        cx.notify();
    }

    fn clear_health(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let question = self.l.text("Clear this server’s measurements?");
        let labels = [
            PromptButton::cancel(self.l.text("Cancel")),
            PromptButton::Other(self.l.text("Clear")),
        ];
        let answer = window.prompt(PromptLevel::Warning, &question, None, &labels, cx);
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            if answer.await != Ok(1) {
                return;
            }
            let result = client
                .run(move |client| commands::clear_server_health(Some(id), client))
                .await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(()) => view.sheet = None,
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm(
        &mut self,
        title: &str,
        label: &str,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(
            PromptLevel::Warning,
            title,
            None,
            &[
                PromptButton::cancel(self.l.text("Cancel")),
                PromptButton::Other(self.l.text(label)),
            ],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if answer.await == Ok(1) {
                let _ = view.update(cx, |view, cx| view.run(request, true, cx));
            }
        })
        .detach();
    }

    fn open(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        if let Sheet::Edit(_, fields) = &sheet {
            fields[0].focus_handle(cx).focus(window, cx);
        } else {
            self.focus("close-sheet", cx).focus(window, cx);
        }
        self.sheet = Some(sheet);
        cx.notify();
    }

    fn focus(&mut self, id: &str, cx: &Context<Self>) -> FocusHandle {
        self.focus
            .entry(id.into())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn button(
        &mut self,
        id: &'static str,
        label: &str,
        icon: Option<&str>,
        style: Button,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        self.control(id, id, label, icon, style, selected, disabled, cx, action)
    }

    fn control(
        &mut self,
        key: &str,
        id: &'static str,
        label: &str,
        icon: Option<&str>,
        style: Button,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let focus = self.focus(key, cx);
        let mut el = design::button(
            id,
            self.l.text(label),
            self.p,
            style,
            &focus,
            selected,
            disabled,
        );
        if let Some(icon) = icon {
            el = el
                .gap(px(7.))
                .when(!self.l.rtl(), |child| child.flex_row_reverse())
                .child(design::icon(
                    icon,
                    self.l,
                    17.,
                    if matches!(style, Button::Primary) {
                        self.p.on_primary
                    } else {
                        self.p.primary
                    },
                ));
        }
        let view = cx.weak_entity();
        design::activate(el, disabled, move |window, cx| {
            let _ = view.update(cx, |view, cx| action(view, window, cx));
        })
    }

    fn filter_menu(&mut self, i: usize, cx: &Context<Self>) -> Div {
        let options: BTreeSet<String> = match i {
            0 => self
                .model
                .subscriptions
                .iter()
                .cloned()
                .chain(self.model.servers.iter().map(|server| server.group.clone()))
                .filter(|key| !key.is_empty())
                .collect(),
            1 => self
                .model
                .servers
                .iter()
                .filter_map(|server| country(&server.name).map(|c| c.code.clone()))
                .collect(),
            2 => self
                .model
                .servers
                .iter()
                .map(|server| server.protocol.clone())
                .collect(),
            _ => self.model.servers.iter().flat_map(Server::tags).collect(),
        };
        if (i == 0 && options.is_empty())
            || (i != 0 && options.len() < 2 && self.filters[i].is_empty())
        {
            return div();
        }
        let label = filter_label(i, &self.filters[i], self.l);
        let mut element = div().relative().child(self.button(
            FILTER_IDS[i],
            &label,
            None,
            Button::Select,
            self.menu == Some(i),
            false,
            cx,
            move |view, _, cx| {
                view.menu = if view.menu == Some(i) { None } else { Some(i) };
                cx.notify();
            },
        ));
        if self.menu == Some(i) {
            let mut options_panel = design::card(self.p).gap(px(3.));
            for key in std::iter::once(String::new()).chain(options) {
                let label = filter_label(i, &key, self.l);
                let focus_key = format!("filter:{i}:{key}");
                options_panel =
                    options_panel.child(div().id(SharedString::from(focus_key.clone())).child(
                        self.control(
                            &focus_key,
                            "filter-option",
                            &label,
                            None,
                            Button::Plain,
                            self.filters[i] == key,
                            false,
                            cx,
                            move |view, _, cx| {
                                view.filters[i] = key.clone();
                                view.menu = None;
                                cx.notify();
                            },
                        ),
                    ));
            }
            // Keep the filter reachable inside the page scroll surface, including on narrow windows.
            element = element.child(options_panel.mt(px(4.)));
        }
        element
    }

    fn server_row(&mut self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let server = &self.model.servers[index];
        let id = server.id.clone();
        let name = server.name.clone();
        let detail = server.detail(self.l);
        let favorite = server.favorite;
        let active = self.model.selected.as_deref() == Some(id.as_str());
        let code = country(&name).map(|country| country.code.as_str());
        let badge = code
            .map(|code| design::flag(code).into_any_element())
            .unwrap_or_else(|| {
                design::icon(
                    if active { "check" } else { "servers" },
                    self.l,
                    18.,
                    self.p.primary,
                )
                .into_any_element()
            });
        let result = self.ping.get(&id).map(|r| {
            r.as_ref()
                .map(|delay| format!("{delay} ms"))
                .unwrap_or_else(|err| self.l.text(err).to_string())
        });
        let latency = if self.pending.contains(&id) {
            Some(self.l.text("Testing…").to_string())
        } else {
            result
        };
        let selected_id = id.clone();
        let favorite_id = id.clone();
        let manage_id = id.clone();
        let ping_id = id.clone();
        let mut row = self
            .l
            .row()
            .id(SharedString::from(id.clone()))
            .gap(px(5.))
            .px(px(7.))
            .py(px(4.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(if active { self.p.primary } else { self.p.line }))
            .bg(rgb(self.p.surface))
            .child(
                self.control(
                    &format!("select:{id}"),
                    "select",
                    "",
                    None,
                    Button::Plain,
                    active,
                    self.busy,
                    cx,
                    move |view, _, cx| {
                        view.run(
                            Request::Select {
                                id: selected_id.clone(),
                            },
                            false,
                            cx,
                        )
                    },
                )
                .flex_1()
                .min_w_0()
                .justify_start()
                .child(
                    self.l
                        .row()
                        .w_full()
                        .gap(px(10.))
                        .child(
                            div()
                                .size(px(33.))
                                .flex_none()
                                .rounded(px(9.))
                                .bg(rgb(self.p.tonal))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(badge),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(self.p.text))
                                        .truncate()
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .text_size(gpui::rems((12.) / 16.))
                                        .text_color(rgb(self.p.muted))
                                        .truncate()
                                        .child(detail),
                                ),
                        ),
                ),
            )
            .children(
                latency.map(|latency| div().text_size(gpui::rems((12.) / 16.)).child(latency)),
            )
            .child(self.control(
                &format!("favorite:{id}"),
                "favorite",
                "",
                Some("star"),
                Button::Plain,
                favorite,
                self.busy,
                cx,
                move |view, _, cx| {
                    view.run(
                        Request::Favorite {
                            id: favorite_id.clone(),
                        },
                        false,
                        cx,
                    )
                },
            ));
        if !self.model.quiet() {
            row = row.child(self.control(
                &format!("ping:{id}"),
                "ping",
                "",
                Some("signal"),
                Button::Plain,
                false,
                self.pending.contains(&id) || self.batch.is_some(),
                cx,
                move |view, _, cx| view.ping(ping_id.clone(), cx),
            ));
        }
        row.child(self.control(
            &format!("manage:{id}"),
            "manage",
            "",
            Some("more"),
            Button::Plain,
            false,
            self.busy,
            cx,
            move |view, window, cx| view.open(Sheet::Manage(manage_id.clone()), window, cx),
        ))
    }

    fn chain_body(&mut self, tab_order: &mut Vec<FocusHandle>, cx: &Context<Self>) -> Div {
        let locked = self.model.active() || self.busy;
        let mut body = div().flex().flex_col().gap(px(8.)).child(self.l.text(if locked {
            "Disconnect before editing the chain."
        } else {
            "Add servers in order. The last one is your exit. Automatic failover pauses while chaining."
        }));
        if self.chain.is_empty() {
            body = body.child(self.l.text("Choose at least two compatible servers."));
        }
        for (i, id) in self.chain.clone().iter().enumerate() {
            let name = self
                .server(id)
                .map_or("Missing chain server.", |server| &server.name)
                .to_owned();
            let label = if i == 0 {
                "Entry"
            } else if i + 1 == self.chain.len() {
                "Exit"
            } else {
                "Relay"
            };
            let hop = DragHop {
                id: id.clone(),
                name: name.clone(),
                palette: self.p,
            };
            let info = self
                .l
                .row()
                .flex_1()
                .child(
                    div()
                        .text_color(rgb(self.p.primary))
                        .child(self.l.text(label)),
                )
                .child(div().id("drag-hop").child(name).when(!locked, |item| {
                    item.cursor_move()
                        .on_drag(hop, |hop: &DragHop, _, _, cx| cx.new(|_| hop.clone()))
                }));
            if !locked {
                if i > 0 {
                    tab_order.push(self.focus(&format!("up:{id}"), cx));
                }
                if i + 1 < self.chain.len() {
                    tab_order.push(self.focus(&format!("down:{id}"), cx));
                }
                tab_order.push(self.focus(&format!("remove-hop:{id}"), cx));
            }
            body = body.child(
                self.l
                    .row()
                    .id(SharedString::from(id.clone()))
                    .when(!locked, |element| {
                        element.on_drop(cx.listener(move |view, hop: &DragHop, _, cx| {
                            if view.model.active() || view.busy || i >= view.chain.len() {
                                return;
                            }
                            if let Some(from) = view.chain.iter().position(|id| id == &hop.id) {
                                let id = view.chain.remove(from);
                                view.chain.insert(i, id);
                                cx.notify();
                            }
                        }))
                    })
                    .child(info)
                    .child(self.control(
                        &format!("up:{id}"),
                        "up",
                        "↑",
                        None,
                        Button::Plain,
                        false,
                        locked || i == 0,
                        cx,
                        move |view, _, cx| {
                            view.chain.swap(i, i - 1);
                            cx.notify();
                        },
                    ))
                    .child(self.control(
                        &format!("down:{id}"),
                        "down",
                        "↓",
                        None,
                        Button::Plain,
                        false,
                        locked || i + 1 >= self.chain.len(),
                        cx,
                        move |view, _, cx| {
                            view.chain.swap(i, i + 1);
                            cx.notify();
                        },
                    ))
                    .child(self.control(
                        &format!("remove-hop:{id}"),
                        "remove-hop",
                        "×",
                        None,
                        Button::Plain,
                        false,
                        locked,
                        cx,
                        move |view, _, cx| {
                            view.chain.remove(i);
                            cx.notify();
                        },
                    )),
            );
        }
        if locked {
            return body;
        }
        body = body.child(
            self.l
                .row()
                .flex_wrap()
                .child(self.button(
                    "save-chain",
                    "Connect chain",
                    None,
                    Button::Primary,
                    false,
                    self.chain.len() < 2,
                    cx,
                    |view, _, cx| {
                        let ids = view.chain.clone();
                        view.run_operation(
                            move |client| connect_selected(client, Request::SetChain { ids }),
                            true,
                            true,
                            cx,
                        );
                    },
                ))
                .child(self.button(
                    "reverse",
                    "Reverse",
                    None,
                    Button::Secondary,
                    false,
                    self.chain.len() < 2,
                    cx,
                    |view, _, cx| {
                        view.chain.reverse();
                        cx.notify();
                    },
                ))
                .child(self.button(
                    "clear-chain",
                    "Clear",
                    None,
                    Button::Plain,
                    false,
                    self.chain.is_empty(),
                    cx,
                    |view, _, cx| {
                        view.chain.clear();
                        cx.notify();
                    },
                ))
                .child(self.button(
                    "disable-chain",
                    "Turn off Chain Tunnel",
                    None,
                    Button::Plain,
                    false,
                    self.model.chain.is_empty(),
                    cx,
                    |view, _, cx| view.run(Request::SetChain { ids: Vec::new() }, true, cx),
                )),
        );
        if self.chain.len() >= 2 {
            tab_order.extend(["save-chain", "reverse"].map(|id| self.focus(id, cx)));
        }
        if !self.chain.is_empty() {
            tab_order.push(self.focus("clear-chain", cx));
        }
        if !self.model.chain.is_empty() {
            tab_order.push(self.focus("disable-chain", cx));
        }
        tab_order.push(self.chain_search.focus_handle(cx));
        body = body.child(self.chain_search.clone());
        let filter = self.chain_search.read(cx).value().to_lowercase();
        let available: Vec<_> = self
            .model
            .servers
            .iter()
            .filter(|server| {
                server.chain_compatible
                    && !self.chain.contains(&server.id)
                    && [&server.name, &server.protocol, &server.group]
                        .into_iter()
                        .any(|item| item.to_lowercase().contains(&filter))
            })
            .map(|server| (server.id.clone(), server.name.clone()))
            .collect();
        if available.is_empty() {
            body = body.child(self.l.text("No more compatible servers."));
        }
        let mut list = div()
            .id("compatible-servers")
            .max_h(px(190.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(4.));
        for (id, name) in available {
            let key = format!("add-hop:{id}");
            tab_order.push(self.focus(&key, cx));
            list = list.child(
                div()
                    .id(SharedString::from(key.clone()))
                    .child(self.control(
                        &key,
                        "add-hop",
                        &name,
                        Some("plus"),
                        Button::Plain,
                        false,
                        false,
                        cx,
                        move |view, _, cx| {
                            view.chain.push(id.clone());
                            cx.notify();
                        },
                    )),
            );
        }
        body.child(list)
    }
}

fn connect_selected(client: &Client, selection: Request) -> Result<Value, String> {
    let status = commands::dispatch(Request::Status, client)?;
    if status["blocked"] == true
        || !matches!(
            status["phase"].as_str(),
            Some("Disconnected" | "Connection failed")
        )
    {
        return Err("Disconnect before switching servers.".into());
    }
    let previous = commands::dispatch(selection, client)?;
    if !previous["selected"].is_string() {
        return Err("Choose a configuration".into());
    }
    commands::dispatch(Request::Connect, client)
}

fn filter_label(i: usize, key: &str, l: Locale) -> String {
    if key.is_empty() {
        return l.text(FILTERS[i]).to_string();
    }
    match i {
        1 => COUNTRIES
            .iter()
            .find(|country| country.code == key)
            .map_or(key.to_owned(), |country| l.text(&country.name).to_string()),
        3 => format!("#{key}"),
        _ => key.to_owned(),
    }
}

impl Render for Servers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_sheet) {
            let focus = self.focus("close-sheet", cx);
            window.on_next_frame(move |window, cx| focus.focus(window, cx));
        }
        let p = self.p;
        let l = self.l;
        let view_tabs = design::tabs(p, l)
            .child(self.button(
                "my-servers",
                "My servers",
                Some("servers"),
                Button::Tab,
                !self.free_open,
                false,
                cx,
                |view, _, cx| {
                    view.free_open = false;
                    view.enter(cx);
                    cx.notify();
                },
            ))
            .child(self.button(
                "free-servers",
                "Free",
                Some("bolt"),
                Button::Tab,
                self.free_open,
                false,
                cx,
                |view, window, cx| view.open_free(window, cx),
            ));
        let page = div()
            .id("server-page")
            .size_full()
            .overflow_y_scroll()
            .px(design::page_inset(window))
            .pt(px(26.))
            .pb(px(40.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 26., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Servers")),
                    )
                    .child(self.button(
                        "import-toolbar",
                        "Import",
                        Some("plus"),
                        Button::Secondary,
                        false,
                        self.busy,
                        cx,
                        |_, _, cx| cx.emit(ServerEvent::Import),
                    )),
            )
            .children(crate::guide::banner(cx))
            .child(view_tabs);
        if self.free_open {
            return div().size_full().child(page.children(self.free.clone()));
        }
        let rows = self.matches(cx);
        let no_probe = self.model.quiet() || rows.is_empty() || self.batch.is_some() || self.busy;
        let mut body = page.child(
            l.row()
                .flex_wrap()
                .child(div().flex_1().min_w(px(180.)).child(self.search.clone()))
                .child(self.button(
                    "test-all",
                    "Test all",
                    Some("signal"),
                    Button::Secondary,
                    false,
                    no_probe,
                    cx,
                    |view, _, cx| view.batch(BatchMode::Test, cx),
                ))
                .child(self.button(
                    "fastest",
                    "Find fastest",
                    Some("bolt"),
                    Button::Primary,
                    false,
                    no_probe,
                    cx,
                    |view, _, cx| view.batch(BatchMode::Fastest, cx),
                ))
                .child(self.button(
                    "protected-links",
                    "kadooberry://",
                    Some("shield"),
                    Button::Secondary,
                    false,
                    self.busy,
                    cx,
                    Self::show_protected,
                ))
                .child(self.button(
                    "chain",
                    "Chain Tunnel",
                    Some("route"),
                    Button::Secondary,
                    false,
                    self.busy,
                    cx,
                    |view, window, cx| {
                        view.chain = view.model.chain.clone();
                        view.chain_search.update(cx, TextInput::clear);
                        view.open(Sheet::Chain, window, cx);
                    },
                )),
        );
        body = body.child(l.row().justify_end().child(self.button(
            "more-controls",
            "More actions",
            Some("more"),
            Button::Plain,
            self.more,
            false,
            cx,
            |view, _, cx| {
                view.more = !view.more;
                cx.notify();
            },
        )));
        if self.more {
            body = body.child(
                l.row()
                    .flex_wrap()
                    .when(
                        !self.model.active() && !self.model.quiet() && !rows.is_empty(),
                        |row| {
                            row.child(self.button(
                                "first-reply",
                                "Connect to first reply",
                                Some("play"),
                                Button::Secondary,
                                false,
                                no_probe,
                                cx,
                                |view, _, cx| view.batch(BatchMode::FirstReply, cx),
                            ))
                        },
                    )
                    .child(self.button(
                        "auto-clean",
                        "Clean up failed servers",
                        Some("trash"),
                        Button::Secondary,
                        self.list_preferences.auto_clean,
                        self.preference_write || !self.preferences_loaded,
                        cx,
                        Self::toggle_cleanup,
                    )),
            );
        }
        let mut filters = l
            .row()
            .items_start()
            .flex_wrap()
            .child(self.button(
                "favorites",
                "Favorites",
                Some("star"),
                Button::Secondary,
                self.favorites,
                false,
                cx,
                |view, _, cx| {
                    view.favorites = !view.favorites;
                    cx.notify();
                },
            ))
            .child(self.button(
                "sort-ping",
                "Sort by ping",
                Some("signal"),
                Button::Secondary,
                self.list_preferences.sort_by_ping,
                self.preference_write || !self.preferences_loaded,
                cx,
                |view, _, cx| {
                    let next = ListPreferences {
                        sort_by_ping: !view.list_preferences.sort_by_ping,
                        ..view.list_preferences
                    };
                    view.change_list_preferences(next, cx);
                },
            ));
        for i in 0..FILTERS.len() {
            filters = filters.child(self.filter_menu(i, cx));
        }
        if !self.filters[1].is_empty() && !self.model.active() && !self.model.quiet() {
            filters = filters.child(self.button(
                "stream-country",
                "Stream in country",
                Some("play"),
                Button::Secondary,
                false,
                no_probe,
                cx,
                |view, _, cx| view.batch(BatchMode::Country, cx),
            ));
        }
        body = body.child(filters);
        let group = self.filters[0].clone();
        if self.model.subscriptions.contains(&group) {
            let usage = &self.model.usage[&group];
            let used = usage["usedBytes"].as_u64().unwrap_or_default();
            let total = usage["totalBytes"].as_u64().unwrap_or_default();
            let detail =
                (total > 0).then(|| format!("{} / {} MB", used / 1_048_576, total / 1_048_576));
            let history = group.clone();
            let refresh = group.clone();
            let delete = group.clone();
            body = body.child(
                design::card(p)
                    .gap(px(8.))
                    .child(
                        l.row()
                            .justify_between()
                            .child(group.clone())
                            .children(detail),
                    )
                    .child(
                        l.row()
                            .flex_wrap()
                            .child(self.button(
                                "feed-history",
                                "Subscription history",
                                Some("clock"),
                                Button::Secondary,
                                false,
                                self.busy,
                                cx,
                                move |view, window, cx| {
                                    view.open(Sheet::History(history.clone()), window, cx)
                                },
                            ))
                            .child(self.button(
                                "feed-refresh",
                                "Refresh subscription",
                                Some("refresh"),
                                Button::Secondary,
                                false,
                                self.busy,
                                cx,
                                move |view, _, cx| {
                                    view.run(
                                        Request::Refresh {
                                            group: refresh.clone(),
                                        },
                                        false,
                                        cx,
                                    )
                                },
                            ))
                            .child(self.button(
                                "feed-delete",
                                "Delete subscription",
                                Some("trash"),
                                Button::Plain,
                                false,
                                self.busy,
                                cx,
                                move |view, window, cx| {
                                    let title =
                                        format!("{} {delete}?", view.l.text("Delete subscription"));
                                    view.confirm(
                                        &title,
                                        "Delete",
                                        Request::Unsubscribe {
                                            group: delete.clone(),
                                        },
                                        window,
                                        cx,
                                    );
                                },
                            )),
                    ),
            );
        }
        if let Some(batch) = &self.batch {
            let fraction = batch.done as f32 / batch.total as f32;
            let count = format!("{} / {}", batch.done, batch.total);
            body = body.child(
                l.row()
                    .child(
                        div()
                            .flex_1()
                            .h(px(7.))
                            .rounded_full()
                            .bg(rgb(p.track))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(fraction))
                                    .rounded_full()
                                    .bg(rgb(p.primary)),
                            ),
                    )
                    .child(count)
                    .child(self.button(
                        "stop",
                        "Stop",
                        None,
                        Button::Secondary,
                        false,
                        false,
                        cx,
                        |view, _, cx| view.stop(cx),
                    )),
            );
        }
        if rows.is_empty() {
            let empty = self.model.servers.is_empty();
            let mut card = design::card(p)
                .items_center()
                .justify_center()
                .min_h(px(160.))
                .gap(px(10.))
                .child(design::icon(
                    if empty { "servers" } else { "search" },
                    l,
                    32.,
                    p.primary,
                ))
                .child(l.text(if empty {
                    "No servers yet"
                } else {
                    "No matching servers"
                }));
            if empty {
                card = card.child(self.button(
                    "import-empty",
                    "Import servers",
                    Some("plus"),
                    Button::Primary,
                    false,
                    self.busy,
                    cx,
                    |_, _, cx| cx.emit(ServerEvent::Import),
                ));
            }
            body = body.child(card);
        } else {
            body = body.child(
                div()
                    .text_size(gpui::rems((13.) / 16.))
                    .text_color(rgb(p.muted))
                    .child(format!(
                        "{} {}",
                        rows.len(),
                        l.text(if rows.len() == 1 { "server" } else { "servers" })
                    )),
            );
            for index in rows {
                body = body.child(self.server_row(index, cx));
            }
        }
        if let Some(notice) = self.notice.clone() {
            body = body.child(div().text_color(rgb(p.good)).child(notice));
        }
        if self.sheet.is_none() {
            if let Some(error) = self.error.clone() {
                body = body.child(div().text_color(rgb(p.danger)).child(l.text(&error)));
            }
            return div()
                .relative()
                .size_full()
                .child(body)
                .children(self.protected_links.clone());
        }
        let mut sheet = div().flex().flex_col().gap(px(10.));
        let mut tab_order = vec![self.focus("close-sheet", cx)];
        let title: SharedString = match &self.sheet {
            Some(Sheet::Manage(id)) | Some(Sheet::Edit(id, _)) => self
                .server(id)
                .map_or_else(|| l.text("Server"), |s| s.name.clone().into()),
            Some(Sheet::Share { .. }) => l.text("Share server"),
            Some(Sheet::Health { .. }) => l.text("Server health"),
            Some(Sheet::Outbound { .. }) => l.text("Xray outbound"),
            Some(Sheet::Budget { .. }) => l.text("Data budget"),
            Some(Sheet::History(_)) => l.text("Subscription history"),
            Some(Sheet::Chain) => l.text("Chain Tunnel"),
            None => "".into(),
        };
        sheet = sheet.child(
            l.row()
                .justify_between()
                .child(
                    l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(self.button(
                    "close-sheet",
                    "Close",
                    None,
                    Button::Plain,
                    false,
                    self.busy,
                    cx,
                    |view, _, cx| {
                        view.clear_health_task();
                        view.sheet = None;
                        cx.notify();
                    },
                )),
        );
        match &self.sheet {
            Some(Sheet::Manage(id)) => {
                let id = id.clone();
                if let Some(server) = self.server(&id) {
                    let (detail, locked, notes) =
                        (server.detail(l), server.locked, server.notes.clone());
                    sheet = sheet.child(div().text_color(rgb(p.muted)).child(detail));
                    if !notes.is_empty() {
                        sheet = sheet.child(design::card(p).child(notes));
                    }
                    if locked {
                        sheet = sheet.child(l.text("Protected configuration — credentials and address are locked and cannot be edited or shared."));
                    } else {
                        let raw = id.clone();
                        tab_order.push(self.focus("outbound", cx));
                        sheet = sheet.child(self.button(
                            "outbound",
                            "Xray outbound",
                            None,
                            Button::Secondary,
                            false,
                            self.busy,
                            cx,
                            move |view, _, cx| view.detail(raw.clone(), Detail::Outbound, cx),
                        ));

                        let edit = id.clone();
                        let share = id.clone();
                        let duplicate = id.clone();
                        tab_order.extend(
                            ["edit-server", "share-server", "duplicate-server"]
                                .map(|id| self.focus(id, cx)),
                        );
                        sheet = sheet
                            .child(self.button(
                                "edit-server",
                                "Edit server",
                                None,
                                Button::Secondary,
                                false,
                                self.busy,
                                cx,
                                move |view, window, cx| view.edit(edit.clone(), window, cx),
                            ))
                            .child(self.button(
                                "share-server",
                                "Share",
                                None,
                                Button::Secondary,
                                false,
                                self.busy,
                                cx,
                                move |view, _, cx| view.detail(share.clone(), Detail::Share, cx),
                            ))
                            .child(self.button(
                                "duplicate-server",
                                "Duplicate",
                                None,
                                Button::Secondary,
                                false,
                                self.busy,
                                cx,
                                move |view, _, cx| {
                                    view.run(
                                        Request::DuplicateServer {
                                            id: duplicate.clone(),
                                        },
                                        true,
                                        cx,
                                    )
                                },
                            ));
                    }
                    tab_order
                        .extend(["server-health", "delete-server"].map(|id| self.focus(id, cx)));
                    let budget = id.clone();
                    tab_order.push(self.focus("budget", cx));
                    sheet = sheet.child(self.button(
                        "budget",
                        "Data budget",
                        None,
                        Button::Secondary,
                        false,
                        self.busy,
                        cx,
                        move |view, _, cx| view.detail(budget.clone(), Detail::Budget, cx),
                    ));
                    let health = id.clone();
                    sheet = sheet.child(self.button(
                        "server-health",
                        "Server health",
                        Some("signal"),
                        Button::Secondary,
                        false,
                        self.busy,
                        cx,
                        move |view, _, cx| view.detail(health.clone(), Detail::Health, cx),
                    ));
                    sheet = sheet.child(self.button(
                        "delete-server",
                        "Delete server",
                        Some("trash"),
                        Button::Danger,
                        false,
                        self.busy,
                        cx,
                        move |view, window, cx| {
                            let title = format!(
                                "{} {}?",
                                view.l.text("Delete"),
                                view.server(&id).map_or("", |server| server.name.as_str())
                            );
                            view.confirm(
                                &title,
                                "Delete",
                                Request::Remove { id: id.clone() },
                                window,
                                cx,
                            );
                        },
                    ));
                }
            }
            Some(Sheet::Edit(_, fields)) => {
                for (label, field) in EDIT_FIELDS.into_iter().zip(fields) {
                    tab_order.push(field.focus_handle(cx));
                    sheet = sheet.child(div().child(l.text(label)).child(field.clone()));
                }
                tab_order.push(self.focus("commit-edit", cx));
                sheet = sheet.child(self.button(
                    "commit-edit",
                    "Save changes",
                    None,
                    Button::Primary,
                    false,
                    self.busy,
                    cx,
                    |view, _, cx| view.save_edit(cx),
                ));
            }
            Some(Sheet::Share { link, qr }) => {
                let link = link.clone();
                sheet =
                    sheet.child(l.text("Anyone with the code or link can use this configuration."));
                if let Some(qr) = qr {
                    sheet = sheet.child(
                        div()
                            .flex()
                            .justify_center()
                            .child(img(qr.clone()).size(px(240.))),
                    );
                } else {
                    sheet = sheet.child(l.text("This configuration is too long for a QR code."));
                }
                tab_order.push(self.focus("copy-link", cx));
                sheet = sheet.child(self.button(
                    "copy-link",
                    "Copy link",
                    Some("copy"),
                    Button::Primary,
                    false,
                    link.is_empty(),
                    cx,
                    move |view, _, cx| {
                        cx.write_clipboard(
                            ClipboardKind::Standard,
                            ClipboardItem::new_string(link.clone()),
                        );
                        view.notice = Some(view.l.text("Configuration copied").to_string());
                        view.sheet = None;
                        cx.notify();
                    },
                ));
            }
            Some(Sheet::Health { id, report }) => {
                let id = id.clone();
                sheet = sheet
                    .child(crate::activity::health_card(report, p, l))
                    .child(l.text("Application probe loss (not ICMP). Avoids background polling."));
                if let Some(status) = self.health_status.clone() {
                    sheet = sheet.child(status);
                }
                tab_order.extend(["health-ping", "health-clear"].map(|id| self.focus(id, cx)));
                sheet = sheet
                    .child(self.button(
                        "health-ping",
                        "Run 5 probes",
                        Some("signal"),
                        Button::Primary,
                        false,
                        self.health_running || self.model.quiet(),
                        cx,
                        |view, _, cx| view.probe_health(cx),
                    ))
                    .child(self.button(
                        "health-clear",
                        "Clear history",
                        None,
                        Button::Plain,
                        false,
                        self.health_running,
                        cx,
                        move |view, window, cx| view.clear_health(id.clone(), window, cx),
                    ));
            }
            Some(Sheet::Outbound {
                original, editor, ..
            }) => {
                let original = original.clone();
                let editor = editor.clone();
                tab_order.push(editor.focus_handle(cx));
                tab_order.extend(
                    ["format-json", "reset-json", "copy-json", "save-outbound"]
                        .map(|id| self.focus(id, cx)),
                );
                sheet=sheet.child(l.text("Contains credentials. Edit only a trusted server. Disconnect it before saving."))
                    .child(editor.clone())
                    .child(l.row().flex_wrap()
                        .child(self.button("format-json","Format JSON",None,Button::Plain,false,self.busy,cx,|view,_,cx|{
                            let Some(Sheet::Outbound{editor,..})=&view.sheet else{return;};
                            match serde_json::from_str::<Value>(editor.read(cx).value()){
                                Ok(value)=>{
                                    let text=serde_json::to_string_pretty(&value).expect("JSON value serializes");
                                    editor.update(cx,|field,cx|field.set_value(text.into(),cx));
                                    view.error=None;
                                }
                                Err(_)=>view.error=Some("Invalid outbound".into()),
                            }
                            cx.notify();
                        }))
                        .child(self.button("reset-json","Reset",None,Button::Plain,false,self.busy,cx,move |view,_,cx|{
                            if let Some(Sheet::Outbound{editor,..})=&view.sheet {
                                editor.update(cx,|field,cx|field.set_value(original.clone().into(),cx));
                            }
                            cx.notify();
                        }))
                        .child(self.button("copy-json","Copy JSON",Some("copy"),Button::Plain,false,self.busy,cx,|view,_,cx|{
                            if let Some(Sheet::Outbound{editor,..})=&view.sheet {
                                let text=editor.read(cx).value().to_owned();
                                cx.write_clipboard(ClipboardKind::Standard,ClipboardItem::new_string(text));
                            }
                        })))
                    .child(self.button("save-outbound","Save changes",None,Button::Primary,false,self.busy,cx,|view,_,cx|view.save_outbound(cx)));
            }
            Some(Sheet::Budget {
                id,
                data,
                limit,
                enabled,
            }) => {
                let id = id.clone();
                let limit = limit.clone();
                let exists = data.is_object();
                let enabled = *enabled;
                let used = data["usedBytes"].as_u64().unwrap_or_default();
                let limit_bytes = data["limitBytes"].as_u64().unwrap_or_default();
                let percent =
                    (u128::from(used) * 100 / u128::from(limit_bytes.max(1))).min(100) as u32;
                let name = self
                    .server(&id)
                    .map_or("", |server| server.name.as_str())
                    .to_owned();
                sheet = sheet
                    .child(
                        l.text(
                            "Warn at 80% and disconnect at 100%. Usage accumulates until reset.",
                        ),
                    )
                    .child(name)
                    .when(exists, |el| {
                        el.child(format!(
                            "{} / {} MB · {percent}%",
                            used / 1_048_576,
                            limit_bytes / 1_048_576
                        ))
                    })
                    .when(self.model.quiet(), |el| {
                        el.child(l.text("Tracking and enforcement are paused in Ultra Low Usage."))
                    })
                    .child(l.text("Limit in MB"))
                    .child(limit.clone());
                tab_order.push(limit.focus_handle(cx));
                let focus = self.focus("budget-toggle", cx);
                tab_order.extend([focus.clone(), self.focus("save-budget", cx)]);
                if exists {
                    tab_order.push(self.focus("reset-budget", cx));
                }
                let target = cx.weak_entity();
                let toggle = design::activate(
                    design::toggle(p, l, enabled, &focus),
                    self.busy,
                    move |_, cx| {
                        let _ = target.update(cx, |view, cx| {
                            if let Some(Sheet::Budget { enabled, .. }) = &mut view.sheet {
                                *enabled = !*enabled;
                                cx.notify();
                            }
                        });
                    },
                );
                sheet = sheet
                    .child(l.row().child(l.text("Enforce budget")).child(toggle))
                    .child(self.button(
                        "save-budget",
                        "Save budget",
                        None,
                        Button::Primary,
                        false,
                        self.busy,
                        cx,
                        |view, _, cx| view.save_budget(cx),
                    ))
                    .when(exists, |el| {
                        el.child(self.button(
                            "reset-budget",
                            "Reset usage",
                            None,
                            Button::Plain,
                            false,
                            self.busy,
                            cx,
                            move |view, window, cx| {
                                view.confirm(
                                    "Reset usage?",
                                    "Reset usage",
                                    Request::ResetDataBudget {
                                        server_id: id.clone(),
                                    },
                                    window,
                                    cx,
                                )
                            },
                        ))
                    });
            }
            Some(Sheet::History(group)) => {
                let group = group.clone();
                let history = self
                    .model
                    .subscription_history
                    .get(&group)
                    .cloned()
                    .unwrap_or_default();
                sheet = sheet.child(l.text("The last five changes are saved on this device."));
                if history.is_empty() {
                    sheet = sheet.child(l.text("No subscription changes recorded yet."));
                }
                for entry in history {
                    let group = group.clone();
                    let Some(id) = entry["id"].as_str().map(str::to_owned) else {
                        continue;
                    };
                    let key = format!("restore:{id}");
                    tab_order.push(self.focus(&key, cx));
                    let kind = if entry["restored"] == true {
                        "Restored"
                    } else {
                        "Refreshed"
                    };
                    let time = entry["at"]
                        .as_i64()
                        .and_then(|millis| jiff::Timestamp::from_millisecond(millis).ok())
                        .map(|timestamp| {
                            timestamp
                                .to_zoned_datetime(jiff::tz::TimeZone::system())
                                .strftime("%Y-%m-%d %H:%M")
                                .to_string()
                        });
                    sheet =
                        sheet.child(
                            design::card(p)
                                .gap(px(6.))
                                .child(l.row().justify_between().child(l.text(kind)).children(time))
                                .child(format!(
                                    "{} {} · {} {} · {} {}",
                                    l.text("Added"),
                                    entry["added"],
                                    l.text("Removed"),
                                    entry["removed"],
                                    l.text("Changed"),
                                    entry["changed"]
                                ))
                                .child(div().id(SharedString::from(key.clone())).child(
                                    self.control(
                                        &key,
                                        "restore",
                                        "Restore previous servers",
                                        None,
                                        Button::Secondary,
                                        false,
                                        self.busy,
                                        cx,
                                        move |view, window, cx| {
                                            let title = view.l.text("Restore previous servers?");
                                            view.confirm(
                                                &title,
                                                "Restore",
                                                Request::RestoreSubscription {
                                                    group: group.clone(),
                                                    id: id.clone(),
                                                },
                                                window,
                                                cx,
                                            );
                                        },
                                    ),
                                )),
                        );
                }
            }
            Some(Sheet::Chain) => {
                sheet = sheet.child(self.chain_body(&mut tab_order, cx));
            }
            None => {}
        }
        if let Some(error) = &self.error {
            sheet = sheet.child(div().text_color(rgb(p.danger)).child(l.text(error)));
        }
        div()
            .size_full()
            .relative()
            .child(body)
            .child(design::sheet(p, l, sheet).on_key_down(cx.listener(
                move |view, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && !view.busy {
                        view.clear_health_task();
                        view.sheet = None;
                        cx.notify();
                        cx.stop_propagation();
                    } else if event.keystroke.key == "tab" {
                        let index = tab_order.iter().position(|focus| focus.is_focused(window));
                        let next = if event.keystroke.modifiers.shift {
                            index.map_or(tab_order.len() - 1, |i| {
                                (i + tab_order.len() - 1) % tab_order.len()
                            })
                        } else {
                            index.map_or(0, |i| (i + 1) % tab_order.len())
                        };
                        tab_order[next].focus(window, cx);
                        cx.stop_propagation();
                    }
                },
            )))
    }
}

#[cfg(test)]
mod tests {
    use super::country;
    #[test]
    fn matches_the_reference_country_label_conventions() {
        assert_eq!(country("🇮🇷 Office").map(|c| c.code.as_str()), Some("IR"));
        assert_eq!(country("[DE] Office").map(|c| c.code.as_str()), Some("DE"));
        assert_eq!(country("US · Office").map(|c| c.code.as_str()), Some("US"));
        assert!(country("Work").is_none());
    }
}
