//! Saved DNS and standalone/VPN resolver controls.
use std::collections::HashMap;

use gpui::{prelude::*, *};
use kadooberry::{Client, DnsServer, Request, commands};
use serde_json::Value;

use crate::design::{self, Button, Locale, Palette, input::TextInput};

#[derive(Default)]
struct Model {
    rows: Vec<DnsServer>,
    active: Option<String>,
    vpn: bool,
    connected: bool,
    address: String,
    blocked: HashMap<String, String>,
}

impl Model {
    fn read(value: &Value) -> Result<Self, String> {
        let prefs = &value["preferences"];
        let dns = &value["dns"];
        Ok(Self {
            rows: serde_json::from_value(prefs["dnsServers"].clone())
                .map_err(|error| error.to_string())?,
            active: dns["active"].as_str().map(str::to_owned),
            vpn: dns["vpn"].as_bool().unwrap_or(false),
            connected: value["status"]["phase"] == "Connected",
            address: prefs["dns"].as_str().unwrap_or_default().to_owned(),
            blocked: serde_json::from_value(dns["blocked"].clone())
                .map_err(|error| error.to_string())?,
        })
    }

    fn active(&self, server: &DnsServer) -> bool {
        self.active.as_deref() == Some(&server.id)
    }

    fn inside(&self, server: &DnsServer) -> bool {
        self.vpn && self.address == server.address
    }
}

enum Dialog {
    Editor {
        id: String,
        fields: [Entity<TextInput>; 3],
    },
    Delete(DnsServer),
    Conflict {
        server: DnsServer,
        reason: String,
    },
}

pub struct Resolver {
    client: Client,
    locale: Locale,
    palette: Palette,
    model: Model,
    row_focus: HashMap<String, [FocusHandle; 3]>,
    focus: [FocusHandle; 4],
    restore_focus: Option<FocusHandle>,
    dialog: Option<Dialog>,
    busy: bool,
    error: Option<String>,
    refresh_pending: bool,
}

impl Resolver {
    pub fn new(client: Client, locale: Locale, palette: Palette, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            client,
            locale,
            palette,
            model: Model::default(),
            row_focus: HashMap::new(),
            focus: std::array::from_fn(|_| cx.focus_handle()),
            restore_focus: None,
            dialog: None,
            busy: false,
            error: None,
            refresh_pending: false,
        };
        view.refresh(cx);
        view
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            self.refresh_pending = true;
            return;
        }
        self.execute(Request::Load, false, cx);
    }

    pub fn appearance(&mut self, palette: Palette, locale: Locale, cx: &mut Context<Self>) {
        self.palette = palette;
        self.locale = locale;
        if let Some(Dialog::Editor { fields, .. }) = &self.dialog {
            for (field, placeholder) in fields.iter().zip(["Name", "1.1.1.1", "1.0.0.1"]) {
                field.update(cx, |field, cx| {
                    field.appearance(palette, locale.text(placeholder));
                    cx.notify();
                });
            }
        }
        cx.notify();
    }

    fn execute(&mut self, request: Request, close: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| commands::dispatch(request, client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match result.and_then(|value| Model::read(&value).map(|model| (model, value))) {
                    Ok((model, value)) => {
                        view.row_focus
                            .retain(|id, _| model.rows.iter().any(|server| &server.id == id));
                        for server in &model.rows {
                            view.row_focus
                                .entry(server.id.clone())
                                .or_insert_with(|| std::array::from_fn(|_| cx.focus_handle()));
                        }
                        view.model = model;
                        let conflict = &value["dnsConflict"];
                        if let Some(server) = view
                            .model
                            .rows
                            .iter()
                            .find(|server| conflict["id"].as_str() == Some(&server.id))
                        {
                            view.dialog = Some(Dialog::Conflict {
                                server: server.clone(),
                                reason: conflict["reason"].as_str().unwrap_or_default().to_owned(),
                            });
                        } else if close {
                            view.dialog = None;
                        }
                    }
                    Err(error) => view.error = Some(error),
                }
                if std::mem::take(&mut view.refresh_pending) && view.error.is_none() {
                    view.refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn editor(
        &mut self,
        server: Option<&DnsServer>,
        from: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = self.palette;
        let l = self.locale;
        let current = server.map_or(["", "", ""], |s| [&s.name, &s.address, &s.secondary]);
        let fields = std::array::from_fn(|i| {
            cx.new(|cx| {
                TextInput::new(
                    l.text(["Name", "1.1.1.1", "1.0.0.1"][i]),
                    current[i].to_owned().into(),
                    p,
                    cx,
                )
            })
        });
        window.focus(&fields[0].read(cx).focus_handle(cx), cx);
        self.dialog = Some(Dialog::Editor {
            id: server.map(|s| s.id.clone()).unwrap_or_default(),
            fields,
        });
        self.restore_focus = Some(from);
        self.error = None;
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.dialog = None;
        self.error = None;
        if let Some(focus) = self.restore_focus.take() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn button(
        &self,
        id: &'static str,
        label: &str,
        variant: Button,
        focus: &FocusHandle,
        disabled: bool,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let weak = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.locale.text(label),
                self.palette,
                variant,
                focus,
                false,
                disabled,
            ),
            disabled,
            move |window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    handler(view, window, cx);
                    cx.notify();
                });
            },
        )
    }

    fn row(&self, server: &DnsServer, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let l = self.locale;
        let standalone = self.model.active(server);
        let inside = self.model.inside(server);
        let on = standalone || inside;
        let reason = self.model.blocked.get(&server.id);
        let [connect_focus, edit_focus, delete_focus] = &self.row_focus[&server.id];
        let id = server.id.clone();
        let edit = server.clone();
        let delete = server.clone();
        let addresses = if server.secondary.is_empty() {
            server.address.clone()
        } else {
            format!("{} · {}", server.address, server.secondary)
        };
        let badge = div()
            .size(px(38.))
            .rounded(px(10.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .bg(rgb(if on { p.primary } else { p.tonal }))
            .child(design::icon(
                if on { "check" } else { "globe" },
                l,
                19.,
                if on { p.on_primary } else { p.primary },
            ));
        let mode = div()
            .id("resolver-mode")
            .flex_none()
            .px(px(9.))
            .py(px(4.))
            .rounded_full()
            .bg(rgb(p.track))
            .text_color(rgb(p.muted))
            .text_size(gpui::rems((12.) / 16.))
            .child(l.text(if reason.is_some() {
                "Without VPN only"
            } else {
                "VPN or on its own"
            }));
        let mode = if let Some(reason) = reason {
            let label = l.text(reason);
            mode.tooltip(move |_, cx| cx.new(|_| design::Tooltip(label.clone(), p, l)).into())
        } else {
            mode
        };
        let edit_handle = edit_focus.clone();
        let delete_handle = delete_focus.clone();
        let connect_handle = connect_focus.clone();
        l.row()
            .id(SharedString::new(&server.id))
            .min_h(px(62.))
            .p(px(10.))
            .rounded(px(12.))
            .bg(rgb(if on { p.tonal } else { p.surface }))
            .border_1()
            .border_color(rgb(if on { p.primary } else { p.line }))
            .child(badge)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(server.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(gpui::rems((13.) / 16.))
                            .text_color(rgb(p.muted))
                            .child(addresses),
                    ),
            )
            .child(mode)
            .child(self.button(
                "dns-connect",
                if standalone {
                    "Disconnect"
                } else if inside {
                    "In use"
                } else {
                    "Connect"
                },
                if on {
                    Button::Secondary
                } else {
                    Button::Primary
                },
                connect_focus,
                self.busy || inside,
                cx,
                move |view, _, cx| {
                    view.restore_focus = Some(connect_handle.clone());
                    view.execute(
                        if standalone {
                            Request::DisconnectDns
                        } else {
                            Request::ConnectDns {
                                id: id.clone(),
                                leave_vpn: false,
                            }
                        },
                        false,
                        cx,
                    );
                },
            ))
            .child(
                self.button(
                    "dns-edit",
                    "",
                    Button::Plain,
                    edit_focus,
                    self.busy || on,
                    cx,
                    move |view, window, cx| {
                        view.editor(Some(&edit), edit_handle.clone(), window, cx);
                    },
                )
                .w(px(38.))
                .px(px(0.))
                .child(design::icon("more", l, 19., p.muted)),
            )
            .child(
                self.button(
                    "dns-delete",
                    "",
                    Button::Plain,
                    delete_focus,
                    self.busy || on,
                    cx,
                    move |view, window, cx| {
                        view.restore_focus = Some(delete_handle.clone());
                        view.dialog = Some(Dialog::Delete(delete.clone()));
                        window.focus(&view.focus[2], cx);
                    },
                )
                .w(px(38.))
                .px(px(0.))
                .child(design::icon("trash", l, 19., p.danger)),
            )
    }
}

impl Render for Resolver {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let l = self.locale;
        let current = self
            .model
            .rows
            .iter()
            .find(|server| self.model.active(server) || self.model.inside(server));
        let name = current
            .map(|s| s.name.as_str())
            .unwrap_or(if self.model.vpn {
                &self.model.address
            } else {
                "DNS"
            });
        let active = self.model.active.is_some();
        let title = if active {
            format!("{name} is on")
        } else if self.model.vpn {
            format!("{name} inside the VPN")
        } else {
            "DNS is off".into()
        };
        let details = if active {
            if self.model.connected {
                "Works on its own, next to the local proxy."
            } else {
                "Works on its own, without the VPN."
            }
        } else if self.model.vpn {
            "Your VPN is on. A DNS you choose is tested through your VPN server first."
        } else {
            "The VPN is off, so a DNS you connect works on its own."
        };
        let header = l
            .row()
            .justify_between()
            .child(
                div()
                    .flex_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(l.text(&title)),
                    )
                    .child(div().text_color(rgb(p.muted)).child(l.text(details))),
            )
            .when(active, |row| {
                row.child(self.button(
                    "dns-stop",
                    "Disconnect DNS",
                    Button::Secondary,
                    &self.focus[1],
                    self.busy,
                    cx,
                    |view, _, cx| view.execute(Request::DisconnectDns, false, cx),
                ))
            });
        let root = div().relative().size_full().child(div().id("dns-scroll").size_full().overflow_y_scroll()
            .child(l.body(div()).w(relative(0.95)).max_w(px(980.)).mx_auto().px(px(12.)).pt(px(24.)).pb(px(40.))
                .flex().flex_col().gap(px(12.)).child(l.title("DNS",26.))
                        .children(crate::guide::banner(cx))
                .child(design::card(p).child(header))
                .child(l.row().justify_between().child(l.title("Saved DNS servers",15.))
                    .child(self.button("dns-add","Add DNS",Button::Secondary,&self.focus[0],self.busy,cx,|view,window,cx|
                        view.editor(None,view.focus[0].clone(),window,cx)).child(design::icon("plus",l,17.,p.primary))))
                .children(self.error.as_ref().filter(|_| self.dialog.is_none()).map(|error| div().text_color(rgb(p.danger)).child(l.text(error))))
                .when(self.busy, |view| view.child(l.text("Loading…")))
                .when(self.model.rows.is_empty() && !self.busy, |view| view.child(design::card(p).child(l.text("No saved DNS servers yet"))))
                .children(self.model.rows.iter().map(|server| self.row(server,cx)))
                .child(div().text_size(gpui::rems((13.) / 16.)).text_color(rgb(p.muted)).child(l.text("On its own, a DNS changes only name lookups. Your IP address stays the same and traffic is not encrypted. It stops when KadooBerry closes.")))));
        let Some(dialog) = &self.dialog else {
            return root;
        };
        // Conflict results arrive asynchronously. Transfer focus on the next frame,
        // after the confirmation controls have entered the focus tree.
        if matches!(dialog, Dialog::Conflict { .. })
            && !self.focus[2].is_focused(window)
            && !self.focus[3].is_focused(window)
        {
            let focus = self.focus[2].clone();
            window.on_next_frame(move |window, cx| window.focus(&focus, cx));
        }
        let mut fields_focus = Vec::new();
        let (heading, description, submit, request) = match dialog {
            Dialog::Editor { id, fields } => {
                fields_focus.extend(fields.iter().map(|field| field.read(cx).focus_handle(cx)));
                let stack = div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        l.text("Enter IPv4 or IPv6 addresses. The secondary server is optional."),
                    )
                    .children(
                        ["Name", "Primary server", "Secondary server"]
                            .into_iter()
                            .zip(fields)
                            .map(|(label, field)| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(l.text(label))
                                    .child(field.clone())
                            }),
                    );
                (
                    if id.is_empty() { "Add DNS" } else { "Edit DNS" },
                    stack,
                    "Save DNS",
                    None,
                )
            }
            Dialog::Delete(server) => (
                "Delete",
                div().child(format!("{} {}?", l.text("Delete"), server.name)),
                "Delete",
                Some(Request::DeleteDns {
                    id: server.id.clone(),
                }),
            ),
            Dialog::Conflict { server, reason } => (
                "Disconnect VPN and use DNS",
                div()
                    .child(format!("{} · {}", server.name, l.text(reason)))
                    .child(l.text("Disconnect the VPN and use this DNS on its own?")),
                "Disconnect VPN and use DNS",
                Some(Request::ConnectDns {
                    id: server.id.clone(),
                    leave_vpn: true,
                }),
            ),
        };
        fields_focus.extend([self.focus[2].clone(), self.focus[3].clone()]);
        let weak = cx.weak_entity();
        let dangerous = matches!(dialog, Dialog::Delete(_));
        root.child(design::sheet(
            p,
            l,
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(l.title(heading, 20.))
                .child(description)
                .children(
                    self.error
                        .as_ref()
                        .map(|error| div().text_color(rgb(p.danger)).child(l.text(error))),
                )
                .child(
                    l.row()
                        .justify_end()
                        .mt(px(12.))
                        .child(self.button(
                            "dns-cancel",
                            "Cancel",
                            Button::Secondary,
                            &self.focus[2],
                            self.busy,
                            cx,
                            Self::dismiss,
                        ))
                        .child(self.button(
                            "dns-save",
                            submit,
                            if dangerous {
                                Button::Danger
                            } else {
                                Button::Primary
                            },
                            &self.focus[3],
                            self.busy,
                            cx,
                            move |view, _, cx| {
                                let request = match (&view.dialog, &request) {
                                    (Some(Dialog::Editor { id, fields }), _) => Request::SaveDns {
                                        dns: DnsServer {
                                            id: id.clone(),
                                            name: fields[0].read(cx).value().to_owned(),
                                            address: fields[1].read(cx).value().to_owned(),
                                            secondary: fields[2].read(cx).value().to_owned(),
                                        },
                                    },
                                    (_, Some(Request::DeleteDns { id })) => {
                                        Request::DeleteDns { id: id.clone() }
                                    }
                                    (_, Some(Request::ConnectDns { id, .. })) => {
                                        Request::ConnectDns {
                                            id: id.clone(),
                                            leave_vpn: true,
                                        }
                                    }
                                    _ => return,
                                };
                                view.execute(request, true, cx);
                            },
                        )),
                )
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            let _ = weak.update(cx, |view, cx| view.dismiss(window, cx));
                            cx.stop_propagation();
                        }
                        "tab" => {
                            let len = fields_focus.len();
                            let current = fields_focus
                                .iter()
                                .position(|focus| focus.is_focused(window))
                                .unwrap_or(len - 1);
                            let offset = if event.keystroke.modifiers.shift {
                                len - 1
                            } else {
                                1
                            };
                            window.focus(&fields_focus[(current + offset) % len], cx);
                            cx.stop_propagation();
                        }
                        _ => {}
                    }
                }),
        ))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn global_resolver_and_tunnel_selection_are_distinct() {
        let value = serde_json::json!({
            "preferences": {"dns":"8.8.8.8","dnsServers":[{"id":"google","name":"Google","address":"8.8.8.8"}]},
            "dns": {"active":null,"vpn":true,"blocked":{}}, "status":{"phase":"Connected"}
        });
        let model = super::Model::read(&value).unwrap();
        assert!(model.inside(&model.rows[0]));
        assert!(!model.active(&model.rows[0]));
    }
}
