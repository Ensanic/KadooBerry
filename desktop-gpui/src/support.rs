//! Backup, local-control and diagnostics dialogs backed by the shared desktop session.
use crate::design::{self, Button, Locale, Palette, input::TextInput};
use gpui::{prelude::*, *};
use kadooberry::{Client, Request, commands};
use serde_json::Value;
use std::{io::Read, path::PathBuf};

#[derive(Clone, Copy)]
pub enum Kind {
    Save,
    Restore,
    Local,
    Diagnostics,
}
pub enum Outcome {
    Close,
    Restored,
    Saved,
    Copied,
}

pub struct Support {
    client: Client,
    kind: Kind,
    l: Locale,
    p: Palette,
    fields: [Entity<TextInput>; 2],
    focus: [FocusHandle; 5],
    path: Option<PathBuf>,
    local: Value,
    report: Option<String>,
    busy: bool,
    error: Option<String>,
    copied: bool,
}
impl EventEmitter<Outcome> for Support {}

impl Support {
    pub fn new(
        client: Client,
        kind: Kind,
        l: Locale,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields = ["Password", "Confirm password"]
            .map(|hint| cx.new(|cx| TextInput::new(l.text(hint), "".into(), p, cx).secret()));
        let focus: [FocusHandle; 5] = std::array::from_fn(|_| cx.focus_handle());
        let mut support = Self {
            client,
            kind,
            l,
            p,
            fields,
            focus,
            path: None,
            local: Value::Null,
            report: None,
            busy: false,
            error: None,
            copied: false,
        };
        match kind {
            Kind::Local => {
                support.focus[0].focus(window, cx);
                support.local("status", cx);
            }
            Kind::Diagnostics => {
                support.focus[0].focus(window, cx);
                support.load_report(cx);
            }
            Kind::Save | Kind::Restore => support.fields[0].focus_handle(cx).focus(window, cx),
        }
        support
    }

    pub fn remask(&mut self, cx: &mut Context<Self>) {
        if matches!(self.kind, Kind::Local) {
            self.local["pair"] = Value::Null;
            self.copied = false;
            cx.notify();
        }
    }

    fn load_report(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(Client::diagnostics_summary).await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(report) => view.report = Some(report),
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn local(&mut self, action: &'static str, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.copied = false;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| commands::local_control(action.into(), client))
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match result {
                    Ok(result) => view.local = result,
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn pick(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.l.text("Backup file")),
        });
        cx.spawn(async move |view, cx| {
            let result = answer.await;
            let _ = view.update(cx, |view, cx| {
                match result {
                    Ok(Ok(Some(paths))) => view.path = paths.into_iter().next(),
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => view.error = Some(error.to_string()),
                    Err(error) => view.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn backup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let restore = matches!(self.kind, Kind::Restore);
        let password = self.fields[0].read(cx).value().to_owned();
        let error = if password.encode_utf16().count() < 4 {
            Some("Enter at least 4 characters.")
        } else if !restore && self.fields[1].read(cx).value() != password {
            Some("Passwords don’t match.")
        } else if restore && self.path.is_none() {
            Some("Select an encrypted backup.")
        } else {
            None
        };
        self.error = error.map(str::to_owned);
        if error.is_some() {
            cx.notify();
            return;
        }
        self.busy = true;
        let confirm = restore.then(|| {
            let message = self.l.text("Replace current data with this backup?");
            let choices = [
                PromptButton::cancel(self.l.text("Cancel")),
                PromptButton::Other(self.l.text("Replace")),
            ];
            window.prompt(PromptLevel::Warning, &message, None, &choices, cx)
        });
        let client = self.client.clone();
        let path = self.path.clone();
        cx.spawn(async move |view, cx| {
            if let Some(confirm) = confirm {
                if confirm.await != Ok(1) {
                    let _ = view.update(cx, |view, cx| {
                        view.busy = false;
                        cx.notify();
                    });
                    return;
                }
            }
            if view.update(cx, |_, _| ()).is_err() {
                return;
            }
            let result = client
                .run(move |client| {
                    if restore {
                        let path = path.ok_or("Select an encrypted backup.")?;
                        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
                        let mut data = String::new();
                        file.take(64 * 1024 * 1024 + 1)
                            .read_to_string(&mut data)
                            .map_err(|error| error.to_string())?;
                        if data.len() > 64 * 1024 * 1024 {
                            return Err("Backup file is too large.".into());
                        }
                        commands::dispatch(Request::ImportBackup { password, data }, client)?;
                        Ok(true)
                    } else {
                        commands::save_backup(password, client)
                    }
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match result {
                    Ok(true) => cx.emit(if restore {
                        Outcome::Restored
                    } else {
                        Outcome::Saved
                    }),
                    Ok(false) => {}
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn button(
        &self,
        i: usize,
        label: &str,
        style: Button,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let target = cx.weak_entity();
        let ids = [
            "support-close",
            "support-main",
            "support-file",
            "support-copy",
            "support-stop",
        ];
        design::activate(
            design::button(
                ids[i],
                self.l.text(label),
                self.p,
                style,
                &self.focus[i],
                false,
                self.busy,
            ),
            self.busy,
            move |window, cx| {
                let _ = target.update(cx, |view, cx| action(view, window, cx));
            },
        )
    }
}

impl Render for Support {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let (title, description) = match self.kind {
            Kind::Save => (
                "Save encrypted backup",
                "Keep the password safe. You’ll need it to open the file on either device.",
            ),
            Kind::Restore => (
                "Restore backup",
                "Restoring replaces servers, subscriptions, profiles, budgets and network settings.",
            ),
            Kind::Diagnostics => (
                "Data & diagnostics",
                "Server settings and activity stay on this device. Updates contact GitHub. Public IP checks use Cloudflare or Amazon. Subscriptions and tests contact their configured endpoints.",
            ),
            Kind::Local => (
                "Browser & local control",
                "Allows connection controls on this computer for up to eight hours. Privacy mode pauses access. Keep the pairing code private.",
            ),
        };
        let mut handles = vec![self.focus[0].clone()];
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text(title)),
                    )
                    .child(self.button(0, "Close", Button::Plain, cx, |_, _, cx| {
                        cx.emit(Outcome::Close)
                    })),
            )
            .child(l.text(description));
        if matches!(self.kind, Kind::Local) {
            if let Some(port) = self.local["port"].as_u64() {
                body = body.child(format!("127.0.0.1:{port}"));
                if let Some(pair) = self.local["pair"].as_str().map(str::to_owned) {
                    handles.push(self.focus[3].clone());
                    body = body.child(
                        l.row()
                            .justify_between()
                            .child(l.text("Pairing code"))
                            .child("••••••••")
                            .child(self.button(
                                3,
                                if self.copied {
                                    "Copied"
                                } else {
                                    "Copy pairing code"
                                },
                                Button::Secondary,
                                cx,
                                move |view, _, cx| {
                                    cx.write_clipboard(
                                        ClipboardKind::Standard,
                                        ClipboardItem::new_string(pair.clone()),
                                    );
                                    view.copied = true;
                                    cx.notify();
                                },
                            )),
                    );
                }
                handles.extend([self.focus[1].clone(), self.focus[4].clone()]);
                body = body.child(
                    l.row()
                        .flex_wrap()
                        .child(self.button(
                            1,
                            "Replace pairing code",
                            Button::Secondary,
                            cx,
                            |view, _, cx| view.local("start", cx),
                        ))
                        .child(self.button(4, "Stop", Button::Danger, cx, |view, _, cx| {
                            view.local("stop", cx)
                        })),
                );
            } else {
                handles.push(self.focus[1].clone());
                body = body.child(self.button(
                    1,
                    "Start local control",
                    Button::Primary,
                    cx,
                    |view, _, cx| view.local("start", cx),
                ));
            }
        } else if matches!(self.kind, Kind::Diagnostics) {
            body = body.child(
                div().whitespace_normal().text_color(rgb(p.muted)).child(
                    l.text("This report excludes addresses, server names, credentials and logs. It is copied locally."),
                ),
            );
            if let Some(report) = &self.report {
                handles.push(self.focus[1].clone());
                body = body
                    .child(
                        design::card(p)
                            .p(px(12.))
                            .text_align(TextAlign::Left)
                            .children(report.lines().map(|line| div().child(line.to_owned()))),
                    )
                    .child(self.button(
                        1,
                        "Copy diagnostics",
                        Button::Primary,
                        cx,
                        |view, _, cx| {
                            if let Some(report) = &view.report {
                                cx.write_clipboard(
                                    ClipboardKind::Standard,
                                    ClipboardItem::new_string(report.clone()),
                                );
                                cx.emit(Outcome::Copied);
                            }
                        },
                    ));
            } else if self.error.is_none() {
                body = body.child(l.text("Loading…"));
            }
        } else {
            let restore = matches!(self.kind, Kind::Restore);
            handles.push(self.fields[0].focus_handle(cx));
            body = body.child(self.fields[0].clone());
            if restore {
                handles.push(self.focus[2].clone());
                body = body
                    .child(
                        self.button(2, "Backup file", Button::Secondary, cx, |view, _, cx| {
                            view.pick(cx)
                        }),
                    )
                    .children(
                        self.path
                            .as_ref()
                            .and_then(|path| path.file_name())
                            .map(|name| name.to_string_lossy().into_owned()),
                    );
            } else {
                handles.push(self.fields[1].focus_handle(cx));
                body = body.child(self.fields[1].clone());
            }
            handles.push(self.focus[1].clone());
            body = body.child(self.button(
                1,
                if restore {
                    "Restore and replace"
                } else {
                    "Choose save location"
                },
                Button::Primary,
                cx,
                Self::backup,
            ));
        }
        body = body.children(
            self.error
                .as_ref()
                .map(|error| div().text_color(rgb(p.danger)).child(l.text(error))),
        );
        design::sheet(p, l, body).on_key_down(cx.listener(
            move |view, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if key == "escape" && !view.busy {
                    cx.emit(Outcome::Close);
                } else if key == "tab" {
                    let index = handles
                        .iter()
                        .position(|handle| handle.is_focused(window))
                        .unwrap_or(0);
                    let next = if event.keystroke.modifiers.shift {
                        (index + handles.len() - 1) % handles.len()
                    } else {
                        (index + 1) % handles.len()
                    };
                    handles[next].focus(window, cx);
                } else {
                    return;
                }
                cx.stop_propagation();
            },
        ))
    }
}
