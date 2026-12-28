//! Free configuration finder backed by the existing bounded scan.
use std::collections::HashMap;

use gpui::{prelude::*, *};
use kadooberry::{Client, Request, commands};
use serde::Deserialize;

use crate::design::{self, Button, Locale, Palette, input::TextInput};

const SOURCES_FILE: &str = "ui-free-sources";

fn default_sources() -> String {
    commands::free_sources().join("\n")
}

fn load_sources(client: &Client) -> Result<String, String> {
    let path = client.native_ui_directory()?.join(SOURCES_FILE);
    match std::fs::read_to_string(path) {
        Ok(value) if !value.is_empty() => Ok(value),
        Ok(_) => Ok(default_sources()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(default_sources()),
        Err(error) => Err(error.to_string()),
    }
}

fn selected_sources(text: &str) -> Option<Vec<String>> {
    let urls: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|source| source.starts_with("https://"))
        .map(str::to_owned)
        .collect();
    (!urls.is_empty()).then_some(urls)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    name: String,
    protocol: String,
    host: String,
    port: u16,
    ping_ms: u64,
    link: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    working: Vec<Candidate>,
    tested: usize,
    skipped_dead: usize,
    newly_dead: usize,
    total_dead: usize,
    sources_ok: usize,
}

pub struct FreeConfigs {
    client: Client,
    p: Palette,
    l: Locale,
    sources: Entity<TextInput>,
    show_sources: bool,
    saved_sources: Option<String>,
    saving_sources: bool,
    pending_source_save: bool,
    _source_blur: Subscription,
    scanning: bool,
    importing: bool,
    report: Option<Report>,
    blocked: usize,
    error: Option<String>,
    notice: Option<&'static str>,
    focus: HashMap<String, FocusHandle>,
}
pub struct Connected;
impl EventEmitter<Connected> for FreeConfigs {}

impl FreeConfigs {
    pub fn new(
        client: Client,
        p: Palette,
        l: Locale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sources = cx.new(|cx| {
            TextInput::new(l.text("One HTTPS source URL per line"), "".into(), p, cx)
                .preserve_lines()
        });
        let focus = sources.focus_handle(cx);
        let source_blur = cx.on_blur(&focus, window, |view, _, cx| view.save_sources(cx));
        let mut view = Self {
            client,
            p,
            l,
            sources,
            show_sources: false,
            saved_sources: None,
            saving_sources: false,
            pending_source_save: false,
            _source_blur: source_blur,
            scanning: false,
            importing: false,
            report: None,
            blocked: 0,
            error: None,
            notice: None,
            focus: HashMap::new(),
        };
        view.load(cx);
        view.count(false, cx);
        view
    }

    pub fn appearance(&mut self, p: Palette, l: Locale, cx: &mut Context<Self>) {
        self.p = p;
        self.l = l;
        self.sources.update(cx, |field, cx| {
            field.appearance(p, l.text("One HTTPS source URL per line"));
            cx.notify();
        });
        cx.notify();
    }

    fn load(&self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(load_sources).await;
            let _ = view.update(cx, |view, cx| {
                let value = result.unwrap_or_else(|error| {
                    view.error = Some(error);
                    default_sources()
                });
                view.sources.update(cx, |field, cx| {
                    field.set_value(value.clone().into(), cx);
                });
                view.saved_sources = Some(value);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_sources(&mut self, cx: &mut Context<Self>) {
        let Some(saved) = &self.saved_sources else {
            return;
        };
        if self.saving_sources {
            self.pending_source_save = true;
            return;
        }
        let value = self.sources.read(cx).value();
        if value == saved {
            return;
        }
        self.saving_sources = true;
        let value = value.to_owned();
        let data = value.clone();
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| {
                    crate::settings_guard::save_file(
                        &client.native_ui_directory()?,
                        SOURCES_FILE,
                        data.as_bytes(),
                    )
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.saving_sources = false;
                match result {
                    Ok(()) => view.saved_sources = Some(value),
                    Err(error) => view.error = Some(error),
                }
                if std::mem::take(&mut view.pending_source_save) {
                    view.save_sources(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn count(&mut self, clear: bool, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| {
                    if clear {
                        commands::free_clear_dead(client)?;
                    }
                    commands::free_dead_count(client)
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(count) => {
                        view.blocked = count;
                        if clear {
                            view.notice = Some("Dead-host list cleared");
                        }
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning || self.saved_sources.is_none() {
            return;
        }
        self.scanning = true;
        self.error = None;
        self.notice = None;
        let sources = selected_sources(self.sources.read(cx).value());
        self.save_sources(cx);
        let client = self.client.clone();
        cx.spawn(async move |view,cx| {
            let result = client.run(move |client| {
                serde_json::from_value::<Report>(commands::free_scan(sources,client)?).map_err(|error| error.to_string())
            }).await;
            let _ = view.update(cx,|view,cx| {
                view.scanning = false;
                match result {
                    Ok(report) => {
                        view.blocked = report.total_dead;
                        if report.working.is_empty() {
                            view.notice = Some("No working free servers found in this batch. Try again to test the next batch.");
                        }
                        view.report = Some(report);
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn import(&mut self, index: usize, connect: bool, cx: &mut Context<Self>) {
        if self.importing {
            return;
        }
        let Some(candidate) = self
            .report
            .as_ref()
            .and_then(|report| report.working.get(index))
        else {
            return;
        };
        let link = candidate.link.clone();
        let host = candidate.host.clone();
        let port = candidate.port;
        self.importing = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| {
                    let before = if connect {
                        commands::dispatch(Request::Load, client)?
                    } else {
                        serde_json::Value::Null
                    };
                    let model = commands::dispatch(
                        Request::Import {
                            text: link,
                            group: "Free".into(),
                            password: None,
                        },
                        client,
                    )?;
                    if connect {
                        let rows = model["servers"].as_array().ok_or("No servers yet")?;
                        let previous = before["servers"].as_array().ok_or("No servers yet")?;
                        let selected = rows
                            .iter()
                            .find(|row| !previous.iter().any(|prior| prior["id"] == row["id"]))
                            .or_else(|| {
                                rows.iter()
                                    .find(|row| row["host"] == host.as_str() && row["port"] == port)
                            })
                            .and_then(|row| row["id"].as_str())
                            .ok_or("Unknown server.")?;
                        commands::dispatch(
                            Request::Select {
                                id: selected.to_owned(),
                            },
                            client,
                        )?;
                        commands::dispatch(Request::Connect, client)?;
                    }
                    Ok(())
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.importing = false;
                match result {
                    Ok(()) if connect => cx.emit(Connected),
                    Ok(()) => view.notice = Some("Server saved"),
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn button(
        &mut self,
        key: &str,
        id: &'static str,
        label: &str,
        style: Button,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let focus = self
            .focus
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle());
        let target = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                focus,
                false,
                disabled,
            ),
            disabled,
            move |window, cx| {
                let _ = target.update(cx, |view, cx| action(view, window, cx));
            },
        )
    }
}

impl Render for FreeConfigs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let busy = self.scanning;
        let clear=self.button("clear","clear","Clear dead list",Button::Plain,busy || self.blocked==0,cx,|view,window,cx| {
            let message=view.l.text("Clear the local dead-host blocklist so previously failed servers can be tested again?");
            let labels=[PromptButton::cancel(view.l.text("Cancel")),PromptButton::Other(view.l.text("Clear"))];
            let answer=window.prompt(PromptLevel::Warning,&message,None,&labels,cx);
            cx.spawn(async move |view,cx| {
                if answer.await==Ok(1) {let _=view.update(cx,|view,cx| {if !view.scanning {view.count(true,cx);}});}
            }).detach();
        });
        let mut body = div().flex().flex_col().gap(px(12.)).child(
            l.row()
                .flex_wrap()
                .child(self.button(
                    "scan",
                    "scan",
                    "Find servers",
                    Button::Primary,
                    busy,
                    cx,
                    |view, _, cx| view.scan(cx),
                ))
                .child(clear)
                .child(div().flex_1())
                .child(div().text_color(rgb(p.muted)).child(format!(
                    "{}{}",
                    l.text("Blocked dead hosts: "),
                    self.blocked
                ))),
        );
        let status = if busy {
            l.text("Fetching and testing with minimal data…")
                .to_string()
        } else if let Some(report) = &self.report {
            format!(
                "{}: {} · {}: {} · {}: {} · {}: {} · {}: {}",
                l.text("Working"),
                report.working.len(),
                l.text("Tested"),
                report.tested,
                l.text("Skipped dead"),
                report.skipped_dead,
                l.text("New dead"),
                report.newly_dead,
                l.text("Sources"),
                report.sources_ok
            )
        } else {
            l.text(
                "Low-bandwidth scan: failed hosts are saved locally and skipped on future scans.",
            )
            .to_string()
        };
        body = body
            .child(div().text_color(rgb(p.muted)).child(status))
            .child(self.button(
                "sources",
                "sources",
                "Free config sources",
                Button::Plain,
                false,
                cx,
                |view, _, cx| {
                    if view.show_sources {
                        view.save_sources(cx);
                    }
                    view.show_sources = !view.show_sources;
                    cx.notify();
                },
            ))
            .when(self.show_sources, |body| {
                if self.saved_sources.is_some() {
                    body.child(self.sources.clone())
                } else {
                    body.child(l.text("Loading…"))
                }
            });
        let total = self
            .report
            .as_ref()
            .map_or(0, |report| report.working.len());
        if total == 0 {
            body = body.child(
                design::card(p)
                    .min_h(px(160.))
                    .items_center()
                    .justify_center()
                    .child(design::icon("bolt", l, 30., p.primary))
                    .child(l.text(if busy {
                        "Scanning low-bandwidth sources…"
                    } else {
                        "Tap Find servers to scan for working free configs"
                    })),
            );
        }
        for i in 0..total {
            let candidate = &self
                .report
                .as_ref()
                .expect("reported free configurations")
                .working[i];
            let row = l
                .row()
                .id(("free-server", i))
                .flex_wrap()
                .gap(px(10.))
                .bg(rgb(p.surface))
                .p(px(10.))
                .rounded(px(12.))
                .border_1()
                .border_color(rgb(p.line))
                .children(crate::servers::country_code(&candidate.name).map(design::flag))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(candidate.name.clone())
                        .child(
                            div()
                                .text_size(gpui::rems((12.) / 16.))
                                .text_color(rgb(p.muted))
                                .child(format!(
                                    "{} · {}:{}",
                                    candidate.protocol, candidate.host, candidate.port
                                )),
                        ),
                )
                .child(format!("{} ms", candidate.ping_ms));
            body = body.child(
                row.child(self.button(
                    &format!("save:{i}"),
                    "save",
                    "Save",
                    Button::Secondary,
                    self.importing,
                    cx,
                    move |view, _, cx| view.import(i, false, cx),
                ))
                .child(self.button(
                    &format!("connect:{i}"),
                    "connect",
                    "Connect",
                    Button::Primary,
                    self.importing,
                    cx,
                    move |view, _, cx| view.import(i, true, cx),
                )),
            );
        }
        body.children(
            self.error
                .as_ref()
                .map(|error| div().text_color(rgb(p.danger)).child(l.text(error))),
        )
        .children(
            self.notice
                .map(|notice| div().text_color(rgb(p.muted)).child(l.text(notice))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::selected_sources;

    #[test]
    fn only_https_lines_are_passed_to_the_scan() {
        assert_eq!(
            selected_sources(
                "  https://example.com/feed\nhttp://example.com/ignored\n\nhttps://example.net/feed "
            ),
            Some(vec![
                "https://example.com/feed".into(),
                "https://example.net/feed".into()
            ])
        );
        assert_eq!(selected_sources("bad\n"), None);
    }
}
