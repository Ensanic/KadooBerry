use gpui::{prelude::*, *};
use kadooberry::{Client, Request, commands};
use serde_json::Value;

use crate::design::{self, Button, Locale, Palette, input::TextInput};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Timeline,
    Health,
    Log,
}

impl Tab {
    fn prompt(self) -> &'static str {
        match self {
            Self::Timeline => "Clear the timeline?",
            Self::Health => "Clear all health measurements?",
            Self::Log => "Clear log entries?",
        }
    }

    fn request(self, client: &Client, clear: bool) -> Result<Value, String> {
        match self {
            Self::Timeline => {
                if clear {
                    commands::clear_timeline(client)?;
                }
                commands::timeline(Some(200), client)
            }
            Self::Health => {
                if clear {
                    commands::clear_server_health(None, client)?;
                }
                commands::server_health(None, client)
            }
            Self::Log => commands::dispatch(Request::Log { clear }, client),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Level,
    Source,
}

const LEVELS: [&str; 4] = ["error", "warning", "info", "debug"];
const LEVEL_LABELS: [&str; 4] = [
    "Errors only",
    "Warnings and errors",
    "Info and above",
    "All levels",
];
const SOURCES: [&str; 3] = ["", "app", "core"];
const SOURCE_LABELS: [&str; 3] = ["All sources", "KadooBerry", "Xray"];

pub struct Activity {
    client: Client,
    tab: Tab,
    rows: Vec<Value>,
    generation: u64,
    busy: bool,
    loading: bool,
    refresh_waiting: bool,
    raw_scroll: ScrollHandle,
    error: Option<String>,
    notice: Option<&'static str>,
    clear: Option<Tab>,
    open_menu: Option<Menu>,
    level: usize,
    source: usize,
    palette: Palette,
    locale: Locale,
    focus: [FocusHandle; 17],
    search: Entity<TextInput>,
    _search_events: Subscription,
}

impl Activity {
    pub fn new(client: Client, locale: Locale, palette: Palette, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| TextInput::new(locale.text("Search the log"), "".into(), palette, cx));
        let observe = cx.observe(&search, |_, _, cx| cx.notify());
        let mut view = Self {
            client,
            tab: Tab::Timeline,
            rows: vec![],
            generation: 0,
            busy: false,
            loading: false,
            refresh_waiting: false,
            raw_scroll: ScrollHandle::new(),
            error: None,
            notice: None,
            clear: None,
            open_menu: None,
            level: 3,
            source: 0,
            palette,
            locale,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            search,
            _search_events: observe,
        };
        view.refresh(Tab::Timeline, false, cx);
        view
    }

    pub fn appearance(&mut self, palette: Palette, locale: Locale, cx: &mut Context<Self>) {
        self.palette = palette;
        self.locale = locale;
        self.search.update(cx, |field, _| {
            field.appearance(palette, locale.text("Search the log"))
        });
        cx.notify();
    }

    pub fn enter(&mut self, cx: &mut Context<Self>) {
        self.refresh(self.tab, false, cx);
    }

    pub fn leave(&mut self) {
        self.client.follow_log(false);
        self.refresh_waiting = false;
        self.rows.clear();
        self.clear = None;
        self.open_menu = None;
        self.generation = self.generation.wrapping_add(1);
        self.busy = false;
        self.loading = false;
    }

    pub fn log_updated(&mut self, cx: &mut Context<Self>) {
        if self.tab != Tab::Log {
            return;
        }
        if self.busy {
            self.refresh_waiting = true;
        } else {
            self.load(Tab::Log, false, false, cx);
        }
    }

    fn refresh(&mut self, tab: Tab, clear: bool, cx: &mut Context<Self>) {
        self.load(tab, clear, true, cx);
    }

    fn load(&mut self, tab: Tab, clear: bool, loading: bool, cx: &mut Context<Self>) {
        let switched = self.tab != tab;
        if switched {
            self.rows.clear();
        }
        self.tab = tab;
        self.client.follow_log(tab == Tab::Log);
        self.refresh_waiting = false;
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let client = self.client.clone();
        self.busy = true;
        self.loading = loading;
        self.error = None;
        if loading {
            self.notice = None;
        }
        cx.spawn(async move |view, cx| {
            let result = client.run(move |client| tab.request(client, clear)).await;
            let _ = view.update(cx, |view, cx| {
                if view.generation != generation {
                    return;
                }
                view.busy = false;
                view.loading = false;
                match result {
                    Ok(Value::Array(rows)) => {
                        let follow = tab == Tab::Log
                            && (switched
                                || view.raw_scroll.max_offset().y + view.raw_scroll.offset().y
                                    <= px(20.));
                        view.rows = rows;
                        if follow {
                            view.raw_scroll.scroll_to_bottom();
                        }
                    }
                    Ok(_) => view.error = Some("Unexpected activity data.".into()),
                    Err(error) => view.error = Some(error),
                }
                if std::mem::take(&mut view.refresh_waiting) {
                    view.log_updated(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn button(
        &self,
        index: usize,
        id: &'static str,
        label: &str,
        variant: Button,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let weak = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.locale.text(label),
                self.palette,
                variant,
                &self.focus[index],
                selected,
                disabled,
            ),
            disabled,
            move |window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    action(view, window, cx);
                    cx.notify();
                });
            },
        )
    }

    fn filters(&self, menu: Menu, cx: &Context<Self>) -> Div {
        let (index, label, labels): (usize, &str, &[&str]) = match menu {
            Menu::Level => (8, LEVEL_LABELS[self.level], &LEVEL_LABELS),
            Menu::Source => (9, SOURCE_LABELS[self.source], &SOURCE_LABELS),
        };
        let selected = if menu == Menu::Level {
            self.level
        } else {
            self.source
        };
        let p = self.palette;
        let button = self
            .button(
                index,
                label_id(menu),
                label,
                Button::Select,
                false,
                false,
                cx,
                move |view, window, cx| {
                    view.open_menu = (view.open_menu != Some(menu)).then_some(menu);
                    if view.open_menu.is_some() {
                        window.focus(&view.focus[10 + selected], cx);
                    }
                },
            )
            .child(design::icon("select-chevron", self.locale, 16., 0x8a8fa8));
        let mut root = div().flex().flex_col().child(button);
        if self.open_menu == Some(menu) {
            let mut items = design::card(p).p(px(4.)).gap(px(2.));
            for (i, label) in labels.iter().enumerate() {
                items = items.child(self.button(
                    10 + i,
                    label,
                    label,
                    Button::Tab,
                    selected == i,
                    false,
                    cx,
                    move |view, window, cx| {
                        if menu == Menu::Level {
                            view.level = i;
                        } else {
                            view.source = i;
                        }
                        view.open_menu = None;
                        window.focus(&view.focus[index], cx);
                    },
                ));
            }
            let weak = cx.weak_entity();
            root = root.child(items.on_key_down(move |event: &KeyDownEvent, window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    if event.keystroke.key == "escape" {
                        view.open_menu = None;
                        window.focus(&view.focus[index], cx);
                        cx.notify();
                        cx.stop_propagation();
                    } else if matches!(event.keystroke.key.as_str(), "up" | "down") {
                        let len = labels.len();
                        let current = (0..len)
                            .find(|i| view.focus[10 + i].is_focused(window))
                            .unwrap_or(selected);
                        let offset = if event.keystroke.key == "up" {
                            len - 1
                        } else {
                            1
                        };
                        window.focus(&view.focus[10 + (current + offset) % len], cx);
                        cx.stop_propagation();
                    }
                });
            }));
        }
        root
    }

    fn visible_logs(&self, query: &str) -> impl Iterator<Item = &Value> {
        let needle = query.trim().to_lowercase();
        self.rows
            .iter()
            .filter(move |row| log_matches(row, self.level, self.source, &needle))
    }

    fn raw(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let l = self.locale;
        let query = self.search.read(cx).value();
        let count = self.visible_logs(query).count();
        let copy = self
            .button(
                5,
                "copy-log",
                "Copy",
                Button::Secondary,
                false,
                count == 0,
                cx,
                |view, _, cx| {
                    let text = view
                        .visible_logs(view.search.read(cx).value())
                        .map(|entry| {
                            format!(
                                "{} [{}] {}",
                                clock(entry),
                                text(entry, "level"),
                                text(entry, "text")
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
                    view.notice = Some("Log copied");
                },
            )
            .child(design::icon("copy", l, 17., p.primary));
        let content = self.visible_logs(query).map(|entry| {
            let level = text(entry, "level");
            let color = match level {
                "error" => 0xff9eaa,
                "warning" => 0xffc46b,
                "info" => 0xc7adff,
                _ => 0x8b90b8,
            };
            div()
                .flex()
                .gap(px(12.))
                .py(px(3.))
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(0x8b90b8))
                        .child(clock(entry)),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(58.))
                        .text_color(rgb(color))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(level.to_owned()),
                )
                .child(div().min_w_0().child(text(entry, "text").to_owned()))
        });
        let lines = div()
            .id("raw-logs")
            .overflow_y_scroll()
            .track_scroll(&self.raw_scroll)
            .h(px(400.))
            .p(px(18.))
            .rounded(px(16.))
            .bg(rgb(if p.dark { 0x070814 } else { 0x0f1122 }))
            .text_color(rgb(0xc9cdf0))
            .text_align(TextAlign::Left)
            .font_family("JetBrains Mono")
            .text_size(gpui::rems((12.5) / 16.))
            .line_height(gpui::rems((21.25) / 16.))
            .track_focus(&self.focus[14])
            .tab_stop(true)
            .children(content)
            .when(count == 0, |d| {
                d.child(l.text(if self.rows.is_empty() {
                    "No log entries yet"
                } else {
                    "No entries match these filters"
                }))
            });
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                l.row()
                    .items_start()
                    .flex_wrap()
                    .child(self.filters(Menu::Level, cx))
                    .child(self.filters(Menu::Source, cx))
                    .child(div().flex_1().min_w(px(140.)).child(self.search.clone()))
                    .child(copy),
            )
            .child(
                div()
                    .text_size(gpui::rems((13.) / 16.))
                    .text_color(rgb(p.muted))
                    .child(format!("{count} of {} entries", self.rows.len())),
            )
            .child(lines)
    }

    fn entry(&self, entry: &Value) -> Div {
        let l = self.locale;
        let p = self.palette;
        let kind = text(entry, "kind").replace('_', " ");
        let server = text(entry, "serverName");
        let title = if server.is_empty() {
            kind
        } else {
            format!("{kind} · {server}")
        };
        l.row()
            .gap(px(20.))
            .py(px(13.))
            .child(
                div()
                    .w(px(65.))
                    .flex_none()
                    .text_size(gpui::rems((12.) / 16.))
                    .text_color(rgb(p.muted))
                    .child(clock(entry)),
            )
            .child(
                div()
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(match text(entry, "kind") {
                        "connected" | "resumed" => p.good,
                        "error" => p.danger,
                        "paused" => p.warn,
                        _ => p.primary,
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        div()
                            .text_size(gpui::rems((13.) / 16.))
                            .text_color(rgb(p.muted))
                            .child(l.text(text(entry, "detail"))),
                    ),
            )
    }

    fn health(&self, row: &Value) -> Div {
        health_card(row, self.palette, self.locale)
    }
}

impl Render for Activity {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let p = self.palette;
        let tabs = [
            (Tab::Timeline, "timeline", "Timeline"),
            (Tab::Health, "health", "Health"),
            (Tab::Log, "log", "Log"),
        ]
        .into_iter()
        .enumerate()
        .fold(design::tabs(p, l), |row, (i, (tab, id, title))| {
            row.child(
                self.button(
                    i,
                    id,
                    title,
                    Button::Tab,
                    self.tab == tab,
                    false,
                    cx,
                    move |view, _, cx| view.refresh(tab, false, cx),
                )
                .min_w(px(94.)),
            )
        });
        let tools = l
            .row()
            .child(
                self.button(
                    3,
                    "refresh",
                    "Refresh",
                    Button::Secondary,
                    false,
                    self.busy,
                    cx,
                    |view, _, cx| view.refresh(view.tab, false, cx),
                )
                .child(design::icon("refresh", l, 17., p.primary)),
            )
            .child(
                self.button(
                    4,
                    "clear",
                    "Clear",
                    Button::Plain,
                    false,
                    self.busy,
                    cx,
                    |view, window, cx| {
                        view.clear = Some(view.tab);
                        window.focus(&view.focus[6], cx);
                    },
                )
                .child(design::icon("trash", l, 17., p.primary)),
            );
        let body = if self.tab == Tab::Log {
            self.raw(cx)
        } else if self.rows.is_empty() && !self.busy {
            design::card(p)
                .py(px(56.))
                .text_align(TextAlign::Center)
                .text_color(rgb(p.muted))
                .child(l.text(if self.tab == Tab::Health {
                    "Add a server to measure its health."
                } else {
                    "Connection events will appear here."
                }))
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .children(self.rows.iter().map(|row| {
                    if self.tab == Tab::Health {
                        self.health(row)
                    } else {
                        self.entry(row)
                    }
                }))
        };

        let root = div().relative().size_full().child(
            div()
                .id("activity-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(
                    l.body(div())
                        .w(relative(0.95))
                        .max_w(px(980.))
                        .mx_auto()
                        .px(px(12.))
                        .pt(px(24.))
                        .pb(px(40.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(l.title("Activity", 26.))
                        .children(crate::guide::banner(cx))
                        .child(l.row().child(tabs))
                        .child(tools)
                        .children(
                            self.error
                                .as_ref()
                                .map(|err| div().text_color(rgb(p.danger)).child(l.text(err))),
                        )
                        .children(self.notice.map(|msg| l.text(msg)))
                        .when(self.loading, |el| el.child(l.text("Loading…")))
                        .child(body),
                ),
        );
        let Some(confirm) = self.clear else {
            return root;
        };
        let weak = cx.weak_entity();
        root.child(design::dialog(
            p,
            l,
            div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .child(l.text(confirm.prompt()))
                .child(
                    l.row()
                        .justify_end()
                        .child(
                            self.button(
                                6,
                                "cancel",
                                "Cancel",
                                Button::Secondary,
                                false,
                                false,
                                cx,
                                |view, window, cx| {
                                    view.clear = None;
                                    window.focus(&view.focus[4], cx);
                                },
                            )
                            .min_w(px(96.)),
                        )
                        .child(
                            self.button(
                                7,
                                "confirm",
                                "Clear",
                                Button::Danger,
                                false,
                                false,
                                cx,
                                move |view, window, cx| {
                                    view.clear = None;
                                    window.focus(&view.focus[4], cx);
                                    view.refresh(confirm, true, cx);
                                },
                            )
                            .min_w(px(96.)),
                        ),
                )
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let _ = weak.update(cx, |view, cx| match event.keystroke.key.as_str() {
                        "escape" => {
                            view.clear = None;
                            window.focus(&view.focus[4], cx);
                            cx.notify();
                            cx.stop_propagation();
                        }
                        "tab" => {
                            let to = if view.focus[6].is_focused(window) {
                                7
                            } else {
                                6
                            };
                            window.focus(&view.focus[to], cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    });
                }),
        ))
    }
}

fn label_id(menu: Menu) -> &'static str {
    match menu {
        Menu::Level => "show-levels",
        Menu::Source => "show-source",
    }
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}

fn number(row: &Value, key: &str) -> u64 {
    row[key].as_u64().unwrap_or_default()
}

fn clock(row: &Value) -> String {
    jiff::Timestamp::from_millisecond(row["tsMs"].as_i64().unwrap_or_default())
        .map(|stamp| {
            stamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| "—".into())
}

fn log_matches(row: &Value, level: usize, source: usize, needle: &str) -> bool {
    LEVELS
        .iter()
        .position(|name| *name == text(row, "level"))
        .is_some_and(|rank| rank <= level)
        && (source == 0 || text(row, "source") == SOURCES[source])
        && (needle.is_empty() || text(row, "text").to_lowercase().contains(needle))
}

#[cfg(test)]
mod tests {
    #[test]
    fn log_filter_combines_severity_source_and_text() {
        let row = serde_json::json!({"level":"warning","source":"core","text":"Read TIMEOUT"});
        assert!(super::log_matches(&row, 1, 2, "timeout"));
        assert!(!super::log_matches(&row, 0, 2, "timeout"));
        assert!(!super::log_matches(&row, 3, 1, "timeout"));
        assert!(!super::log_matches(&row, 3, 0, "connected"));
    }
}

pub(crate) fn health_card(row: &Value, p: Palette, l: Locale) -> Div {
    let attempts = number(row, "attempts");
    let samples = row["samples"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let measured = attempts > 0 || !samples.is_empty();
    let rating = if measured {
        format!("{}/100", number(row, "reliabilityScore")).into()
    } else {
        l.text("No data")
    };
    let box_ = design::card(p).py(px(18.)).child(
        l.row()
            .justify_between()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(row, "serverName").to_owned()),
            )
            .child(
                div()
                    .rounded_full()
                    .px(px(10.))
                    .bg(rgb(p.tonal))
                    .text_color(rgb(p.primary))
                    .child(rating),
            ),
    );
    if !measured {
        return box_.child(l.text("Connect or run a latency test to start."));
    }
    let max = number(row, "maxMs").max(1);
    let trace = l
        .row()
        .gap(px(3.))
        .items_end()
        .children(samples.iter().map(|sample| {
            let ok = sample["ok"].as_bool().unwrap_or(false);
            let height = if ok {
                34. * (number(sample, "ms").max(1).min(max) as f32 / max as f32)
            } else {
                34.
            };
            div()
                .flex()
                .flex_col()
                .justify_end()
                .w(px(8.))
                .h(px(34.))
                .bg(rgb(p.track))
                .child(
                    div()
                        .h(px(height))
                        .bg(rgb(if ok { p.good } else { p.danger })),
                )
        }));
    let metric = |key: &str| {
        row[key]
            .as_u64()
            .map_or_else(|| "—".to_owned(), |n| format!("{n} ms"))
    };
    box_.when(!samples.is_empty(), |d| d.child(trace))
        .child(div().text_color(rgb(p.muted)).child(format!(
            "{} {} · {} {} · {} {} · {} {}",
            l.text("Average"),
            metric("avgMs"),
            l.text("Jitter"),
            metric("jitterMs"),
            l.text("Min"),
            metric("minMs"),
            l.text("Max"),
            metric("maxMs")
        )))
        .child(if attempts == 0 {
            l.text("No connection attempts")
        } else {
            format!(
                "{} of {} connections succeeded · {}%",
                number(row, "successes"),
                attempts,
                number(row, "successRate")
            )
            .into()
        })
}
