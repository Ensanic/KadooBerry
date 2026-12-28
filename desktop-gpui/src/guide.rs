//! The reference desktop's four-step first-run guide.
use crate::design::{self, Button, Locale, Palette};
use gpui::{prelude::*, *};
use kadooberry::Client;

const SEEN: &str = "ui-guide-seen";
const STEPS: [&str; 4] = [
    "Use + to import a server link or a subscription. You can do this later.",
    "Test your servers here. Find fastest selects the quickest reply.",
    "Choose which apps and destinations use the tunnel. Leave the defaults to start.",
    "Tap Connect when ready. Use Customize home to move or hide cards.",
];

pub enum Selection {
    Step(usize),
    Finish,
}
pub struct CurrentGuide(pub Entity<Guide>);
impl Global for CurrentGuide {}
pub fn banner(cx: &App) -> Option<Entity<Guide>> {
    cx.try_global::<CurrentGuide>()
        .map(|current| current.0.clone())
        .filter(|guide| guide.read(cx).visible())
}

pub fn seen(client: &Client) -> bool {
    client
        .native_ui_directory()
        .is_ok_and(|folder| folder.join(SEEN).is_file())
}
pub fn mark_seen(client: &Client) -> Result<(), String> {
    crate::settings_guard::save_file(&client.native_ui_directory()?, SEEN, b"1")
}

pub struct Guide {
    step: Option<usize>,
    p: Palette,
    l: Locale,
    private: bool,
    focus: [FocusHandle; 3],
}
impl EventEmitter<Selection> for Guide {}

impl Guide {
    pub fn new(p: Palette, l: Locale, cx: &mut Context<Self>) -> Self {
        Self {
            step: None,
            p,
            l,
            private: true,
            focus: std::array::from_fn(|_| cx.focus_handle()),
        }
    }
    pub fn visible(&self) -> bool {
        self.step.is_some() && !self.private
    }
    pub fn private(&mut self, private: bool, cx: &mut Context<Self>) {
        self.private = private;
        cx.notify();
    }
    pub fn show(&mut self, step: Option<usize>, cx: &mut Context<Self>) {
        self.step = step;
        cx.notify();
    }
    pub fn appearance(&mut self, p: Palette, l: Locale, cx: &mut Context<Self>) {
        self.p = p;
        self.l = l;
        cx.notify();
    }
    fn button(
        &self,
        i: usize,
        id: &'static str,
        label: &str,
        style: Button,
        cx: &Context<Self>,
        handler: impl Fn(&mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let target = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                &self.focus[i],
                false,
                false,
            ),
            false,
            move |_, cx| {
                let _ = target.update(cx, |_, cx| handler(cx));
            },
        )
    }
}
impl Render for Guide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let mut row = l
            .row()
            .flex_wrap()
            .rounded(px(design::CARD))
            .bg(rgb(p.tonal))
            .px(px(15.))
            .py(px(8.));
        if let Some(step) = self.step.filter(|_| !self.private) {
            row = row
                .child(
                    div()
                        .flex_none()
                        .child(format!("{} / {}", step + 1, STEPS.len())),
                )
                .child(
                    div()
                        .min_w(px(180.))
                        .flex_1()
                        .whitespace_normal()
                        .child(l.text(STEPS[step])),
                )
                .child(
                    self.button(0, "guide-skip", "Skip", Button::Plain, cx, |cx| {
                        cx.emit(Selection::Finish)
                    }),
                )
                .when(step > 0, |row| {
                    row.child(self.button(
                        1,
                        "guide-back",
                        "Back",
                        Button::Secondary,
                        cx,
                        move |cx| cx.emit(Selection::Step(step - 1)),
                    ))
                })
                .child(self.button(
                    2,
                    "guide-next",
                    if step + 1 == STEPS.len() {
                        "Done"
                    } else {
                        "Next"
                    },
                    Button::Primary,
                    cx,
                    move |cx| {
                        cx.emit(if step + 1 == STEPS.len() {
                            Selection::Finish
                        } else {
                            Selection::Step(step + 1)
                        });
                    },
                ));
        }
        row
    }
}
