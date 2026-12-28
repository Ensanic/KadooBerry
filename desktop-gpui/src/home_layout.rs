//! Home card layout, reference presets, and native reorder editor.
use crate::design::{self, Button, Locale, Palette};
use gpui::{prelude::*, *};
use kadooberry::Client;
use serde::{Deserialize, Serialize};

#[repr(usize)]
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Card {
    Readings,
    #[serde(rename = "home-address")]
    Address,
    #[serde(rename = "meter")]
    Traffic,
    #[serde(rename = "home-budget")]
    Budget,
    #[serde(rename = "connection-card")]
    Server,
    #[serde(rename = "mode-card")]
    Mode,
    #[serde(rename = "home-tools")]
    Tools,
}
impl Card {
    pub const ALL: [Card; 7] = [
        Self::Readings,
        Self::Address,
        Self::Traffic,
        Self::Budget,
        Self::Server,
        Self::Mode,
        Self::Tools,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Readings => "Duration & latency",
            Self::Address => "IP address",
            Self::Traffic => "Traffic history",
            Self::Budget => "Data budget",
            Self::Server => "Server",
            Self::Mode => "Connection mode",
            Self::Tools => "Quick actions",
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct CardSetting {
    pub id: Card,
    pub visible: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Layout {
    pub map: bool,
    pub cards: [CardSetting; 7],
}
impl Default for Layout {
    fn default() -> Self {
        Self::preset(true, &Card::ALL[..6])
    }
}
impl Layout {
    fn preset(map: bool, showing: &[Card]) -> Self {
        let mut order = Card::ALL;
        let mut length = 0;
        for card in showing
            .iter()
            .chain(Card::ALL.iter().filter(|card| !showing.contains(card)))
        {
            order[length] = *card;
            length += 1;
        }
        Self {
            map,
            cards: order.map(|id| CardSetting {
                id,
                visible: showing.contains(&id),
            }),
        }
    }

    pub fn visible(self, card: Card) -> bool {
        self.cards
            .iter()
            .any(|entry| entry.id == card && entry.visible)
    }

    fn move_to(&mut self, from: usize, to: usize) {
        if from < to {
            self.cards[from..=to].rotate_left(1);
        } else if to < from {
            self.cards[to..=from].rotate_right(1);
        }
    }

    fn valid(&self) -> bool {
        let mask = self
            .cards
            .iter()
            .fold(0u8, |mask, entry| mask | (1 << entry.id as u8));
        mask == 0x7f
    }
}
const FILE: &str = "ui-home-layout.json";

pub fn load(client: &Client) -> Result<Layout, String> {
    let file = client.native_ui_directory()?.join(FILE);
    match std::fs::read(file) {
        Ok(data) => serde_json::from_slice::<Layout>(&data)
            .ok()
            .filter(Layout::valid)
            .ok_or_else(|| "Home layout could not be read.".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Layout::default()),
        Err(error) => Err(error.to_string()),
    }
}
pub fn save(layout: Layout, client: &Client) -> Result<(), String> {
    let folder = client.native_ui_directory()?;
    let data = serde_json::to_vec(&layout).map_err(|error| error.to_string())?;
    crate::settings_guard::save_file(&folder, FILE, &data)
}

pub enum EditorEvent {
    Close,
    Preview(Layout),
    Save(Layout),
}
pub struct Editor {
    layout: Layout,
    l: Locale,
    p: Palette,
    focus: [FocusHandle; 28],
}
impl EventEmitter<EditorEvent> for Editor {}

#[derive(Clone)]
struct DragCard {
    card: Card,
    label: SharedString,
    p: Palette,
}
impl Render for DragCard {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.))
            .py(px(8.))
            .rounded(px(9.))
            .bg(rgb(self.p.tonal))
            .text_color(rgb(self.p.text))
            .child(self.label.clone())
    }
}
impl Editor {
    pub fn new(
        layout: Layout,
        l: Locale,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus: [FocusHandle; 28] = std::array::from_fn(|_| cx.focus_handle());
        focus[0].focus(window, cx);
        Self {
            layout,
            l,
            p,
            focus,
        }
    }

    fn action(
        &self,
        index: usize,
        id: &'static str,
        label: &str,
        style: Button,
        disabled: bool,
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
                &self.focus[index],
                false,
                disabled,
            ),
            disabled,
            move |_, cx| {
                let _ = target.update(cx, |view, cx| handler(view, cx));
            },
        )
    }

    fn toggle(
        &self,
        index: usize,
        on: bool,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self) + 'static,
    ) -> Stateful<Div> {
        let target = cx.weak_entity();
        design::activate(
            design::toggle(self.p, self.l, on, &self.focus[index]),
            false,
            move |_, cx| {
                let _ = target.update(cx, |view, cx| {
                    handler(view);
                    cx.notify();
                });
            },
        )
    }
}
impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.l;
        let p = self.p;
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                l.row()
                    .justify_between()
                    .child(
                        l.typography(div(), 22., 1.2, FontWeight::SEMIBOLD)
                            .child(l.text("Customize home")),
                    )
                    .child(self.action(
                        0,
                        "layout-close",
                        "Close",
                        Button::Plain,
                        false,
                        cx,
                        |_, cx| cx.emit(EditorEvent::Close),
                    )),
            )
            .child(l.text("Drag to reorder or use the arrows. Connection controls stay on top."))
            .child(
                l.row()
                    .flex_wrap()
                    .child(self.action(
                        1,
                        "layout-focus",
                        "Focus",
                        Button::Secondary,
                        false,
                        cx,
                        |view, cx| {
                            view.layout =
                                Layout::preset(false, &[Card::Server, Card::Readings, Card::Tools]);
                            cx.notify();
                        },
                    ))
                    .child(self.action(
                        2,
                        "layout-monitor",
                        "Monitor",
                        Button::Secondary,
                        false,
                        cx,
                        |view, cx| {
                            view.layout = Layout::preset(
                                false,
                                &[
                                    Card::Traffic,
                                    Card::Readings,
                                    Card::Budget,
                                    Card::Address,
                                    Card::Server,
                                    Card::Mode,
                                    Card::Tools,
                                ],
                            );
                            cx.notify();
                        },
                    ))
                    .child(self.action(
                        3,
                        "layout-reset",
                        "Reset to default",
                        Button::Plain,
                        false,
                        cx,
                        |view, cx| {
                            view.layout = Layout::default();
                            cx.notify();
                        },
                    )),
            )
            .child(l.row().child(l.text("Route map")).child(self.toggle(
                4,
                self.layout.map,
                cx,
                |view| view.layout.map = !view.layout.map,
            )));
        let mut tab_order = vec![0, 1, 2, 3, 4];
        for (i, card) in self.layout.cards.into_iter().enumerate() {
            let own = card.id as usize;
            let focus = 5 + own * 3;
            let label = l.text(card.id.label());
            let payload = DragCard {
                card: card.id,
                label: label.clone(),
                p,
            };
            let row = l
                .row()
                .id(("layout-card", own))
                .px(px(9.))
                .py(px(4.))
                .border_1()
                .border_color(rgb(p.line))
                .rounded(px(9.))
                .child(self.toggle(focus, card.visible, cx, move |view| {
                    view.layout.cards[i].visible = !view.layout.cards[i].visible
                }))
                .child(
                    div()
                        .id(("drag", own))
                        .flex_1()
                        .cursor_move()
                        .child(label)
                        .on_drag(payload, |drag: &DragCard, _, _, cx| {
                            cx.new(|_| drag.clone())
                        }),
                )
                .child(self.action(
                    focus + 1,
                    "layout-up",
                    "↑",
                    Button::Plain,
                    i == 0,
                    cx,
                    move |view, cx| {
                        view.layout.move_to(i, i - 1);
                        cx.notify();
                    },
                ))
                .child(self.action(
                    focus + 2,
                    "layout-down",
                    "↓",
                    Button::Plain,
                    i + 1 == Card::ALL.len(),
                    cx,
                    move |view, cx| {
                        view.layout.move_to(i, i + 1);
                        cx.notify();
                    },
                ))
                .on_drop(cx.listener(move |view, drag: &DragCard, _, cx| {
                    if let Some(from) = view
                        .layout
                        .cards
                        .iter()
                        .position(|entry| entry.id == drag.card)
                    {
                        view.layout.move_to(from, i);
                        cx.notify();
                    }
                }));
            content = content.child(row);
            tab_order.push(focus);
            if i > 0 {
                tab_order.push(focus + 1);
            }
            if i + 1 < Card::ALL.len() {
                tab_order.push(focus + 2);
            }
        }
        tab_order.extend([26, 27]);
        content = content.child(
            l.row()
                .justify_end()
                .child(self.action(
                    26,
                    "layout-preview",
                    "Preview",
                    Button::Secondary,
                    false,
                    cx,
                    |view, cx| cx.emit(EditorEvent::Preview(view.layout)),
                ))
                .child(self.action(
                    27,
                    "layout-save",
                    "Save",
                    Button::Primary,
                    false,
                    cx,
                    |view, cx| cx.emit(EditorEvent::Save(view.layout)),
                )),
        );
        let handles: Vec<_> = tab_order
            .into_iter()
            .map(|i| self.focus[i].clone())
            .collect();
        design::sheet(p, l, content).on_key_down(cx.listener(
            move |_, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => cx.emit(EditorEvent::Close),
                    "tab" => {
                        let index = handles.iter().position(|handle| handle.is_focused(window));
                        let next = if event.keystroke.modifiers.shift {
                            index.map_or(handles.len() - 1, |i| {
                                (i + handles.len() - 1) % handles.len()
                            })
                        } else {
                            index.map_or(0, |i| (i + 1) % handles.len())
                        };
                        handles[next].focus(window, cx);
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
    use super::{Card, Layout};
    #[test]
    fn reorder_preserves_hidden_cards_and_round_trips() {
        let mut layout = Layout::default();
        layout.move_to(6, 1);
        assert_eq!(layout.cards[1].id as usize, Card::Tools as usize);
        assert!(!layout.visible(Card::Tools));
        let input = serde_json::to_vec(&layout).unwrap();
        let recovered: Layout = serde_json::from_slice(&input).unwrap();
        assert!(recovered.valid());
        assert_eq!(recovered.cards[1].id as usize, Card::Tools as usize);
    }
}
