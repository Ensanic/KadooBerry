//! Native floating dashboard. The window owns its subscription and display clock.
use std::{cell::Cell, rc::Rc, time::Duration};

use futures::{FutureExt, select_biased};
use gpui::{prelude::*, *};
use kadooberry::{Client, Request, commands};
use serde::Deserialize;

use crate::{
    appearance_preferences::AppearancePreferences,
    design::{self, Button, Locale, Palette},
    route_map::MiniMap,
    servers,
};

pub type Position = Rc<Cell<Option<Point<Pixels>>>>;

fn clamp_origin(origin: Point<Pixels>, size: Size<Pixels>, area: Bounds<Pixels>) -> Point<Pixels> {
    let edge = area.origin + point(area.size.width, area.size.height);
    point(
        origin
            .x
            .clamp(area.origin.x, (edge.x - size.width).max(area.origin.x)),
        origin
            .y
            .clamp(area.origin.y, (edge.y - size.height).max(area.origin.y)),
    )
}

pub fn options(parent: &Window, position: &Position, cx: &App) -> WindowOptions {
    let size = size(px(324.), px(238.));
    let saved = position.get();
    let display = saved
        .and_then(|origin| {
            cx.displays()
                .into_iter()
                .find(|display| display.visible_bounds().contains(&origin))
        })
        .or_else(|| parent.display(cx));
    let bounds = display.as_ref().map_or_else(
        || Bounds::centered(None, size, cx),
        |screen| {
            let area = screen.visible_bounds();
            let origin = saved
                .filter(|origin| area.contains(origin))
                .unwrap_or_else(|| {
                    area.origin
                        + point(
                            area.size.width - size.width - px(16.),
                            area.size.height - size.height - px(16.),
                        )
                });
            Bounds::new(clamp_origin(origin, size, area), size)
        },
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: display.map(|screen| screen.id()),
        kind: WindowKind::Floating,
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        is_resizable: false,
        is_minimizable: false,
        app_id: Some("ir.kasra.kasrang.gpui".into()),
        ..Default::default()
    }
}

pub fn configure_window(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    #[cfg(windows)]
    if let RawWindowHandle::Win32(handle) = handle.as_raw() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let hwnd = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
        // The dashboard HWND belongs to this UI thread and remains alive for this call.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                (style | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize),
            );
            if SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            ) == 0
            {
                eprintln!("KadooBerry could not set the floating dashboard window style.");
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let xid = match handle.as_raw() {
            RawWindowHandle::Xcb(handle) => handle.window.get(),
            RawWindowHandle::Xlib(handle) => handle.window as u32,
            RawWindowHandle::Wayland(_) => {
                // A tiling or kiosk compositor can configure a larger surface.
                window.set_background_appearance(WindowBackgroundAppearance::Transparent);
                return;
            }
            _ => return,
        };
        if let Err(error) = x11_floating(xid) {
            eprintln!("KadooBerry could not set the X11 floating dashboard hints: {error}");
        }
    }
}

#[cfg(target_os = "linux")]
fn x11_floating(window: u32) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::{connection::Connection, protocol::xproto::*};
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let state = conn.intern_atom(false, b"_NET_WM_STATE")?;
    let above = conn.intern_atom(false, b"_NET_WM_STATE_ABOVE")?;
    let skip = conn.intern_atom(false, b"_NET_WM_STATE_SKIP_TASKBAR")?;
    let data = [1, above.reply()?.atom, skip.reply()?.atom, 1, 0];
    let event = ClientMessageEvent::new(32, window, state.reply()?.atom, data);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
        event,
    )?
    .check()?;
    Ok(())
}

fn remember(window: &Window, position: &Position) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let native = HasWindowHandle::window_handle(window)
        .ok()
        .map(|handle| handle.as_raw());
    if matches!(
        native,
        Some(RawWindowHandle::Win32(_) | RawWindowHandle::Xcb(_) | RawWindowHandle::Xlib(_))
    ) {
        position.set(Some(window.bounds().origin));
    }
}

#[derive(Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
struct Widget {
    phase: String,
    blocked: bool,
    elapsed: u64,
    resume_at_ms: Option<u64>,
    pause_remaining_sec: u64,
    has_server: bool,
    server_name: String,
    up_bps: u64,
    down_bps: u64,
    ultra_low_usage: bool,
    budget_percent: Option<f64>,
}

pub struct Mini {
    client: Client,
    state: Widget,
    visual: AppearancePreferences,
    locale: Locale,
    private: bool,
    map: Option<Entity<MiniMap>>,
    focus: [FocusHandle; 3],
    busy: bool,
    error: Option<String>,
    _subscription: Task<()>,
    _position: Subscription,
    _visibility: Subscription,
}

impl Mini {
    pub fn new(
        client: Client,
        visual: AppearancePreferences,
        locale: Locale,
        private: bool,
        position: Position,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription_client = client.clone();
        let clock = cx.background_executor().clone();
        let mut snapshots = client.snapshots();
        let (visibility, mut visible) = tokio::sync::watch::channel(window.is_visible());
        let observer = cx.observe_window_visibility(window, move |_, state, _, _| {
            visibility.send_if_modified(|previous| {
                let current = state.is_visible();
                if *previous == current {
                    return false;
                }
                *previous = current;
                true
            });
        });
        let subscription = cx.spawn(async move |view, cx| {
            loop {
                let presented = *visible.borrow_and_update();
                if !presented {
                    if visible.changed().await.is_err() {
                        break;
                    }
                    continue;
                }
                snapshots.borrow_and_update();
                let result = subscription_client.run(read).await;
                let ticking = result
                    .as_ref()
                    .is_ok_and(|state| state.phase == "Connected" || state.resume_at_ms.is_some());
                if view
                    .update(cx, |view, cx| view.update_state(result, cx))
                    .is_err()
                {
                    break;
                }
                let next_tick = async {
                    if ticking {
                        clock.timer(Duration::from_secs(1)).await;
                    } else {
                        futures::future::pending::<()>().await;
                    }
                };
                select_biased! {
                    visibility = visible.changed().fuse() => if visibility.is_err() { break; },
                    changed = snapshots.changed().fuse() => if changed.is_err() { break; },
                    _ = next_tick.fuse() => {}
                }
            }
        });
        Self {
            client,
            state: Widget::default(),
            visual,
            locale,
            private,
            map: None,
            focus: std::array::from_fn(|_| cx.focus_handle()),
            busy: false,
            error: None,
            _subscription: subscription,
            _visibility: observer,
            _position: cx
                .observe_window_bounds(window, move |_, window, _| remember(window, &position)),
        }
    }

    pub fn appearance(
        &mut self,
        visual: AppearancePreferences,
        locale: Locale,
        private: bool,
        cx: &mut Context<Self>,
    ) {
        let unmask = self.private && !private;
        self.visual = visual;
        self.locale = locale;
        self.private = private;
        if private {
            self.state.server_name.clear();
            self.map = None;
        }
        if unmask {
            let client = self.client.clone();
            cx.spawn(async move |view, cx| {
                let result = client.run(read).await;
                let _ = view.update(cx, |view, cx| view.update_state(result, cx));
            })
            .detach();
        }
        cx.notify();
    }

    fn update_state(&mut self, result: Result<Widget, String>, cx: &mut Context<Self>) {
        match result {
            Ok(mut state) => {
                if self.private {
                    state.server_name.clear();
                }
                if self.state != state {
                    self.state = state;
                    cx.notify();
                }
            }
            Err(error) => {
                if self.error.as_deref() != Some(&error) {
                    self.error = Some(error);
                    cx.notify();
                }
            }
        }
    }

    fn request(&mut self, request: Request, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let client = self.client.clone();
        cx.spawn(async move |view, cx| {
            let result = client
                .run(move |client| {
                    commands::dispatch(request, client)?;
                    read(client)
                })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                view.update_state(result, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn control(
        &self,
        id: &'static str,
        label: &str,
        i: usize,
        disabled: bool,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let mut palette = Palette::new(true);
        palette.primary = 0xb8b6ff;
        palette.on_primary = 0x15172a;
        palette.surface = 0x30344c;
        palette.line_strong = 0x30344c;
        palette.text = 0xeef0ff;
        let target = cx.weak_entity();
        let button = design::button(
            id,
            self.locale.text(label),
            palette,
            if i == 1 {
                Button::Primary
            } else {
                Button::Secondary
            },
            &self.focus[i],
            false,
            disabled,
        )
        .min_h(px(if i == 0 { 24. } else { 34. }))
        .px(px(if i == 0 { 3. } else { 9. }))
        .text_size(px(if i == 0 { 21. } else { 13. }))
        .font_weight(FontWeight::SEMIBOLD);
        let button = if i == 0 {
            button
                .bg(transparent_black())
                .border_color(transparent_black())
                .text_color(rgb(0xeef0ff))
        } else if i == 2 {
            button.flex_1().text_color(rgb(0xeef0ff))
        } else {
            button.flex_1()
        };
        design::activate(button, disabled, move |window, cx| {
            let _ = target.update(cx, |view, cx| action(view, window, cx));
        })
    }
}

fn read(client: &Client) -> Result<Widget, String> {
    let mut value = commands::widget_state(client)?;
    value["hasServer"] = value["serverId"].is_string().into();
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn clean_name(name: &str) -> String {
    let range = name
        .char_indices()
        .zip(name.char_indices().skip(1))
        .find_map(|((start, a), (second, b))| {
            let regional = '🇦'..='🇿';
            (regional.contains(&a) && regional.contains(&b)).then_some(start..second + b.len_utf8())
        });
    let Some(range) = range else {
        return name.to_owned();
    };
    let mut label = name.to_owned();
    label.replace_range(range, "");
    if label.trim().is_empty() {
        name.to_owned()
    } else {
        label.trim().to_owned()
    }
}

fn speed(value: u64) -> String {
    if value >= 1_048_576 {
        format!("{:.1} MB/s", value as f64 / 1_048_576.)
    } else {
        format!("{} KB/s", value.saturating_add(512) / 1024)
    }
}

impl Render for Mini {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.locale;
        let s = &self.state;
        let live = s.phase == "Connected";
        let paused = s.phase == "Paused";
        let waiting = s.phase == "Reconnecting";
        let country = (!self.private)
            .then(|| servers::country_code(&s.server_name))
            .flatten();
        let seconds = if paused {
            s.pause_remaining_sec
        } else {
            s.elapsed
        };
        let clock = if paused && s.resume_at_ms.is_none() {
            String::new()
        } else {
            format!(
                "{:02}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            )
        };
        let status = if s.phase.is_empty() {
            "KadooBerry"
        } else {
            &s.phase
        };
        let traffic = if let Some(error) = &self.error {
            l.text(if self.private { "—" } else { error })
        } else if paused {
            l.text("Traffic can go directly")
        } else if s.blocked {
            l.text("Kill Switch is holding traffic back")
        } else if waiting {
            l.text("Trying to bring the connection back")
        } else if !live {
            l.text("No active session")
        } else if s.ultra_low_usage {
            l.text("Ultra Low Usage")
        } else {
            let mut line = format!("↓ {}    ↑ {}", speed(s.down_bps), speed(s.up_bps));
            if let Some(percent) = s.budget_percent {
                line.push_str(&format!(" · {}% {}", percent.floor(), l.text("used")));
            }
            line.into()
        };
        let traffic = div()
            .truncate()
            .mt(px(if self.private { 46. } else { 8. }))
            .mb(px(if self.private { 46. } else { 10. }))
            .text_size(px(if self.private { 16. } else { 13. }))
            .text_color(rgb(0xc3bfff))
            .child(traffic);
        let show_map = !self.private && !self.visual.mini_hide_map;
        if show_map {
            let map = self.map.get_or_insert_with(|| cx.new(MiniMap::new));
            map.update(cx, |map, cx| map.country(country, cx));
        } else {
            self.map = None;
        }
        let name = (!self.private && !self.visual.mini_hide_name).then(|| {
            l.row()
                .text_color(rgb(0xb4bbd6))
                .children(country.map(|code| {
                    design::flag(code)
                        .w(px(20.))
                        .h(px(18.))
                        .object_fit(ObjectFit::Contain)
                }))
                .child(div().truncate().child(if s.server_name.is_empty() {
                    l.text("Choose a server in KadooBerry")
                } else {
                    if country.is_some() {
                        clean_name(&s.server_name).into()
                    } else {
                        s.server_name.clone().into()
                    }
                }))
        });
        let header = l
            .row()
            .gap(px(9.))
            .child(
                l.row()
                    .flex_1()
                    .cursor(CursorStyle::OpenHand)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(16.))
                            .text_color(rgb(if live { 0x5fe0bf } else { 0xeef0ff }))
                            .child(l.text(status)),
                    )
                    .child(div().text_color(rgb(0xb4bbd6)).child(clock)),
            )
            .child(
                self.control("mini-close", "×", 0, false, cx, |_, window, _| {
                    window.remove_window()
                })
                .tooltip(move |_, cx| {
                    cx.new(|_| design::Tooltip(l.text("Hide dashboard"), Palette::new(true), l))
                        .into()
                }),
            );
        let action = if live || waiting {
            "Disconnect"
        } else if paused {
            "Resume"
        } else {
            "Connect"
        };
        let footer = l
            .row()
            .gap(px(9.))
            .child(self.control(
                "mini-toggle",
                action,
                1,
                self.busy || !s.has_server,
                cx,
                move |view, _, cx| {
                    view.request(
                        if live || waiting {
                            Request::Disconnect
                        } else if paused {
                            Request::Resume
                        } else {
                            Request::Connect
                        },
                        cx,
                    )
                },
            ))
            .when(live || paused, |footer| {
                footer.child(self.control(
                    "mini-pause",
                    if paused { "Disconnect" } else { "Pause 15 min" },
                    2,
                    self.busy,
                    cx,
                    move |view, _, cx| {
                        view.request(
                            if paused {
                                Request::Disconnect
                            } else {
                                Request::PauseFor { minutes: 15 }
                            },
                            cx,
                        )
                    },
                ))
            });
        let mut body = l
            .body(div())
            .id("mini-dashboard")
            .size_full()
            .max_w(px(324.))
            .max_h(px(238.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(0x17171f))
            .text_color(rgb(0xeef0ff))
            .text_size(px(14.))
            .line_height(px(18.9))
            .px(px(16.))
            .py(px(12.))
            .child(header)
            .on_key_down(|event, window, cx| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                    cx.stop_propagation();
                } else {
                    design::keyboard_navigation(event, window, cx);
                }
            });
        let traffic_first = self.visual.mini_traffic_first && !self.private;
        if traffic_first {
            body = body.child(traffic);
            body.children(self.map.clone()).children(name).child(footer)
        } else {
            body.children(self.map.clone())
                .children(name)
                .child(traffic)
                .child(footer)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_origin;
    use gpui::{Bounds, point, px, size};

    #[test]
    fn clamps_window_to_a_partially_offscreen_monitor_with_negative_coordinates() {
        let area = Bounds::new(point(px(-800.), px(-100.)), size(px(800.), px(600.)));
        assert_eq!(
            clamp_origin(point(px(-20.), px(493.)), size(px(324.), px(238.)), area),
            point(px(-324.), px(262.))
        );
    }
}
