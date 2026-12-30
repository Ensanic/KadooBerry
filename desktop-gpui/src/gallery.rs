//! Development-only previews. The gallery does not open a profile or network session.
use gpui::{prelude::*, *};
use std::{cell::Cell, process::ExitCode, rc::Rc};

use crate::design::{self, Button, Locale, Palette, input::TextInput};
use crate::route_map::{MapRoute, RouteMap};

pub fn run() -> ExitCode {
    let failed = Rc::new(Cell::new(false));
    let startup = failed.clone();
    gpui_platform::application()
        .with_assets(design::DesktopAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            if cx.displays().is_empty() {
                startup.set(true);
                eprintln!("KadooBerry gallery requires an active graphical session.");
                cx.spawn(async |cx: &mut AsyncApp| {
                    let _ = cx.try_update(|cx| cx.quit());
                })
                .detach();
                return;
            }
            if let Err(error) = design::register_fonts(cx.text_system()) {
                eprintln!("KadooBerry gallery fonts: {error:#}");
            }
            design::input::bind_keys(cx);
            let bounds = Bounds::centered(None, size(px(1090.), px(800.)), cx);
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("KadooBerry — Component gallery".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| Gallery::new(window, cx)),
            );
            cx.spawn(async move |cx: &mut AsyncApp| {
                if let Err(error) = opening.await {
                    startup.set(true);
                    eprintln!("KadooBerry gallery window: {error:#}");
                    let _ = cx.try_update(|cx| cx.quit());
                }
            })
            .detach();
        });
    if failed.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

struct Gallery {
    locale: Locale,
    dark: bool,
    checked: bool,
    modal: bool,
    tab: usize,
    focus: [FocusHandle; 12],
    input: Entity<TextInput>,
    multiline: Entity<TextInput>,
    route: Option<Entity<RouteMap>>,
}

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dark = std::env::args().any(|arg| arg == "--dark");
        let locale = if std::env::args().any(|arg| arg == "--fa") {
            Locale::Persian
        } else {
            Locale::English
        };
        let route = std::env::args()
            .any(|arg| arg == "--route-preview")
            .then(|| {
                cx.new(|cx| {
                    let mut map = RouteMap::new(locale, Palette::new(dark), false, window, cx);
                    let connecting = std::env::args().any(|arg| arg == "--connecting-route");
                    map.update_route(
                        MapRoute {
                            from: Some("IR".into()),
                            to: Some("DE".into()),
                            active: true,
                            failed: !connecting,
                            connecting,
                            reconnecting: !connecting,
                            motion: !std::env::args().any(|arg| arg == "--static-route"),
                            ..MapRoute::default()
                        },
                        cx,
                    );
                    map
                })
            });
        Self {
            locale,
            dark,
            checked: false,
            modal: false,
            tab: 0,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            input: cx.new(|cx| {
                TextInput::new(
                    locale.text("Search servers"),
                    "".into(),
                    Palette::new(dark),
                    cx,
                )
            }),
            multiline: cx.new(|cx| {
                TextInput::new(
                    locale.text("One link per line"),
                    "socks5://192.0.2.1:1080#First\n\nسِرور آزمایشی ۱۲۳ · 192.0.2.2".into(),
                    Palette::new(dark),
                    cx,
                )
                .multiline()
            }),
            route,
        }
    }

    fn control(
        &self,
        i: usize,
        id: &'static str,
        label: &str,
        kind: Button,
        selected: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let target = cx.weak_entity();
        let item = design::button(
            id,
            self.locale.text(label),
            Palette::new(self.dark),
            kind,
            &self.focus[i],
            selected,
            false,
        );
        design::activate(item, false, move |window, cx| {
            let _ = target.update(cx, |gallery, cx| {
                action(gallery, window, cx);
                cx.notify();
            });
        })
    }

    fn update_input(&mut self, cx: &mut Context<Self>) {
        self.input.update(cx, |field, cx| {
            field.appearance(Palette::new(self.dark), self.locale.text("Search servers"));
            cx.notify();
        });
        self.multiline.update(cx, |field, cx| {
            field.appearance(
                Palette::new(self.dark),
                self.locale.text("One link per line"),
            );
            cx.notify();
        });
        if let Some(route) = &self.route {
            route.update(cx, |route, cx| {
                route.appearance(Palette::new(self.dark), self.locale, cx);
            });
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = false;
        window.focus(&self.focus[4], cx);
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let p = Palette::new(self.dark);
        let settings = l
            .row()
            .child(self.control(
                0,
                "theme",
                if self.dark { "Light" } else { "Dark" },
                Button::Secondary,
                false,
                cx,
                |g, _, cx| {
                    g.dark = !g.dark;
                    g.update_input(cx);
                },
            ))
            .child(self.control(
                1,
                "locale",
                if l.rtl() { "English" } else { "فارسی" },
                Button::Secondary,
                false,
                cx,
                |g, _, cx| {
                    g.locale = if g.locale.rtl() {
                        Locale::English
                    } else {
                        Locale::Persian
                    };
                    g.update_input(cx);
                },
            ));
        let tabs = [
            ("home", "Home"),
            ("servers", "Servers"),
            ("settings", "Settings"),
        ]
        .into_iter()
        .enumerate()
        .fold(design::tabs(p, l), |row, (i, (id, label))| {
            row.child(self.control(
                6 + i,
                id,
                label,
                Button::Tab,
                self.tab == i,
                cx,
                move |g, _, _| g.tab = i,
            ))
        });
        let target = cx.weak_entity();
        let toggle = design::activate(
            design::toggle(p, l, self.checked, &self.focus[2]),
            false,
            move |_, cx| {
                let _ = target.update(cx, |g, cx| {
                    g.checked = !g.checked;
                    cx.notify();
                });
            },
        );
        let help = self
            .control(3, "help", "?", Button::Plain, false, cx, |_, _, _| {})
            .min_h(px(18.))
            .size(px(18.))
            .px(px(0.))
            .rounded_full()
            .border_color(rgb(p.muted))
            .tooltip(move |_, cx| {
                cx.new(|_| design::Tooltip(l.text("Privacy mode"), p, l))
                    .into()
            });
        let actions = l
            .row()
            .child(self.control(
                9,
                "connect",
                "Connect",
                Button::Primary,
                self.checked,
                cx,
                |g, _, _| g.checked = !g.checked,
            ))
            .child(design::button(
                "disabled",
                l.text("Save"),
                p,
                Button::Primary,
                &self.focus[10],
                false,
                true,
            ))
            .child(self.control(
                4,
                "delete",
                "Delete",
                Button::Danger,
                false,
                cx,
                |g, window, cx| {
                    g.modal = true;
                    window.focus(&g.focus[5], cx);
                },
            ));
        let card = design::card(p)
            .child(l.title("Servers", 15.))
            .child(tabs)
            .child(self.input.clone())
            .child(self.multiline.clone())
            .child(actions)
            .child(
                l.row()
                    .child(toggle)
                    .child(l.text("Privacy mode"))
                    .child(help),
            )
            .child(
                l.row().children(
                    [
                        "home", "servers", "route", "globe", "shield", "settings", "arrow", "play",
                        "pause", "search", "star", "log",
                    ]
                    .map(|name| design::icon(name, l, 19., p.primary)),
                ),
            );
        let root = l
            .body(div())
            .on_key_down(design::keyboard_navigation)
            .relative()
            .size_full()
            .bg(rgb(p.bg))
            .text_color(rgb(p.text))
            .child(
                div().id("gallery").size_full().overflow_y_scroll().child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(design::LARGE_GAP))
                        .max_w(px(900.))
                        .mx_auto()
                        .p(px(24.))
                        .child(
                            l.row()
                                .justify_between()
                                .child(design::brand(l, p))
                                .child(settings),
                        )
                        .children(self.route.as_ref().map(|route| {
                            design::card(p)
                                .child(l.title("Route map", 15.))
                                .child(route.clone())
                        }))
                        .child(card),
                ),
            );
        if !self.modal {
            return root;
        }
        let target = cx.weak_entity();
        root.child(design::dialog(
            p,
            l,
            div()
                .flex()
                .flex_col()
                .gap(px(design::LARGE_GAP))
                .child(l.title("Remove Settings PIN?", 20.))
                .child(l.row().child(self.control(
                    5,
                    "cancel",
                    "Cancel",
                    Button::Secondary,
                    false,
                    cx,
                    Self::close,
                )))
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        let _ = target.update(cx, |g, cx| {
                            g.close(window, cx);
                            cx.notify();
                        });
                        cx.stop_propagation();
                    } else if event.keystroke.key == "tab" {
                        cx.stop_propagation();
                    }
                }),
        ))
    }
}
