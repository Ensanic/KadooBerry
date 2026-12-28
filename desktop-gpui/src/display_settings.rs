//! Native color, text scale, and logo preferences sheet.
use crate::appearance_preferences::{AppearancePreferences, Logo};
use crate::design::{self, Accent, Button, Locale, Palette, input::TextInput};
use gpui::{prelude::*, *};

pub enum Event {
    Close,
    Update(AppearancePreferences),
}
pub struct DisplaySettings {
    current: AppearancePreferences,
    p: Palette,
    l: Locale,
    focus: [FocusHandle; 18],
    hue: Entity<TextInput>,
    error: Option<&'static str>,
}
impl EventEmitter<Event> for DisplaySettings {}

impl DisplaySettings {
    pub fn new(
        current: AppearancePreferences,
        p: Palette,
        l: Locale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus: [FocusHandle; 18] = std::array::from_fn(|_| cx.focus_handle());
        let hue =
            cx.new(|cx| TextInput::new(l.text("Custom"), current.hue.to_string().into(), p, cx));
        focus[0].focus(window, cx);
        Self {
            current,
            p,
            l,
            focus,
            hue,
            error: None,
        }
    }

    pub fn update(
        &mut self,
        current: AppearancePreferences,
        p: Palette,
        l: Locale,
        cx: &mut Context<Self>,
    ) {
        let hue_changed = self.current.hue != current.hue;
        self.current = current;
        self.p = p;
        self.l = l;
        self.hue.update(cx, |field, cx| {
            field.appearance(p, l.text("Custom"));
            if hue_changed {
                field.set_value(current.hue.to_string().into(), cx);
            }
            cx.notify();
        });
        cx.notify();
    }

    fn button(
        &self,
        i: usize,
        id: &'static str,
        label: &str,
        style: Button,
        selected: bool,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let target = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                &self.focus[i],
                selected,
                false,
            ),
            false,
            move |_, cx| {
                let _ = target.update(cx, |view, cx| handler(view, cx));
            },
        )
    }

    fn set_hue(&mut self, cx: &mut Context<Self>) {
        match self.hue.read(cx).value().trim().parse::<u16>() {
            Ok(hue @ 0..=359) => {
                self.error = None;
                cx.emit(Event::Update(AppearancePreferences {
                    hue,
                    ..self.current
                }));
            }
            _ => {
                self.error = Some("Enter a hue from 0 to 359.");
                cx.notify();
            }
        }
    }
}

impl Render for DisplaySettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let mut focus = vec![self.focus[0].clone()];
        let mut body = div().flex().flex_col().gap(px(12.)).child(
            l.row()
                .justify_between()
                .child(
                    l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                        .child(l.text("Color & text size")),
                )
                .child(self.button(
                    0,
                    "appearance-close",
                    "Close",
                    Button::Plain,
                    false,
                    cx,
                    |_, cx| cx.emit(Event::Close),
                )),
        );
        let mut accents = l.row().flex_wrap();
        for (i, (id, label, accent)) in [
            ("berry", "Berry", Accent::Berry),
            ("ocean", "Ocean", Accent::Ocean),
            ("pine", "Pine", Accent::Pine),
            ("rose", "Rose", Accent::Rose),
            ("custom", "Custom", Accent::Custom),
        ]
        .into_iter()
        .enumerate()
        {
            focus.push(self.focus[i + 1].clone());
            let swatch = Palette::new(p.dark).accent(accent).primary;
            accents = accents.child(
                self.button(
                    i + 1,
                    id,
                    label,
                    Button::Secondary,
                    self.current.accent == accent,
                    cx,
                    move |view, cx| {
                        cx.emit(Event::Update(AppearancePreferences {
                            accent,
                            ..view.current
                        }))
                    },
                )
                .when(accent != Accent::Custom, |button| {
                    button.child(div().size(px(9.)).ml(px(6.)).rounded_full().bg(rgb(swatch)))
                }),
            );
        }
        body = body.child(accents);
        if self.current.accent == Accent::Custom {
            focus.extend([self.hue.focus_handle(cx), self.focus[6].clone()]);
            body = body.child(
                l.row()
                    .child(l.text("Custom"))
                    .child(div().max_w(px(95.)).child(self.hue.clone()))
                    .child(self.button(
                        6,
                        "apply-hue",
                        "Apply",
                        Button::Secondary,
                        false,
                        cx,
                        Self::set_hue,
                    )),
            );
        }
        let mut scales = l.row().flex_wrap();
        for (i, (id, label, scale)) in [
            ("scale-100", "100%", 100),
            ("scale-110", "110%", 110),
            ("scale-125", "125%", 125),
        ]
        .into_iter()
        .enumerate()
        {
            focus.push(self.focus[i + 7].clone());
            scales = scales.child(self.button(
                i + 7,
                id,
                label,
                Button::Secondary,
                self.current.scale == scale,
                cx,
                move |view, cx| {
                    cx.emit(Event::Update(AppearancePreferences {
                        scale,
                        ..view.current
                    }))
                },
            ));
        }
        let mut logos = l.row().flex_wrap();
        for (i, (id, label, logo)) in [
            ("auto", "Automatic", Logo::Automatic),
            ("latin", "K", Logo::English),
            ("persian", "ک", Logo::Persian),
        ]
        .into_iter()
        .enumerate()
        {
            focus.push(self.focus[i + 10].clone());
            logos = logos.child(self.button(
                i + 10,
                id,
                label,
                Button::Secondary,
                self.current.logo == logo,
                cx,
                move |view, cx| {
                    cx.emit(Event::Update(AppearancePreferences {
                        logo,
                        ..view.current
                    }))
                },
            ));
        }
        focus.extend([self.focus[13].clone(), self.focus[14].clone()]);
        let target = cx.weak_entity();
        let simple = design::activate(
            design::toggle(p, l, self.current.simple, &self.focus[13]),
            false,
            move |_, cx| {
                let _ = target.update(cx, |view, cx| {
                    cx.emit(Event::Update(AppearancePreferences {
                        simple: !view.current.simple,
                        ..view.current
                    }))
                });
            },
        );
        let mini_switches: [(&str, bool, fn(&mut AppearancePreferences)); 3] = [
            ("Show traffic first", self.current.mini_traffic_first, |p| {
                p.mini_traffic_first = !p.mini_traffic_first
            }),
            ("Hide route map", self.current.mini_hide_map, |p| {
                p.mini_hide_map = !p.mini_hide_map
            }),
            ("Hide server name", self.current.mini_hide_name, |p| {
                p.mini_hide_name = !p.mini_hide_name
            }),
        ];
        focus.pop(); // The reset action is below the floating dashboard switches.
        let mut mini = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(l.text("Floating dashboard"));
        for (i, (name, checked, flip)) in mini_switches.into_iter().enumerate() {
            let handle = self.focus[15 + i].clone();
            focus.push(handle.clone());
            let target = cx.weak_entity();
            let control = design::activate(
                design::toggle(p, l, checked, &handle),
                false,
                move |_, cx| {
                    let _ = target.update(cx, |view, cx| {
                        let mut appearance = view.current;
                        flip(&mut appearance);
                        cx.emit(Event::Update(appearance));
                    });
                },
            );
            mini = mini.child(l.row().justify_between().child(l.text(name)).child(control));
        }
        focus.push(self.focus[14].clone());
        body = body
            .child(l.text("Text size"))
            .child(scales)
            .child(l.text("App and tray icon"))
            .child(logos)
            .child(
                l.row()
                    .justify_between()
                    .child(l.text("Simple mode"))
                    .child(simple),
            )
            .child(mini)
            .child(self.button(
                14,
                "display-reset",
                "Reset to default",
                Button::Plain,
                false,
                cx,
                |_, cx| cx.emit(Event::Update(AppearancePreferences::default())),
            ));
        if let Some(error) = self.error {
            body = body.child(div().text_color(rgb(p.danger)).child(l.text(error)));
        }
        design::sheet(p, l, body).on_key_down(cx.listener(
            move |view, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => cx.emit(Event::Close),
                    "enter" if view.hue.focus_handle(cx).is_focused(window) => view.set_hue(cx),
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
