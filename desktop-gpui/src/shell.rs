use gpui::{
    App, AsyncApp, Context, Div, Entity, FocusHandle, Stateful, Subscription, Task, Window, div,
    prelude::*, px, rgb,
};

use kadooberry::Client;
use tokio::sync::oneshot;

use crate::state::{AppState, Event, Theme};

use crate::activity::Activity;
use crate::design::{self, Button, Locale, Palette};
use crate::diagnostics::Diagnostics;
use crate::home::{Home, HomeEvent};
use crate::resolver::Resolver;
use crate::servers::{ServerEvent, Servers};
use crate::settings::{Settings, SettingsEvent};
use crate::split::Split;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Activity,
    Dns,
    Tests,
    Split,
    Servers,
    Settings,
}

pub struct Shell {
    state: AppState,
    client: Option<Client>,
    home: Option<Entity<Home>>,
    home_events: Option<Subscription>,
    activity: Option<Entity<Activity>>,
    resolver: Option<Entity<Resolver>>,
    tests: Option<Entity<Diagnostics>>,
    split: Option<Entity<Split>>,
    servers: Option<Entity<Servers>>,
    server_events: Option<Subscription>,
    settings: Option<Entity<Settings>>,
    settings_events: Option<Subscription>,
    language: Option<Locale>,
    language_pending: bool,
    sidebar_collapsed: bool,
    sidebar_pending: bool,
    page: Page,
    private: bool,
    privacy_busy: bool,
    privacy_error: Option<String>,
    locale: Locale,
    navigation: [FocusHandle; 9],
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
        let language = std::env::args()
            .any(|arg| arg == "--fa")
            .then_some(Locale::Persian);
        let locale = language.unwrap_or_else(system_locale);
        kadooberry::commands::set_language(locale.rtl());
        let appearance = cx.observe_window_appearance(window, |shell, window, cx| {
            shell.dispatch(Event::AppearanceChanged(window.appearance()), cx);
        });
        let text_system = cx.text_system().clone();
        let fonts = cx
            .background_executor()
            .spawn(async move { design::register_fonts(&text_system) });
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
            let (startup_language, collapsed_sidebar) = client
                .run(|client| {
                    Ok((
                        crate::settings_guard::language(client).ok().flatten(),
                        crate::settings_guard::collapsed_sidebar(client),
                    ))
                })
                .await
                .unwrap_or_default();
            if shell
                .update(cx, |shell, cx| {
                    shell.client = Some(client.clone());
                    shell.sidebar_collapsed = collapsed_sidebar;
                    if shell.language.is_none() {
                        if let Some(persian) = startup_language {
                            shell.set_language(
                                Some(if persian {
                                    Locale::Persian
                                } else {
                                    Locale::English
                                }),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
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
            client: None,
            home: None,
            home_events: None,
            activity: None,
            resolver: None,
            tests: None,
            split: None,
            servers: None,
            server_events: None,
            settings: None,
            settings_events: None,
            language,
            language_pending: false,
            sidebar_collapsed: false,
            sidebar_pending: false,
            page: Page::Home,
            private: true,
            privacy_busy: false,
            privacy_error: None,
            locale,
            navigation: std::array::from_fn(|_| cx.focus_handle()),
            _appearance: appearance,
            _font_registration: font_registration,
            _backend_updates: backend_updates,
        }
    }

    fn dispatch(&mut self, event: Event, cx: &mut Context<Self>) {
        let refresh_dns = matches!((&self.state.backend, &event),
            (Some(Ok(before)), Event::BackendChanged(Ok(after)))
                if before.revision != after.revision || before.dns_active != after.dns_active
                    || before.phase != after.phase || before.blocked != after.blocked);
        let was_dark = self.state.effective_theme() == Theme::Dark;
        if self.state.apply(event) {
            let dark = self.state.effective_theme() == Theme::Dark;
            if dark != was_dark {
                if let Some(view) = &self.activity {
                    view.update(cx, |view, cx| {
                        view.appearance(Palette::new(dark), self.locale, cx)
                    });
                }
            }
            if let Some(view) = &self.split {
                if dark != was_dark {
                    view.update(cx, |view, cx| {
                        view.appearance(Palette::new(dark), self.locale, cx)
                    });
                }
                if let Some(Ok(snapshot)) = &self.state.backend {
                    view.update(cx, |view, cx| {
                        view.status(&snapshot.phase, snapshot.blocked, cx)
                    });
                }
            }
            if let Some(view) = &self.settings {
                if dark != was_dark {
                    view.update(cx, |view, cx| {
                        view.appearance(Palette::new(dark), self.locale, self.language, cx)
                    });
                }
            }
            if let Some(view) = &self.servers {
                if dark != was_dark {
                    view.update(cx, |view, cx| {
                        view.appearance(Palette::new(dark), self.locale, cx)
                    });
                }
            }
            if let Some(view) = &self.home {
                if dark != was_dark {
                    view.update(cx, |view, cx| {
                        view.appearance(Palette::new(dark), self.locale, cx)
                    });
                }
                if self.page == Page::Home && refresh_dns {
                    view.update(cx, Home::refresh);
                }
            }
            if let Some(view) = &self.resolver {
                if dark != was_dark {
                    view.update(cx, |view, cx| {
                        view.appearance(Palette::new(dark), self.locale, cx)
                    });
                }
                if self.page == Page::Dns && refresh_dns {
                    view.update(cx, Resolver::refresh);
                }
            }
            if let Some(view) = &self.tests {
                if dark != was_dark {
                    view.update(cx, |view, cx| {
                        view.appearance(Palette::new(dark), self.locale, cx)
                    });
                }
                if self.page == Page::Tests && refresh_dns {
                    view.update(cx, Diagnostics::refresh);
                }
            }
            cx.notify();
        }
    }
    fn open_activity(&mut self, cx: &mut Context<Self>) {
        if let Some(client) = self.client.clone() {
            self.activity.get_or_insert_with(|| {
                let palette = Palette::new(self.state.effective_theme() == Theme::Dark);
                cx.new(|cx| Activity::new(client, self.locale, palette, cx))
            });
            self.go(Page::Activity, cx);
            cx.notify();
        }
    }

    fn open_dns(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        if let Some(view) = &self.resolver {
            view.update(cx, Resolver::refresh);
        } else {
            let palette = Palette::new(self.state.effective_theme() == Theme::Dark);
            self.resolver = Some(cx.new(|cx| Resolver::new(client, self.locale, palette, cx)));
        }
        self.go(Page::Dns, cx);
        cx.notify();
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == Page::Settings && page != Page::Settings {
            if let Some(settings) = &self.settings {
                settings.update(cx, Settings::leave);
            }
        }
        if self.page == Page::Servers && page != Page::Servers {
            if let Some(servers) = &self.servers {
                servers.update(cx, Servers::leave);
            }
        }
        if self.page == Page::Tests && page != Page::Tests {
            if let Some(tests) = &self.tests {
                tests.update(cx, Diagnostics::leave);
            }
        }
        if (self.page == Page::Home) != (page == Page::Home) {
            if let Some(home) = &self.home {
                home.update(cx, |view, cx| view.active(page == Page::Home, cx));
            }
        }
        self.page = page;
        cx.notify();
    }

    fn save_language(&mut self, language: Option<Locale>, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        if self.language_pending {
            return;
        }
        self.language_pending = true;
        let persian = language.map(Locale::rtl);
        cx.spawn(async move |shell, cx| {
            let result = client
                .run(move |client| crate::settings_guard::save_language(persian, client))
                .await;
            let _ = shell.update(cx, |shell, cx| {
                shell.language_pending = false;
                match result {
                    Ok(()) => shell.set_language(language, cx),
                    Err(error) => {
                        if let Some(settings) = &shell.settings {
                            settings.update(cx, |view, cx| view.show_error(error, cx));
                        }
                    }
                }
            });
        })
        .detach();
    }

    fn set_language(&mut self, language: Option<Locale>, cx: &mut Context<Self>) {
        self.language = language;
        self.locale = language.unwrap_or_else(system_locale);
        kadooberry::commands::set_language(self.locale.rtl());
        let p = Palette::new(self.state.effective_theme() == Theme::Dark);
        let l = self.locale;
        if let Some(view) = &self.home {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        if let Some(view) = &self.resolver {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        if let Some(view) = &self.activity {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        if let Some(view) = &self.tests {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        if let Some(view) = &self.split {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        if let Some(view) = &self.servers {
            view.update(cx, |view, cx| view.appearance(p, l, cx));
        }
        if let Some(view) = &self.settings {
            view.update(cx, |view, cx| view.appearance(p, l, language, cx));
        }
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        if let Some(view) = &self.settings {
            if self.page != Page::Settings {
                view.update(cx, Settings::refresh);
            }
        } else {
            let palette = Palette::new(self.state.effective_theme() == Theme::Dark);
            let view =
                cx.new(|cx| Settings::new(client, palette, self.locale, self.language, window, cx));
            self.settings_events = Some(cx.subscribe_in(
                &view,
                window,
                |shell, _, event: &SettingsEvent, _, cx| match event {
                    SettingsEvent::Language(language) => shell.save_language(*language, cx),
                },
            ));
            self.settings = Some(view);
        }
        self.go(Page::Settings, cx);
    }

    fn open_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        if let Some(view) = &self.servers {
            view.update(cx, Servers::enter);
        } else {
            let palette = Palette::new(self.state.effective_theme() == Theme::Dark);
            let view = cx.new(|cx| Servers::new(client, self.locale, palette, cx));
            self.server_events = Some(cx.subscribe_in(
                &view,
                window,
                |shell, _, event: &ServerEvent, window, cx| match event {
                    ServerEvent::Connected => shell.go(Page::Home, cx),
                    ServerEvent::Import => {
                        shell.go(Page::Home, cx);
                        if let Some(home) = &shell.home {
                            home.update(cx, |home, cx| home.import(window, cx));
                        }
                    }
                },
            ));
            self.servers = Some(view);
        }
        self.go(Page::Servers, cx);
    }

    fn open_split(&mut self, cx: &mut Context<Self>) {
        if let Some(client) = self.client.clone() {
            let palette = Palette::new(self.state.effective_theme() == Theme::Dark);
            self.split
                .get_or_insert_with(|| cx.new(|cx| Split::new(client, self.locale, palette, cx)));
            self.go(Page::Split, cx);
        }
    }

    fn open_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        if let Some(view) = &self.tests {
            view.update(cx, Diagnostics::refresh);
        } else {
            let palette = Palette::new(self.state.effective_theme() == Theme::Dark);
            self.tests =
                Some(cx.new(|cx| Diagnostics::new(client, self.locale, palette, window, cx)));
        }
        self.go(Page::Tests, cx);
    }

    fn toggle_privacy(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let hidden = !self.private;
        self.privacy_busy = true;
        self.privacy_error = None;
        // When enabling privacy, remove rendered history before the background request begins.
        if hidden {
            self.go(Page::Home, cx);
            self.activity = None;
            self.split = None;
            self.servers = None;
            self.server_events = None;
            self.settings = None;
            self.settings_events = None;
            if let Some(home) = &self.home {
                home.update(cx, |view, cx| view.privacy(true, cx));
            }
        }
        cx.spawn(async move |shell, cx| {
            let result = client
                .run(move |client| kadooberry::commands::set_privacy(client, hidden))
                .await;
            let _ = shell.update(cx, |shell, cx| {
                shell.privacy_busy = false;
                match result {
                    Ok(()) => shell.private = hidden,
                    Err(error) => shell.privacy_error = Some(error),
                }
                if let Some(home) = &shell.home {
                    home.update(cx, |view, cx| view.privacy(shell.private, cx));
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn collapse_control(&self, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let l = self.locale;
        let collapsed = self.sidebar_collapsed;
        let label = l.text(if collapsed {
            "Expand sidebar"
        } else {
            "Collapse sidebar"
        });
        let direction = if l.rtl() == collapsed {
            Locale::Persian
        } else {
            Locale::English
        };
        let disabled = self.client.is_none() || self.sidebar_pending;
        let control = design::button(
            "sidebar-toggle",
            "".into(),
            p,
            Button::Plain,
            &self.navigation[8],
            false,
            disabled,
        )
        .size(px(30.))
        .min_h(px(30.))
        .px(px(0.))
        .rounded(px(8.))
        .child(design::icon("arrow", direction, 16., p.muted))
        .tooltip(move |_, cx| cx.new(|_| design::Tooltip(label.clone(), p, l)).into());
        let target = cx.weak_entity();
        design::activate(control, disabled, move |_, cx| {
            let _ = target.update(cx, |shell, cx| {
                let Some(client) = shell.client.clone() else {
                    return;
                };
                shell.sidebar_pending = true;
                cx.spawn(async move |shell, cx| {
                    let result = client
                        .run(move |client| crate::settings_guard::save_sidebar(!collapsed, client))
                        .await;
                    let _ = shell.update(cx, |shell, cx| {
                        shell.sidebar_pending = false;
                        match result {
                            Ok(()) => shell.sidebar_collapsed = !collapsed,
                            Err(error) => shell.privacy_error = Some(error),
                        }
                        cx.notify();
                    });
                })
                .detach();
                cx.notify();
            });
        })
    }

    fn nav(
        &self,
        i: usize,
        id: &'static str,
        label: &str,
        icon: &str,
        palette: Palette,
        selected: bool,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let action = std::rc::Rc::new(action);
        let target = cx.weak_entity();
        let l = self.locale;
        let collapsed = self.sidebar_collapsed;
        let title = l.text(label);
        let button = design::button(
            id,
            if collapsed { "".into() } else { title.clone() },
            palette,
            Button::Nav,
            &self.navigation[i],
            selected,
            disabled,
        )
        .w_full()
        .gap(px(11.))
        .when(!collapsed && l.rtl(), |item| item.justify_end())
        .when(!collapsed && !l.rtl(), |item| {
            item.justify_start().flex_row_reverse()
        })
        .when(collapsed, |item| {
            item.px(px(0.)).justify_center().tooltip(move |_, cx| {
                cx.new(|_| design::Tooltip(title.clone(), palette, l))
                    .into()
            })
        })
        .when(selected && id != "privacy", |item| {
            item.relative().child(
                div()
                    .absolute()
                    .top(px(12.))
                    .h(px(18.))
                    .w(px(3.))
                    .rounded_full()
                    .bg(rgb(palette.primary))
                    .when(l.rtl(), |item| {
                        item.right(px(if collapsed { -10. } else { -12. }))
                    })
                    .when(!l.rtl(), |item| {
                        item.left(px(if collapsed { -10. } else { -12. }))
                    }),
            )
        })
        .child(design::icon(
            icon,
            self.locale,
            19.,
            if selected {
                palette.primary
            } else {
                palette.muted
            },
        ));
        design::activate(button, disabled, move |window, cx: &mut App| {
            let action = action.clone();
            let _ = target.update(cx, |shell, cx| {
                if id == "split" || shell.page != Page::Split {
                    action(shell, window, cx);
                    return;
                }
                if shell
                    .split
                    .as_ref()
                    .is_some_and(|view| view.read(cx).dirty())
                {
                    let message = shell.locale.text("Discard unsaved routing changes?");
                    let options = [
                        gpui::PromptButton::cancel(shell.locale.text("Cancel")),
                        gpui::PromptButton::Other(shell.locale.text("Discard")),
                    ];
                    let answer =
                        window.prompt(gpui::PromptLevel::Warning, &message, None, &options, cx);
                    cx.spawn_in(window, async move |shell, cx| {
                        if answer.await == Ok(1) {
                            let _ = cx.update(|window, cx| {
                                let _ = shell.update(cx, |shell, cx| {
                                    shell.split = None;
                                    action(shell, window, cx);
                                });
                            });
                        }
                    })
                    .detach();
                } else {
                    shell.split = None;
                    action(shell, window, cx);
                }
            });
        })
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::new(self.state.effective_theme() == Theme::Dark);
        let l = self.locale;
        if let (None, Some(client)) = (&self.home, self.client.clone()) {
            let view = cx.new(|cx| Home::new(client, l, p, self.private, window, cx));
            view.update(cx, |view, cx| view.active(self.page == Page::Home, cx));
            self.home_events = Some(cx.subscribe_in(
                &view,
                window,
                |shell, _, event: &HomeEvent, window, cx| match event {
                    HomeEvent::Servers => shell.open_servers(window, cx),
                    HomeEvent::Activity => shell.open_activity(cx),
                    HomeEvent::Budget(id) => {
                        shell.open_servers(window, cx);
                        if let Some(view) = &shell.servers {
                            view.update(cx, |view, cx| view.open_budget(id.clone(), cx));
                        }
                    }
                    HomeEvent::Leak => {
                        shell.open_tests(window, cx);
                        if let Some(view) = &shell.tests {
                            view.update(cx, |view, cx| view.open_leak(window, cx));
                        }
                    }
                },
            ));
            self.home = Some(view);
        }
        let status = match &self.state.backend {
            None => "Loading desktop settings…".to_owned(),
            Some(Err(error)) => format!("Desktop service unavailable. {error}"),
            Some(Ok(snapshot)) if snapshot.blocked => "Kill Switch is blocking traffic.".to_owned(),
            Some(Ok(snapshot)) => snapshot.phase.clone(),
        };
        let collapsed = self.sidebar_collapsed;
        let width = if collapsed {
            70.
        } else {
            (f32::from(window.viewport_size().width) * 0.21).clamp(200., 244.)
        };
        let collapse = self.collapse_control(p, cx);
        let heading = if collapsed {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .pb(px(20.))
                .child(design::brand_mark(l))
                .child(collapse)
        } else {
            l.row()
                .px(px(4.))
                .pb(px(28.))
                .justify_between()
                .gap(px(4.))
                .child(design::brand(l, p).text_size(px(20.)))
                .child(collapse)
        };
        let sidebar = div()
            .w(px(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .pt(px(24.))
            .pb(px(16.))
            .px(px(if collapsed { 10. } else { 12. }))
            .bg(rgb(p.surface))
            .border_color(rgb(p.line))
            .when(l.rtl(), |side| side.border_l_1())
            .when(!l.rtl(), |side| side.border_r_1())
            .child(heading)
            .child(self.nav(
                0,
                "home",
                "Home",
                "home",
                p,
                self.page == Page::Home,
                false,
                cx,
                |shell, _, cx| {
                    shell.go(Page::Home, cx);
                    cx.notify();
                },
            ))
            .child(self.nav(
                6,
                "servers",
                "Servers",
                "servers",
                p,
                self.page == Page::Servers,
                self.client.is_none() || self.private || self.privacy_busy,
                cx,
                Self::open_servers,
            ))
            .child(self.nav(
                5,
                "split",
                "Split tunneling",
                "route",
                p,
                self.page == Page::Split,
                self.client.is_none() || self.private || self.privacy_busy,
                cx,
                |shell, _, cx| shell.open_split(cx),
            ))
            .child(self.nav(
                3,
                "resolver",
                "DNS",
                "globe",
                p,
                self.page == Page::Dns,
                self.client.is_none() || self.private || self.privacy_busy,
                cx,
                |shell, _, cx| shell.open_dns(cx),
            ))
            .child(self.nav(
                4,
                "tests",
                "Tests",
                "shield",
                p,
                self.page == Page::Tests,
                self.client.is_none() || self.private || self.privacy_busy,
                cx,
                Self::open_tests,
            ))
            .child(self.nav(
                7,
                "settings",
                "Settings",
                "settings",
                p,
                self.page == Page::Settings,
                self.client.is_none() || self.private || self.privacy_busy,
                cx,
                Self::open_settings,
            ))
            .child(div().flex_1())
            .child(self.nav(
                1,
                "privacy",
                if self.private {
                    "Exit privacy mode"
                } else {
                    "Privacy mode"
                },
                if self.private { "eye" } else { "eyeOff" },
                p,
                self.private,
                self.client.is_none() || self.privacy_busy,
                cx,
                |shell, _, cx| shell.toggle_privacy(cx),
            ))
            .child(self.nav(
                2,
                "activity",
                "Activity",
                "log",
                p,
                self.page == Page::Activity,
                self.client.is_none() || self.private || self.privacy_busy,
                cx,
                |shell, _, cx| shell.open_activity(cx),
            ))
            .child(
                l.row()
                    .mt(px(10.))
                    .pt(px(16.))
                    .px(px(12.))
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .text_size(px(13.))
                    .text_color(rgb(p.muted))
                    .child(
                        div()
                            .size(px(9.))
                            .rounded_full()
                            .bg(rgb(match status.as_str() {
                                "Connected" => p.good,
                                "Paused" | "Reconnecting" => p.warn,
                                "Connection failed" => p.danger,
                                _ => 0x9396ac,
                            })),
                    )
                    .when(collapsed, |footer| footer.justify_center().px(px(0.)))
                    .when(!collapsed, |footer| footer.child(l.text(&status))),
            );
        let body = div().flex_1().min_w_0().h_full();
        let body = match self.page {
            Page::Activity => body.children(self.activity.clone()),
            Page::Dns => body.children(self.resolver.clone()),
            Page::Split => body.children(self.split.clone()),
            Page::Servers => body.children(self.servers.clone()),
            Page::Settings => body.children(self.settings.clone()),
            Page::Tests => body.children(self.tests.clone()),
            Page::Home if self.home.is_some() => body
                .flex()
                .flex_col()
                .children(
                    self.privacy_error
                        .as_ref()
                        .map(|error| div().text_color(rgb(p.danger)).child(l.text(error))),
                )
                .child(div().flex_1().min_h_0().children(self.home.clone())),
            Page::Home => body
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_color(rgb(p.muted))
                .px(px(24.))
                .child(l.text(&status))
                .children(self.privacy_error.as_ref().map(|error| l.text(error))),
        };
        l.body(l.row().gap(px(0.)).size_full())
            .bg(rgb(p.bg))
            .text_color(rgb(p.text))
            .on_key_down(design::keyboard_navigation)
            .child(sidebar)
            .child(body)
    }
}

fn system_locale() -> Locale {
    let choice = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()));
    if choice
        .as_deref()
        .is_some_and(|value| value.split(['_', '-', '.']).next() == Some("fa"))
    {
        Locale::Persian
    } else {
        Locale::English
    }
}
