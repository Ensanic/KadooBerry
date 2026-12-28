//! Local connection schedule and its native Settings sheet.
use crate::design::{self, Button, Locale, Palette, input::TextInput};
use gpui::{prelude::*, *};
use jiff::{ZonedDateTime, civil::Date};
use kadooberry::Client;
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const FILE: &str = "ui-connection-schedule.json";
const INVALID: &str = "Use two different times in 24-hour format.";

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct Schedule {
    enabled: bool,
    start: u16,
    end: u16,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            enabled: false,
            start: 8 * 60,
            end: 22 * 60,
        }
    }
}

impl Schedule {
    fn valid(self) -> bool {
        self.start < 24 * 60 && self.end < 24 * 60 && (!self.enabled || self.start != self.end)
    }

    pub fn load(client: &Client) -> Result<Self, String> {
        match std::fs::read(client.native_ui_directory()?.join(FILE)) {
            Ok(data) => {
                let value: Self =
                    serde_json::from_slice(&data).map_err(|error| error.to_string())?;
                value.valid().then_some(value).ok_or_else(|| INVALID.into())
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn save(self, client: &Client) -> Result<(), String> {
        if !self.valid() {
            return Err(INVALID.into());
        }
        let data = serde_json::to_vec(&self).map_err(|error| error.to_string())?;
        crate::settings_guard::save_file(&client.native_ui_directory()?, FILE, &data)
    }

    fn due(self, minute: u16) -> Option<bool> {
        if !self.enabled {
            return None;
        }
        if minute == self.start {
            Some(true)
        } else if minute == self.end {
            Some(false)
        } else {
            None
        }
    }

    async fn run(self, client: Client, executor: BackgroundExecutor, enabled: Arc<AtomicBool>) {
        if !self.enabled {
            return;
        }
        let mut performed: [Option<Date>; 2] = [None; 2];
        loop {
            let now = ZonedDateTime::now();
            let minute = now.hour() as u16 * 60 + now.minute() as u16;
            if let Some(connect) = self.due(minute) {
                let last = &mut performed[usize::from(connect)];
                if *last != Some(now.date()) {
                    *last = Some(now.date());
                    let active = enabled.clone();
                    let _ = client
                        .run(move |client| client.apply_native_schedule(connect, &active))
                        .await;
                }
            }
            // Recompute local time at minute boundaries. A sleeping host can miss an action,
            // as in the reference. Repeated local minutes on a DST change run each action once.
            let delay = 60
                - u64::try_from(ZonedDateTime::now().second())
                    .unwrap_or_default()
                    .min(59);
            executor.timer(Duration::from_secs(delay)).await;
        }
    }

    pub fn enabled(self) -> bool {
        self.enabled
    }
}

pub struct ScheduleTask {
    enabled: Arc<AtomicBool>,
    _task: Task<()>,
}

impl ScheduleTask {
    pub fn spawn(schedule: Schedule, client: Client, cx: &mut App) -> Self {
        let enabled = Arc::new(AtomicBool::new(true));
        let active = enabled.clone();
        let executor = cx.background_executor().clone();
        let task = executor
            .clone()
            .spawn(schedule.run(client, executor, active));
        Self {
            enabled,
            _task: task,
        }
    }
}

impl Drop for ScheduleTask {
    fn drop(&mut self) {
        self.enabled.store(false, Ordering::Release);
    }
}

fn parse_clock(text: &str) -> Option<u16> {
    fn two_digits(text: &str) -> Option<u16> {
        fn digit(ch: char) -> Option<u16> {
            match ch {
                '0'..='9' => Some(ch as u16 - '0' as u16),
                '۰'..='۹' => Some(ch as u16 - '۰' as u16),
                '٠'..='٩' => Some(ch as u16 - '٠' as u16),
                _ => None,
            }
        }
        let mut chars = text.chars();
        let value = digit(chars.next()?)? * 10 + digit(chars.next()?)?;
        chars.next().is_none().then_some(value)
    }

    let (hour, minute) = text.trim().split_once(':')?;
    let hour = two_digits(hour)?;
    let minute = two_digits(minute)?;
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

pub enum Event {
    Close,
    Save(Schedule),
}

pub struct ScheduleSheet {
    draft: Schedule,
    l: Locale,
    p: Palette,
    fields: [Entity<TextInput>; 2],
    focus: [FocusHandle; 3],
    error: bool,
}

impl EventEmitter<Event> for ScheduleSheet {}

impl ScheduleSheet {
    pub fn new(
        draft: Schedule,
        l: Locale,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields = [draft.start, draft.end].map(|time| {
            let text = format!("{:02}:{:02}", time / 60, time % 60);
            cx.new(|cx| TextInput::new("HH:MM".into(), text.into(), p, cx))
        });
        let focus: [FocusHandle; 3] = std::array::from_fn(|_| cx.focus_handle());
        focus[0].focus(window, cx);
        Self {
            draft,
            l,
            p,
            fields,
            focus,
            error: false,
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let start = parse_clock(self.fields[0].read(cx).value());
        let end = parse_clock(self.fields[1].read(cx).value());
        let defaults = Schedule::default();
        let schedule = Schedule {
            start: start.unwrap_or(defaults.start),
            end: end.unwrap_or(defaults.end),
            ..self.draft
        };
        let invalid_enabled_time = schedule.enabled && (start.is_none() || end.is_none());
        if !invalid_enabled_time && schedule.valid() {
            cx.emit(Event::Save(schedule));
        } else {
            self.error = true;
            cx.notify();
        }
    }

    fn button(
        &self,
        focus: usize,
        id: &'static str,
        label: &'static str,
        style: Button,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let view = cx.weak_entity();
        design::activate(
            design::button(
                id,
                self.l.text(label),
                self.p,
                style,
                &self.focus[focus],
                false,
                false,
            ),
            false,
            move |_, cx| {
                let _ = view.update(cx, |view, cx| handler(view, cx));
            },
        )
    }
}

impl Render for ScheduleSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let view = cx.weak_entity();
        let switch = design::activate(
            design::toggle(p, l, self.draft.enabled, &self.focus[1]),
            false,
            move |_, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.draft.enabled = !view.draft.enabled;
                    cx.notify();
                });
            },
        );
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Connection schedule")),
                    )
                    .child(self.button(
                        0,
                        "schedule-close",
                        "Close",
                        Button::Plain,
                        cx,
                        |_, cx| cx.emit(Event::Close),
                    )),
            )
            .child(l.text("Uses local time. Traffic may go directly after disconnecting."))
            .child(
                l.row()
                    .justify_between()
                    .child(l.text("Daily schedule"))
                    .child(switch),
            )
            .child(
                div()
                    .child(l.text("Connect at"))
                    .child(self.fields[0].clone()),
            )
            .child(
                div()
                    .child(l.text("Disconnect at"))
                    .child(self.fields[1].clone()),
            )
            .child(div().text_color(rgb(p.muted)).child(
                l.text("Keep KadooBerry running. Sleeping devices can miss scheduled changes."),
            ))
            .when(self.error, |el| {
                el.child(div().text_color(rgb(p.danger)).child(l.text(INVALID)))
            })
            .child(self.button(
                2,
                "schedule-save",
                "Save",
                Button::Primary,
                cx,
                Self::submit,
            ));
        let handles = [
            self.focus[0].clone(),
            self.focus[1].clone(),
            self.fields[0].focus_handle(cx),
            self.fields[1].focus_handle(cx),
            self.focus[2].clone(),
        ];
        design::sheet(p, l, body).on_key_down(cx.listener(
            move |_, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => cx.emit(Event::Close),
                    "tab" => {
                        let i = handles
                            .iter()
                            .position(|handle| handle.is_focused(window))
                            .unwrap_or(0);
                        let step = if event.keystroke.modifiers.shift {
                            handles.len() - 1
                        } else {
                            1
                        };
                        handles[(i + step) % handles.len()].focus(window, cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Schedule, parse_clock};

    #[test]
    fn validates_24_hour_clock_and_only_schedules_enabled_times() {
        assert_eq!(parse_clock("00:00"), Some(0));
        assert_eq!(parse_clock("23:59"), Some(1439));
        assert_eq!(parse_clock("۰۸:٣٠"), Some(510));
        for value in ["24:00", "12:60", "8:00", "08:0", "+1:00", "08:00:00"] {
            assert_eq!(parse_clock(value), None);
        }
        let mut schedule = Schedule::default();
        assert_eq!(schedule.due(480), None);
        schedule.enabled = true;
        assert_eq!(schedule.due(480), Some(true));
        assert_eq!(schedule.due(1320), Some(false));
        assert_eq!(schedule.due(481), None);
        schedule.end = 480;
        assert!(!schedule.valid());
    }
}
