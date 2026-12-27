use std::borrow::Cow;

use gpui::{AsyncApp, Context, FontWeight, Subscription, Task, Window, div, prelude::*, px, rgb};

use kadooberry::Client;
use tokio::sync::oneshot;

use crate::state::{AppState, Event, Theme};

// Use the repository's existing SFNT fonts for the native text backends.
const INTER_REGULAR: &[u8] = include_bytes!("../../app/src/main/res/font/inter_regular.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../app/src/main/res/font/inter_semibold.ttf");

pub struct Shell {
    state: AppState,
    _appearance: Subscription,
    _font_registration: Task<()>,
    _backend_updates: Task<()>,
}

impl Shell {
    pub fn new(
        window: &mut Window,
        ready: oneshot::Receiver<Result<Client, String>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = AppState::new(window.appearance());
        let appearance = cx.observe_window_appearance(window, |shell, window, cx| {
            shell.dispatch(Event::AppearanceChanged(window.appearance()), cx);
        });
        let text_system = cx.text_system().clone();
        let fonts = cx.background_executor().spawn(async move {
            text_system.add_fonts(vec![
                Cow::Borrowed(INTER_REGULAR),
                Cow::Borrowed(INTER_SEMIBOLD),
            ])
        });
        let font_registration = cx.spawn(async move |shell, cx: &mut AsyncApp| match fonts.await {
            Ok(()) => {
                let _ = shell.update(cx, |shell, cx| {
                    shell.dispatch(Event::InterRegistered, cx);
                });
            }
            Err(error) => eprintln!("KadooBerry GPUI could not load Inter: {error:#}"),
        });

        let backend_updates = cx.spawn(async move |shell, cx: &mut AsyncApp| {
            let client = match ready.await {
                Ok(Ok(client)) => client,
                result => {
                    let error = match result {
                        Ok(Err(error)) => error,
                        _ => "The desktop service did not start.".into(),
                    };
                    let _ = shell.update(cx, |shell, cx| {
                        shell.dispatch(Event::BackendChanged(Err(error)), cx);
                    });
                    return;
                }
            };
            let mut snapshots = client.snapshots();
            loop {
                let snapshot = snapshots.borrow_and_update().clone();
                if snapshot.exit_requested {
                    let _ = cx.try_update(|cx| cx.quit());
                    return;
                }
                if shell
                    .update(cx, |shell, cx| {
                        shell.dispatch(Event::BackendChanged(Ok(snapshot)), cx);
                    })
                    .is_err()
                    || snapshots.changed().await.is_err()
                {
                    return;
                }
            }
        });

        Self {
            state,
            _appearance: appearance,
            _font_registration: font_registration,
            _backend_updates: backend_updates,
        }
    }

    fn dispatch(&mut self, event: Event, cx: &mut Context<Self>) {
        if self.state.apply(event) {
            cx.notify();
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // These are the original desktop light and dark surface, text, and line colors.
        let (background, surface, text, muted, line) = match self.state.effective_theme() {
            Theme::Light => (0xf3f4fa, 0xffffff, 0x13152e, 0x5c6080, 0xe4e6f0),
            Theme::Dark => (0x0e0e13, 0x17171f, 0xeef0ff, 0xa6aac6, 0x2b2b37),
        };
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(background))
            .text_color(rgb(text));
        let root = if self.state.inter_available {
            root.font_family("Inter")
        } else {
            root
        };

        let status = match &self.state.backend {
            None => "Loading desktop settings…".to_owned(),
            Some(Err(error)) => format!("Desktop service unavailable. {error}"),
            Some(Ok(snapshot)) if snapshot.blocked => "Kill Switch is blocking traffic.".to_owned(),
            Some(Ok(snapshot)) => snapshot.phase.clone(),
        };
        root.child(
            div()
                .flex_none()
                .bg(rgb(surface))
                .border_b_1()
                .border_color(rgb(line))
                .px(px(24.))
                .py(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("KadooBerry"),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(muted))
                .px(px(24.))
                .child(status),
        )
    }
}
