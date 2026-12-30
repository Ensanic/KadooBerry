//! Offline creation and creator-password inspection of protected links.
use crate::design::{self, Button, Locale, Palette, input::TextInput};
use gpui::{prelude::*, *};
use kadooberry::{Client, commands};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Auto,
    Config,
    Subscription,
}
impl Kind {
    fn command(self) -> &'static str {
        match self {
            Self::Subscription => "subscription",
            _ => "config",
        }
    }
}
struct Item {
    kind: Kind,
    name: String,
    protocol: String,
    payload: String,
}
struct Output {
    name: String,
    protocol: String,
    link: String,
}
struct OutputField {
    name: String,
    protocol: String,
    link: Entity<TextInput>,
    copy: FocusHandle,
}
fn items(text: &str, forced: Kind) -> Vec<Item> {
    let source = text.trim();
    if source.is_empty() {
        return Vec::new();
    }
    if source.starts_with('{') && source.ends_with('}') {
        if let Ok(value) = serde_json::from_str::<Value>(source) {
            return vec![Item {
                kind: if forced == Kind::Subscription {
                    forced
                } else {
                    Kind::Config
                },
                protocol: value["protocol"]
                    .as_str()
                    .unwrap_or("JSON")
                    .to_ascii_uppercase(),
                name: value["tag"].as_str().unwrap_or("Config #1").to_owned(),
                payload: source.to_owned(),
            }];
        }
    }
    source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("//"))
        .enumerate()
        .map(|(i, line)| {
            let url = url::Url::parse(line).ok();
            let scheme = url.as_ref().map(url::Url::scheme).unwrap_or_default();
            let http = matches!(scheme, "http" | "https");
            let kind = if forced != Kind::Auto {
                forced
            } else if http
                && url
                    .as_ref()
                    .is_some_and(|url| url.username().is_empty() && url.password().is_none())
            {
                Kind::Subscription
            } else {
                Kind::Config
            };
            let protocol = if kind == Kind::Subscription {
                "SUB".into()
            } else if scheme.is_empty() {
                "RAW".into()
            } else {
                scheme.to_ascii_uppercase()
            };
            let name = url
                .as_ref()
                .and_then(|url| {
                    url.fragment()
                        .filter(|label| !label.is_empty())
                        .map(str::to_owned)
                        .or_else(|| url.host_str().map(str::to_owned))
                })
                .unwrap_or_else(|| format!("Item #{}", i + 1));
            Item {
                kind,
                name,
                protocol,
                payload: line.to_owned(),
            }
        })
        .collect()
}

const FIELDS: [&str; 7] = [
    "Config(s) or Subscription URL(s) — one per line",
    "Provider brand (optional)",
    "Group / Subscription name (optional)",
    "User password (optional — leave empty for 1-click)",
    "Creator password (optional — lets you inspect later)",
    "Protected link",
    "Creator password",
];
pub struct Close;
pub struct ProtectedLinks {
    client: Client,
    p: Palette,
    l: Locale,
    inputs: [Entity<TextInput>; 7],
    focus: [FocusHandle; 12],
    kind: Kind,
    inspect: bool,
    bundle: bool,
    busy: bool,
    output: Vec<OutputField>,
    decoded: Option<Value>,
    decoded_input: Entity<TextInput>,
    mask_generation: u64,
    counts: (usize, usize),
    error: Option<String>,
    copied: bool,
    _observer: Subscription,
}
impl EventEmitter<Close> for ProtectedLinks {}

impl ProtectedLinks {
    pub fn new(
        client: Client,
        l: Locale,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inputs = std::array::from_fn(|i| {
            cx.new(|cx| {
                let field = TextInput::new(l.text(FIELDS[i]), "".into(), p, cx);
                match i {
                    0 | 5 => field.multiline(),
                    3 | 4 | 6 => field.secret(),
                    _ => field,
                }
            })
        });
        let observer = cx.subscribe(&inputs[0], |view, _, _: &design::input::TextChanged, cx| {
            view.count_items(cx)
        });
        let decoded_input =
            cx.new(|cx| TextInput::new("".into(), "".into(), p, cx).read_only_multiline(false));
        let focus = std::array::from_fn(|_| cx.focus_handle());
        inputs[0].focus_handle(cx).focus(window, cx);
        Self {
            client,
            l,
            p,
            inputs,
            focus,
            kind: Kind::Auto,
            inspect: false,
            bundle: false,
            busy: false,
            output: Vec::new(),
            decoded: None,
            decoded_input,
            mask_generation: 0,
            counts: (0, 0),
            error: None,
            copied: false,
            _observer: observer,
        }
    }
    pub fn appearance(&mut self, p: Palette, l: Locale, cx: &mut Context<Self>) {
        self.p = p;
        self.l = l;
        for (field, hint) in self.inputs.iter().zip(FIELDS) {
            field.update(cx, |field, cx| {
                field.appearance(p, l.text(hint));
                cx.notify();
            });
        }
        for field in
            std::iter::once(&self.decoded_input).chain(self.output.iter().map(|out| &out.link))
        {
            field.update(cx, |field, cx| {
                field.appearance(p, "".into());
                cx.notify();
            });
        }
        cx.notify();
    }

    fn count_items(&mut self, cx: &mut Context<Self>) {
        let entries = items(self.inputs[0].read(cx).value(), self.kind);
        let configs = entries
            .iter()
            .filter(|item| item.kind == Kind::Config)
            .count();
        self.counts = (configs, entries.len() - configs);
        if configs <= 1 || self.counts.1 != 0 {
            self.bundle = false;
        }
        cx.notify();
    }

    pub fn mask(&mut self, cx: &mut Context<Self>) {
        self.mask_generation = self.mask_generation.wrapping_add(1);
        self.clear_decoded(cx);
        self.inputs[6].update(cx, TextInput::clear);
        cx.notify();
    }
    fn switch(&mut self, to: bool, cx: &mut Context<Self>) {
        if self.inspect == to {
            return;
        }
        self.inspect = to;
        self.error = None;
        self.clear_decoded(cx);
        self.copied = false;
        for i in [3, 4, 6] {
            self.inputs[i].update(cx, TextInput::clear);
        }
        cx.notify();
    }
    fn clear_decoded(&mut self, cx: &mut Context<Self>) {
        self.decoded = None;
        self.decoded_input.update(cx, TextInput::clear);
    }

    fn create(&mut self, mut entries: Vec<Item>, cx: &mut Context<Self>) {
        if self.busy || entries.is_empty() {
            return;
        }
        let provider = self.inputs[1].read(cx).value().trim().to_owned();
        let name = self.inputs[2].read(cx).value().trim().to_owned();
        let user = self.inputs[3].read(cx).value().to_owned();
        let creator = self.inputs[4].read(cx).value().to_owned();
        let client = self.client.clone();
        let bundle = self.bundle
            && entries.len() > 1
            && entries.iter().all(|item| item.kind == Kind::Config);
        self.busy = true;
        self.error = None;
        self.output.clear();
        self.copied = false;
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |_| {
                    if bundle {
                        let display = if name.is_empty() {
                            format!("{} config(s)", entries.len())
                        } else {
                            name.clone()
                        };
                        let payload = entries
                            .into_iter()
                            .map(|item| item.payload)
                            .collect::<Vec<_>>()
                            .join("\n");
                        entries = vec![Item {
                            kind: Kind::Config,
                            name: display,
                            protocol: "BUNDLE".into(),
                            payload,
                        }];
                    }
                    let multiple = entries.len() > 1;
                    entries
                        .into_iter()
                        .map(|item| {
                            let effective = if name.is_empty() {
                                item.name.clone()
                            } else if multiple {
                                format!("{name} · {}", item.name)
                            } else {
                                name.clone()
                            };
                            let link = commands::seal_create(
                                item.kind.command().into(),
                                item.payload,
                                Some(effective),
                                Some(provider.clone()),
                                (!user.is_empty()).then(|| user.clone()),
                                (!creator.is_empty()).then(|| creator.clone()),
                            )?;
                            Ok(Output {
                                name: item.name,
                                protocol: item.protocol,
                                link,
                            })
                        })
                        .collect::<Result<Vec<_>, String>>()
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match result {
                    Ok(output) => {
                        view.output = output
                            .into_iter()
                            .map(|out| OutputField {
                                name: out.name,
                                protocol: out.protocol,
                                link: cx.new(|cx| {
                                    TextInput::new("".into(), out.link.into(), view.p, cx)
                                        .read_only_multiline(true)
                                }),
                                copy: cx.focus_handle(),
                            })
                            .collect();
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn decode(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.clear_decoded(cx);
        self.error = None;
        let code = self.inputs[5].read(cx).value().to_owned();
        let password = self.inputs[6].read(cx).value().to_owned();
        let client = self.client.clone();
        let mask_generation = self.mask_generation;
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |_| commands::seal_inspect(code, password))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                if view.mask_generation != mask_generation {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(mut value) => {
                        let payload = value
                            .as_object_mut()
                            .and_then(|object| object.remove("payload"))
                            .unwrap_or_default();
                        view.decoded_input.update(cx, |field, cx| {
                            field.set_value(payload.as_str().unwrap_or_default().into(), cx);
                        });
                        view.decoded = Some(value);
                    }
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn action(
        &self,
        index: usize,
        id: &'static str,
        label: &str,
        style: Button,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let target = cx.weak_entity();
        let disabled = disabled || self.busy;
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                &self.focus[index],
                selected,
                disabled,
            ),
            disabled,
            move |window, cx| {
                let _ = target.update(cx, |view, cx| handler(view, window, cx));
            },
        )
    }
    fn entry(&self, index: usize) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(self.l.text(FIELDS[index]))
            .child(self.inputs[index].clone())
    }
    fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(text));
        self.copied = true;
        cx.notify();
    }
}

impl Render for ProtectedLinks {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        let l = self.l;
        let mut focus = self.focus[..3].to_vec();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Protected link (kadooberry://)")),
                    )
                    .child(self.action(
                        0,
                        "protected-close",
                        "Close",
                        Button::Plain,
                        false,
                        false,
                        cx,
                        |_, _, cx| cx.emit(Close),
                    )),
            )
            .child(l.text(
                "Encrypt configs or subscriptions offline so they cannot be viewed or shared.",
            ))
            .child(
                design::tabs(p, l)
                    .child(self.action(
                        1,
                        "protected-create-tab",
                        "Create",
                        Button::Tab,
                        !self.inspect,
                        false,
                        cx,
                        |view, _, cx| view.switch(false, cx),
                    ))
                    .child(self.action(
                        2,
                        "protected-inspect-tab",
                        "Decrypt / Inspect",
                        Button::Tab,
                        self.inspect,
                        false,
                        cx,
                        |view, _, cx| view.switch(true, cx),
                    )),
            );
        if self.inspect {
            focus.extend([
                self.inputs[5].focus_handle(cx),
                self.inputs[6].focus_handle(cx),
                self.focus[7].clone(),
            ]);
            body = body
                .child(self.entry(5))
                .child(self.entry(6))
                .child(self.action(
                    7,
                    "inspect-link",
                    "Decrypt offline",
                    Button::Primary,
                    false,
                    false,
                    cx,
                    |view, _, cx| view.decode(cx),
                ));
            if let Some(value) = &self.decoded {
                let meta = ["kind", "provider", "name"].map(|key| {
                    value[key]
                        .as_str()
                        .filter(|value| !value.is_empty())
                        .unwrap_or("—")
                });
                focus.extend([self.decoded_input.focus_handle(cx), self.focus[8].clone()]);
                body = body
                    .child(meta.join(" · "))
                    .child(self.decoded_input.clone())
                    .child(self.action(
                        8,
                        "copy-inspected",
                        "Copy",
                        Button::Secondary,
                        false,
                        false,
                        cx,
                        |view, _, cx| {
                            if view.decoded.is_some() {
                                let payload = view.decoded_input.read(cx).value().to_owned();
                                view.copy(payload, cx);
                            }
                        },
                    ));
            }
        } else {
            let (config, subs) = self.counts;
            let can_bundle = config > 1 && subs == 0;
            let mut tabs = design::tabs(p, l).flex_wrap();
            for (i, key, kind, label) in [
                (3, "auto", Kind::Auto, "Auto-detect"),
                (4, "config", Kind::Config, "Config(s)"),
                (5, "subscription", Kind::Subscription, "Subscription(s)"),
            ] {
                focus.push(self.focus[i].clone());
                tabs = tabs.child(self.action(
                    i,
                    key,
                    label,
                    Button::Tab,
                    self.kind == kind,
                    false,
                    cx,
                    move |view, _, cx| {
                        view.kind = kind;
                        view.count_items(cx);
                    },
                ));
            }
            focus.extend(
                [1, 2, 0]
                    .into_iter()
                    .map(|i| self.inputs[i].focus_handle(cx)),
            );
            body = body
                .child(l.text("Type"))
                .child(tabs)
                .child(self.entry(1))
                .child(self.entry(2))
                .child(self.entry(0));
            if config + subs > 0 {
                body = body.child(div().text_color(rgb(p.muted)).child(format!(
                    "{} · {config} {} · {subs} {}",
                    l.text("Detected"),
                    l.text("config(s)"),
                    l.text("subscription(s)")
                )));
            }
            if can_bundle {
                focus.push(self.focus[6].clone());
                let target = cx.weak_entity();
                body = body.child(
                    l.row()
                        .child(l.text("Bundle all configs into one link"))
                        .child(design::activate(
                            design::toggle(p, l, self.bundle, &self.focus[6]),
                            self.busy,
                            move |_, cx| {
                                let _ = target.update(cx, |view, cx| {
                                    view.bundle = !view.bundle;
                                    cx.notify();
                                });
                            },
                        )),
                );
            }
            focus.extend([
                self.inputs[3].focus_handle(cx),
                self.inputs[4].focus_handle(cx),
                self.focus[9].clone(),
            ]);
            body = body
                .child(self.entry(3))
                .child(self.entry(4))
                .child(self.action(
                    9,
                    "generate-protected",
                    "Generate kadooberry:// link(s)",
                    Button::Primary,
                    false,
                    config + subs == 0,
                    cx,
                    |view, _, cx| {
                        let entries = items(view.inputs[0].read(cx).value(), view.kind);
                        view.create(entries, cx);
                    },
                ));
            if self.output.len() > 1 {
                focus.extend([self.focus[10].clone(), self.focus[11].clone()]);
                body = body.child(
                    l.row()
                        .flex_wrap()
                        .child(self.action(
                            10,
                            "copy-protected-all",
                            "Copy all links",
                            Button::Secondary,
                            false,
                            false,
                            cx,
                            |view, _, cx| {
                                let text = view
                                    .output
                                    .iter()
                                    .map(|out| out.link.read(cx).value())
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                view.copy(text, cx);
                            },
                        ))
                        .child(self.action(
                            11,
                            "copy-protected-mapped",
                            "Copy mapped list",
                            Button::Plain,
                            false,
                            false,
                            cx,
                            |view, _, cx| {
                                let text = view
                                    .output
                                    .iter()
                                    .enumerate()
                                    .map(|(i, out)| {
                                        format!(
                                            "#{} {} ({})\n{}",
                                            i + 1,
                                            out.name,
                                            out.protocol,
                                            out.link.read(cx).value()
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n\n");
                                view.copy(text, cx);
                            },
                        )),
                );
            }
            for (i, out) in self.output.iter().enumerate() {
                let target = cx.weak_entity();
                let focus_handle = &out.copy;
                focus.extend([focus_handle.clone(), out.link.focus_handle(cx)]);
                let copy = design::activate(
                    design::button(
                        "copy-protected",
                        l.text("Copy"),
                        p,
                        Button::Secondary,
                        focus_handle,
                        false,
                        false,
                    ),
                    false,
                    move |_, cx| {
                        let _ = target.update(cx, |view, cx| {
                            if let Some(out) = view.output.get(i) {
                                let link = out.link.read(cx).value().to_owned();
                                view.copy(link, cx);
                            }
                        });
                    },
                );
                body = body.child(
                    div().id(("protected-output", i)).child(
                        design::card(p)
                            .gap(px(6.))
                            .child(
                                l.row()
                                    .justify_between()
                                    .child(format!("#{} · {} · {}", i + 1, out.name, out.protocol))
                                    .child(copy),
                            )
                            .child(out.link.clone()),
                    ),
                );
            }
        }
        if self.busy {
            body = body.child(l.text("Working…"));
        }
        if self.copied {
            body = body.child(l.text("Copied"));
        }
        if let Some(error) = &self.error {
            body = body.child(div().text_color(rgb(p.danger)).child(l.text(error)));
        }
        design::sheet(p, l, body).on_key_down(cx.listener(
            move |view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" if !view.busy => cx.emit(Close),
                    "tab" => {
                        let index = focus.iter().position(|handle| handle.is_focused(window));
                        let next = if event.keystroke.modifiers.shift {
                            index.map_or(focus.len() - 1, |i| (i + focus.len() - 1) % focus.len())
                        } else {
                            index.map_or(0, |i| (i + 1) % focus.len())
                        };
                        focus[next].focus(window, cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, items};
    #[test]
    fn protected_preview_keeps_full_json_and_detects_credential_urls() {
        let input = "{\n  \"protocol\": \"socks\"\n}";
        assert_eq!(items(input, Kind::Auto)[0].payload, input);
        let entries = items(
            "https://example.test/sub\nhttp://u:p@example.test:3128",
            Kind::Auto,
        );
        assert!(entries[0].kind == Kind::Subscription);
        assert!(entries[1].kind == Kind::Config);
    }
}
