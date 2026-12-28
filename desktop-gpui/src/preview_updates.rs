//! Settings sheet for authenticated GPUI draft updates.
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures::{FutureExt, select_biased};
use gpui::{prelude::*, *};
use kadooberry::{
    Client,
    preview::{self, Preview, StageProgress},
};
use tokio::sync::watch;

use crate::design::{self, Button, Locale, Palette};

const VERSION: &str = env!("CARGO_PKG_VERSION");
pub struct Close;

pub struct PreviewUpdates {
    client: Client,
    p: Palette,
    l: Locale,
    focus: [FocusHandle; 3],
    configured: bool,
    checking: bool,
    candidate: Option<Preview>,
    progress: Option<StageProgress>,
    path: Option<PathBuf>,
    status: Option<&'static str>,
    error: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl EventEmitter<Close> for PreviewUpdates {}

impl Drop for PreviewUpdates {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl PreviewUpdates {
    pub fn new(
        client: Client,
        p: Palette,
        l: Locale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus: [FocusHandle; 3] = std::array::from_fn(|_| cx.focus_handle());
        focus[0].focus(window, cx);
        Self {
            client,
            p,
            l,
            focus,
            configured: preview::configured(),
            checking: false,
            candidate: None,
            progress: None,
            path: None,
            status: None,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        if !self.configured || self.checking || self.progress.is_some() {
            return;
        }
        self.checking = true;
        self.candidate = None;
        self.path = None;
        self.status = None;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client.run(|client| preview::check(client, VERSION)).await;
            let _ = view.update(cx, |view, cx| {
                view.checking = false;
                match result {
                    Ok(Some(preview)) => view.candidate = Some(preview),
                    Ok(None) => view.status = Some("You’re up to date"),
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn stage(&mut self, cx: &mut Context<Self>) {
        let Some(candidate) = self.candidate.clone().filter(|_| self.progress.is_none()) else {
            return;
        };
        self.error = None;
        self.progress = Some(StageProgress::default());
        let client = self.client.clone();
        let cancel = self.cancel.clone();
        cx.spawn(async move |view, cx| {
            let (send, mut progress) = watch::channel(StageProgress::default());
            let result = client.run(move |client| {
                preview::stage(client, candidate, VERSION, &cancel, |progress| {
                    send.send_replace(progress);
                })
            }).fuse();
            futures::pin_mut!(result);
            let done = loop {
                select_biased! {
                    done = result => break done,
                    changed = progress.changed().fuse() => {
                        if changed.is_err() { break result.await; }
                        let update = *progress.borrow_and_update();
                        if view.update(cx, |view, cx| { view.progress = Some(update); cx.notify(); }).is_err() { return; }
                    }
                }
            };
            let _ = view.update(cx, |view, cx| {
                view.progress = None;
                match done {
                    Ok(path) => view.path = Some(path),
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn control(
        &self,
        id: &'static str,
        label: &str,
        index: usize,
        style: Button,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let target = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                &self.focus[index],
                false,
                disabled,
            ),
            disabled,
            move |_, cx| {
                let _ = target.update(cx, |view, cx| action(view, cx));
            },
        )
    }
}

impl Render for PreviewUpdates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        let l = self.l;
        let mut handles = vec![self.focus[0].clone()];
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Preview updates")),
                    )
                    .child(self.control(
                        "preview-close",
                        "Close",
                        0,
                        Button::Plain,
                        false,
                        cx,
                        |_, cx| cx.emit(Close),
                    )),
            )
            .child(l.row().child(l.text("Current version")).child(VERSION));
        let mut body = if self.configured {
            if !self.checking && self.progress.is_none() {
                handles.push(self.focus[1].clone());
            }
            body.child(self.control(
                "preview-check",
                if self.checking {
                    "Checking…"
                } else {
                    "Check for updates"
                },
                1,
                Button::Secondary,
                self.checking || self.progress.is_some(),
                cx,
                Self::check,
            ))
        } else {
            body.child(l.text("The authenticated GPUI draft feed is unavailable."))
        };
        if let Some(candidate) = &self.candidate {
            body = body
                .child(
                    l.row()
                        .child(l.text("Latest version"))
                        .child(candidate.version.clone()),
                )
                .when(!candidate.notes.is_empty(), |body| {
                    body.child(
                        div()
                            .id("preview-notes")
                            .max_h(px(150.))
                            .overflow_y_scroll()
                            .whitespace_normal()
                            .child(candidate.notes.clone()),
                    )
                });
            if self.path.is_none() && self.progress.is_none() {
                handles.push(self.focus[2].clone());
                body = body.child(self.control(
                    "preview-download",
                    "Download update",
                    2,
                    Button::Primary,
                    false,
                    cx,
                    Self::stage,
                ));
            }
        }
        if let Some(status) = self.status {
            body = body.child(l.text(status));
        }
        if let Some(progress) = self.progress {
            let detail = if progress.verifying {
                l.text("Verifying…").to_string()
            } else if let Some(length) = progress.length.filter(|length| *length > 0) {
                format!(
                    "{} · {}%",
                    l.text("Downloading…"),
                    progress
                        .received
                        .saturating_mul(100)
                        .saturating_div(length)
                        .min(100)
                )
            } else {
                format!(
                    "{} · {} MB",
                    l.text("Downloading…"),
                    progress.received / (1024 * 1024)
                )
            };
            body = body.child(detail);
        }
        if let Some(path) = &self.path {
            let path = path.to_string_lossy().into_owned();
            handles.push(self.focus[2].clone());
            body = body
                .child(l.text("The verified preview package is ready."))
                .child(
                    div()
                        .whitespace_normal()
                        .text_color(rgb(p.muted))
                        .child(path.clone()),
                )
                .child(self.control(
                    "preview-copy-path",
                    "Copy path",
                    2,
                    Button::Secondary,
                    false,
                    cx,
                    move |_, cx| {
                        cx.write_clipboard(
                            ClipboardKind::Standard,
                            ClipboardItem::new_string(path.clone()),
                        );
                    },
                ));
        }
        if let Some(error) = &self.error {
            body = body.child(div().text_color(rgb(p.danger)).child(l.text(error)));
        }
        design::sheet(p, l, body).on_key_down(cx.listener(
            move |_, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(Close);
                } else if event.keystroke.key == "tab" {
                    let current = handles.iter().position(|handle| handle.is_focused(window));
                    let next = if event.keystroke.modifiers.shift {
                        current.map_or(handles.len() - 1, |current| {
                            (current + handles.len() - 1) % handles.len()
                        })
                    } else {
                        current.map_or(0, |current| (current + 1) % handles.len())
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
