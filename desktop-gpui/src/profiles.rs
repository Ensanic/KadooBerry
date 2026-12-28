//! Native picker and editor for the backend's connection profiles.
use crate::design::{self, Button, Locale, Palette, input::TextInput};
use gpui::{prelude::*, *};
use kadooberry::{Client, Request, commands};
use serde_json::Value;
use std::collections::HashMap;

pub enum ProfileEvent {
    Close,
    Applied,
}
pub struct Profiles {
    client: Client,
    l: Locale,
    p: Palette,
    name: Entity<TextInput>,
    focus: HashMap<String, FocusHandle>,
    list: Value,
    busy: bool,
    error: Option<String>,
}
impl EventEmitter<ProfileEvent> for Profiles {}

impl Profiles {
    pub fn new(
        client: Client,
        l: Locale,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| TextInput::new(l.text("Save current setup as"), "".into(), p, cx));
        name.focus_handle(cx).focus(window, cx);
        let mut view = Self {
            client,
            l,
            p,
            name,
            focus: HashMap::new(),
            list: Value::Null,
            busy: false,
            error: None,
        };
        view.load(None, false, cx);
        view
    }
    fn load(&mut self, request: Option<Request>, apply: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| {
                    if let Some(request) = request {
                        commands::dispatch(request, client)?;
                    }
                    commands::list_profiles(client)
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match result {
                    Ok(list) => {
                        view.list = list;
                        if apply {
                            cx.emit(ProfileEvent::Applied);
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
    fn confirm(
        &mut self,
        request: Request,
        apply: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = self.l.text(if apply {
            "Applying a profile replaces your current network and routing settings."
        } else {
            "Delete profile?"
        });
        let answer = window.prompt(
            PromptLevel::Warning,
            &message,
            None,
            &[
                PromptButton::cancel(self.l.text("Cancel")),
                PromptButton::Other(self.l.text(if apply { "Apply profile" } else { "Delete" })),
            ],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if answer.await == Ok(1) {
                let _ = view.update(cx, |view, cx| view.load(Some(request), apply, cx));
            }
        })
        .detach();
    }
    fn button(
        &mut self,
        key: &str,
        id: &'static str,
        label: &str,
        style: Button,
        cx: &Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let focus = self
            .focus
            .entry(key.into())
            .or_insert_with(|| cx.focus_handle());
        let view = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                focus,
                false,
                self.busy,
            ),
            self.busy,
            move |window, cx| {
                let _ = view.update(cx, |view, cx| act(view, window, cx));
            },
        )
    }
}
impl Render for Profiles {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Connection profiles")),
                    )
                    .child(self.button(
                        "close",
                        "close",
                        "Close",
                        Button::Plain,
                        cx,
                        |_, _, cx| cx.emit(ProfileEvent::Close),
                    )),
            )
            .child(l.text("Applying a profile replaces your current network and routing settings."))
            .child(self.name.clone())
            .child(self.button(
                "save",
                "save",
                "Save profile",
                Button::Primary,
                cx,
                |view, _, cx| {
                    let name = view.name.read(cx).value().trim().to_owned();
                    if name.is_empty() {
                        view.error = Some("Name your profile first.".into());
                        cx.notify();
                        return;
                    }
                    view.load(
                        Some(Request::SaveProfile {
                            name,
                            profile_kind: "custom".into(),
                        }),
                        false,
                        cx,
                    );
                },
            ));
        let mut focus = vec![
            self.focus["close"].clone(),
            self.name.focus_handle(cx),
            self.focus["save"].clone(),
        ];
        for custom in [true, false] {
            let rows = self.list[if custom { "custom" } else { "presets" }]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for row in rows {
                let Some(id) = row["id"].as_str().map(str::to_owned) else {
                    continue;
                };
                let Some(name) = row["name"].as_str() else {
                    continue;
                };
                let description = format!(
                    "{} · {}",
                    l.text(if row["tun"] == true {
                        "TUN"
                    } else {
                        "Local proxy"
                    }),
                    row["dns"].as_str().unwrap_or_default()
                );
                let apply_id = id.clone();
                let apply_key = format!("apply:{id}");
                let mut line = l
                    .row()
                    .id(SharedString::from(id.clone()))
                    .child(
                        div()
                            .flex_1()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(l.text(name)))
                            .child(div().text_color(rgb(p.muted)).child(description)),
                    )
                    .child(self.button(
                        &apply_key,
                        "apply",
                        "Apply profile",
                        Button::Secondary,
                        cx,
                        move |view, window, cx| {
                            view.confirm(
                                Request::ApplyProfile {
                                    id: apply_id.clone(),
                                },
                                true,
                                window,
                                cx,
                            )
                        },
                    ));
                focus.push(self.focus[&apply_key].clone());
                if custom {
                    let delete_key = format!("delete:{id}");
                    line = line.child(self.button(
                        &delete_key,
                        "delete",
                        "Delete",
                        Button::Plain,
                        cx,
                        move |view, window, cx| {
                            view.confirm(
                                Request::DeleteProfile { id: id.clone() },
                                false,
                                window,
                                cx,
                            )
                        },
                    ));
                    focus.push(self.focus[&delete_key].clone());
                }
                panel = panel.child(line);
            }
        }
        if let Some(error) = &self.error {
            panel = panel.child(div().text_color(rgb(p.danger)).child(l.text(error)));
        }
        let target = cx.weak_entity();
        let busy = self.busy;
        design::sheet(p, l, panel).on_key_down(move |event: &KeyDownEvent, window, cx| {
            let key = event.keystroke.key.as_str();
            if key == "escape" && !busy {
                let _ = target.update(cx, |_, cx| cx.emit(ProfileEvent::Close));
            } else if key == "tab" && !busy {
                let here = focus
                    .iter()
                    .position(|handle| handle.is_focused(window))
                    .unwrap_or(0);
                let next = if event.keystroke.modifiers.shift {
                    (here + focus.len() - 1) % focus.len()
                } else {
                    (here + 1) % focus.len()
                };
                focus[next].focus(window, cx);
            } else {
                return;
            }
            cx.stop_propagation();
        })
    }
}
