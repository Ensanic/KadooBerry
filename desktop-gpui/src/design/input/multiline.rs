// SPDX-License-Identifier: Apache-2.0

use std::{ops::Range, rc::Rc};

use gpui::{
    App, Bounds, ContentMask, Context, CursorStyle, DragMoveEvent, Element, ElementId,
    ElementInputHandler, Entity, EntityId, Font, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, PathBuilder, Pixels, Point, Style, TextAlign, TextRun, UnderlineStyle, Window,
    WrapAffinity, WrappedLine, canvas, div, fill, point, prelude::*, px, relative, rgb, rgba, size,
};

use super::TextInput;

pub(super) struct EditArea {
    layout: Option<Rc<Layout>>,
    scroll: Pixels,
    follow_caret: bool,
    preferred_x: Option<Pixels>,
    affinity: WrapAffinity,
    pub(super) height: Pixels,
    pub(super) read_only: bool,
    pub(super) select_on_click: bool,
    resize_top: Pixels,
}

impl Default for EditArea {
    fn default() -> Self {
        Self {
            layout: None,
            scroll: px(0.),
            follow_caret: false,
            preferred_x: None,
            affinity: WrapAffinity::Downstream,
            height: px(175.),
            read_only: false,
            select_on_click: false,
            resize_top: px(0.),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Typography {
    font: Font,
    size: Pixels,
    color: Hsla,
    line_height: Pixels,
}

struct Layout {
    text: gpui::SharedString,
    typography: Typography,
    marked: Option<Range<usize>>,
    width: Pixels,
    height: Pixels,
    paragraphs: Vec<Paragraph>,
}

struct Paragraph {
    bytes: Range<usize>,
    top: Pixels,
    bottom: Pixels,
    line: WrappedLine,
}

// Keep source offsets in the original buffer, including CRLF and a final empty line.
fn hard_lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    std::iter::from_fn(move || {
        let rest = text.get(start..)?;
        let end = rest
            .find(['\r', '\n'])
            .map_or(text.len(), |end| start + end);
        let range = start..end;
        start = end
            + if text[end..].starts_with("\r\n") {
                2
            } else {
                1
            };
        Some(range)
    })
}

pub(super) fn snap_caret(text: &str, offset: usize) -> usize {
    let offset = text.floor_char_boundary(offset.min(text.len()));
    let mut cursor = unicode_segmentation::GraphemeCursor::new(offset, text.len(), true);
    if cursor.is_boundary(text, 0).unwrap_or(true) {
        offset
    } else {
        cursor
            .prev_boundary(text, 0)
            .ok()
            .flatten()
            .unwrap_or(offset)
    }
}

impl Layout {
    fn new(
        text: gpui::SharedString,
        marked: Option<Range<usize>>,
        width: Pixels,
        typography: Typography,
        window: &Window,
    ) -> Self {
        let mut height = px(0.);
        let mut runs = Vec::with_capacity(3);
        let paragraphs = hard_lines(&text)
            .map(|bytes| {
                let marked = marked.as_ref().map(|marked| {
                    marked.start.clamp(bytes.start, bytes.end)
                        ..marked.end.clamp(bytes.start, bytes.end)
                });
                runs.clear();
                let mut push = |range: Range<usize>, composing: bool| {
                    if !range.is_empty() {
                        runs.push(TextRun {
                            len: range.len(),
                            font: typography.font.clone(),
                            color: typography.color,
                            background_color: None,
                            underline: composing.then_some(UnderlineStyle {
                                color: Some(typography.color),
                                thickness: px(1.),
                                wavy: false,
                            }),
                            strikethrough: None,
                        });
                    }
                };
                if let Some(marked) = marked.filter(|range| !range.is_empty()) {
                    push(bytes.start..marked.start, false);
                    push(marked.clone(), true);
                    push(marked.end..bytes.end, false);
                } else {
                    push(bytes.clone(), false);
                }
                let line = if bytes.is_empty() {
                    WrappedLine::default()
                } else {
                    let line = if bytes.start == 0 && bytes.end == text.len() {
                        text.clone()
                    } else {
                        gpui::SharedString::new(&text[bytes.clone()])
                    };
                    window
                        .text_system()
                        .shape_text(line, typography.size, &runs, Some(width), None)
                        .ok()
                        .and_then(|lines| lines.into_iter().next())
                        .unwrap_or_default()
                };
                let top = height;
                height += typography.line_height * line.row_count();
                Paragraph {
                    bytes,
                    top,
                    bottom: height,
                    line,
                }
            })
            .collect();
        Self {
            text,
            typography,
            marked,
            width,
            height,
            paragraphs,
        }
    }

    fn caret(&self, index: usize, affinity: WrapAffinity) -> Point<Pixels> {
        let i = self
            .paragraphs
            .partition_point(|p| p.bytes.start <= index)
            .saturating_sub(1);
        let p = &self.paragraphs[i];
        let index = index.clamp(p.bytes.start, p.bytes.end) - p.bytes.start;
        let local = p
            .line
            .placed(self.typography.line_height, TextAlign::Left, self.width)
            .position_for_index(index, affinity)
            .unwrap_or_default();
        local + point(px(0.), p.top)
    }

    fn hit(&self, local: Point<Pixels>) -> (usize, WrapAffinity) {
        let i = self.paragraphs.partition_point(|p| p.bottom <= local.y);
        let Some(p) = self.paragraphs.get(i) else {
            return (self.text.len(), WrapAffinity::Upstream);
        };
        if local.y < px(0.) {
            return (0, WrapAffinity::Downstream);
        }
        let local = local - point(px(0.), p.top);
        let placed = p
            .line
            .placed(self.typography.line_height, TextAlign::Left, self.width);
        let index = placed
            .closest_index_for_position(local)
            .unwrap_or_else(|index| index);
        let affinity = if placed
            .position_for_index(index, WrapAffinity::Upstream)
            .is_some_and(|caret| {
                local.y >= caret.y && local.y < caret.y + self.typography.line_height
            }) {
            WrapAffinity::Upstream
        } else {
            WrapAffinity::Downstream
        };
        (p.bytes.start + index, affinity)
    }

    fn selection(&self, range: Range<usize>, visible: Range<Pixels>) -> Vec<Bounds<Pixels>> {
        let mut rects = Vec::new();
        let height = self.typography.line_height;
        let first = self
            .paragraphs
            .partition_point(|p| p.bottom <= visible.start || p.bytes.end < range.start);
        for paragraph in self.paragraphs[first..]
            .iter()
            .take_while(|p| p.top < visible.end && p.bytes.start < range.end)
        {
            for (i, row) in paragraph.line.rows().enumerate() {
                let y = paragraph.top + height * i;
                if y + height <= visible.start {
                    continue;
                }
                if y >= visible.end {
                    break;
                }
                let mut start = None;
                for glyph in row.runs().flat_map(|(_, glyphs)| glyphs) {
                    let x = glyph.position.x - row.start_x();
                    if range.contains(&(paragraph.bytes.start + glyph.index)) {
                        start.get_or_insert(x);
                    } else if let Some(start) = start.take() {
                        rects.push(Bounds::new(
                            point(start, y),
                            size((x - start).max(px(1.)), height),
                        ));
                    }
                }
                if let Some(start) = start {
                    rects.push(Bounds::new(
                        point(start, y),
                        size((row.width() - start).max(px(1.)), height),
                    ));
                }
            }
            if self.text.len() > paragraph.bytes.end && range.contains(&paragraph.bytes.end) {
                let caret = self.caret(paragraph.bytes.end, WrapAffinity::Upstream);
                if caret.y + height > visible.start && caret.y < visible.end {
                    rects.push(Bounds::new(caret, size(height * 0.4, height)));
                }
            }
        }
        rects
    }

    fn max_scroll(&self, bounds: Bounds<Pixels>) -> Pixels {
        (self.height - bounds.size.height).max(px(0.))
    }
}

impl EditArea {
    pub(super) fn reset_layout(&mut self) {
        *self = Self {
            height: self.height,
            read_only: self.read_only,
            select_on_click: self.select_on_click,
            ..Self::default()
        };
    }

    pub(super) fn reveal(&mut self) {
        self.follow_caret = true;
        self.preferred_x = None;
        self.affinity = WrapAffinity::Downstream;
    }

    pub(super) fn hit(&self, local: Point<Pixels>) -> Option<(usize, WrapAffinity)> {
        Some(
            self.layout
                .as_ref()?
                .hit(local + point(px(0.), self.scroll)),
        )
    }

    pub(super) fn vertical_target(
        &mut self,
        cursor: usize,
        delta: i8,
    ) -> Option<(usize, WrapAffinity, Pixels)> {
        let layout = self.layout.as_ref()?;
        let current = layout.caret(cursor, self.affinity);
        let x = *self.preferred_x.get_or_insert(current.x);
        let (offset, affinity) = layout.hit(point(
            x,
            current.y + layout.typography.line_height * (f32::from(delta) + 0.5),
        ));
        Some((offset, affinity, x))
    }

    pub(super) fn row_edge(&self, cursor: usize, end: bool) -> Option<(usize, WrapAffinity)> {
        let layout = self.layout.as_ref()?;
        let y = layout.caret(cursor, self.affinity).y + layout.typography.line_height * 0.5;
        Some(layout.hit(point(if end { layout.width + px(1.) } else { px(0.) }, y)))
    }

    pub(super) fn set_affinity(&mut self, affinity: WrapAffinity) {
        self.affinity = affinity;
    }

    pub(super) fn set_preferred_x(&mut self, x: Pixels) {
        self.preferred_x = Some(x);
    }

    pub(super) fn scroll(&mut self, event: &gpui::ScrollEvent, bounds: Bounds<Pixels>) -> bool {
        let Some(layout) = self.layout.as_ref() else {
            return false;
        };
        let delta = event
            .delta
            .pixel_delta(layout.typography.line_height, bounds.size)
            .y;
        let next = (self.scroll - delta).clamp(px(0.), layout.max_scroll(bounds));
        if next == self.scroll {
            return false;
        }
        self.scroll = next;
        self.follow_caret = false;
        true
    }
}

impl TextInput {
    pub(super) fn resize_grip(&self, cx: &Context<Self>) -> impl IntoElement {
        let color = rgb(self.palette.line_strong);
        let owner = cx.weak_entity();
        div()
            .id("resize-area")
            .absolute()
            .right(px(2.))
            .bottom(px(2.))
            .size(px(11.))
            .cursor(CursorStyle::ResizeUpDown)
            .on_drag(
                ResizeArea(cx.entity_id()),
                move |drag, offset, window, cx| {
                    let bottom = window.mouse_position().y - offset.y + px(13.);
                    let _ = owner.update(cx, |input, _| {
                        if let Some(area) = &mut input.multiline {
                            area.resize_top = bottom - area.height;
                        }
                    });
                    cx.new(|_| *drag)
                },
            )
            .on_drag_move(cx.listener(Self::resize_area))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let mut path = PathBuilder::stroke(px(1.));
                        for start in [px(1.), px(5.)] {
                            path.move_to(point(bounds.left() + start, bounds.bottom() - px(1.)));
                            path.line_to(point(bounds.right() - px(1.), bounds.top() + start));
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    },
                )
                .size_full(),
            )
    }

    fn resize_area(
        &mut self,
        event: &DragMoveEvent<ResizeArea>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drag = *event.drag(cx);
        if drag.0 != cx.entity_id() {
            return;
        }
        let Some(area) = &mut self.multiline else {
            return;
        };
        let height = (event.event.position.y - area.resize_top + px(5.)).max(px(40.));
        if height != area.height {
            area.height = height;
            self.is_selecting = false;
            cx.notify();
        }
    }

    fn area_layout(
        &mut self,
        width: Pixels,
        mut typography: Typography,
        window: &Window,
    ) -> Rc<Layout> {
        let text = if self.content.is_empty() {
            typography.color = rgba((self.palette.muted << 8) | 204).into();
            self.placeholder.clone()
        } else {
            self.content.clone()
        };
        let area = self.multiline.as_mut().expect("multiline field");
        if let Some(layout) = &area.layout
            && text == layout.text
            && typography == layout.typography
            && self.marked_range == layout.marked
            && width == layout.width
        {
            return layout.clone();
        }
        let layout = Rc::new(Layout::new(
            text,
            self.marked_range.clone(),
            width,
            typography,
            window,
        ));
        area.layout = Some(layout.clone());
        layout
    }

    pub(super) fn area_bounds(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Vec<Bounds<Pixels>> {
        let Some(typography) = self
            .multiline
            .as_ref()
            .and_then(|area| area.layout.as_ref())
            .map(|layout| layout.typography.clone())
        else {
            return Vec::new();
        };
        let layout = self.area_layout(bounds.size.width, typography, window);
        let area = self.multiline.as_ref().unwrap();
        let height = layout.typography.line_height;
        let origin = bounds.origin - point(px(0.), area.scroll);
        if range.is_empty() {
            let caret = if self.content.is_empty() {
                point(px(0.), px(0.))
            } else {
                layout.caret(range.start, area.affinity)
            };
            vec![Bounds::new(origin + caret, size(px(1.), height))]
        } else {
            layout
                .selection(range, area.scroll..area.scroll + bounds.size.height)
                .into_iter()
                .map(|rect| Bounds::new(origin + rect.origin, rect.size))
                .collect()
        }
    }
}

#[derive(Clone, Copy)]
struct ResizeArea(EntityId);

impl Render for ResizeArea {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub(super) struct AreaElement {
    pub(super) input: Entity<TextInput>,
    pub(super) height: Pixels,
}

pub(super) struct Frame {
    layout: Rc<Layout>,
    scroll: Pixels,
    caret: Option<Point<Pixels>>,
    selection: Vec<Bounds<Pixels>>,
}

impl Element for AreaElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = self.height.into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let style = window.text_style();
        let typography = Typography {
            font: style.font(),
            size: style.font_size.to_pixels(window.rem_size()),
            color: style.color,
            line_height: window.line_height(),
        };
        self.input.update(cx, |input, _| {
            let layout = input.area_layout(bounds.size.width, typography, window);
            let cursor = input.cursor_offset();
            let area = input.multiline.as_mut().unwrap();
            let caret = if input.content.is_empty() {
                point(px(0.), px(0.))
            } else {
                layout.caret(cursor, area.affinity)
            };
            let height = layout.typography.line_height;
            if area.follow_caret {
                area.scroll = area
                    .scroll
                    .min(caret.y)
                    .max(caret.y + height - bounds.size.height);
                area.follow_caret = false;
            }
            area.scroll = area.scroll.clamp(px(0.), layout.max_scroll(bounds));
            input.last_bounds = Some(bounds);
            let selection = if input.selected_range.is_empty() {
                Vec::new()
            } else {
                layout.selection(
                    input.selected_range.clone(),
                    area.scroll..area.scroll + bounds.size.height,
                )
            };
            Frame {
                layout,
                scroll: area.scroll,
                selection,
                caret: input.selected_range.is_empty().then_some(caret),
            }
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let input = self.input.read(cx);
        let focus = input.focus_handle.clone();
        let primary = input.palette.primary;
        let line = input.palette.line_strong;
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let origin = bounds.origin - point(px(0.), frame.scroll);
        let height = frame.layout.typography.line_height;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for rect in &frame.selection {
                window.paint_quad(fill(
                    Bounds::new(origin + rect.origin, rect.size),
                    rgba((primary << 8) | 77),
                ));
            }
            let first = frame
                .layout
                .paragraphs
                .partition_point(|p| p.bottom <= frame.scroll);
            for paragraph in frame.layout.paragraphs[first..]
                .iter()
                .take_while(|p| p.top < frame.scroll + bounds.size.height)
            {
                let _ = paragraph.line.paint(
                    origin + point(px(0.), paragraph.top),
                    height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if let Some(caret) = frame.caret.filter(|_| focus.is_focused(window)) {
                window.paint_quad(fill(
                    Bounds::new(origin + caret, size(px(2.), height)),
                    rgb(primary),
                ));
            }
            let max_scroll = frame.layout.max_scroll(bounds);
            if max_scroll > px(0.) {
                let thumb =
                    (bounds.size.height * (bounds.size.height / frame.layout.height)).max(px(16.));
                let top = (bounds.size.height - thumb) * (frame.scroll / max_scroll);
                window.paint_quad(fill(
                    Bounds::new(
                        point(bounds.right() - px(3.), bounds.top() + top),
                        size(px(3.), thumb),
                    ),
                    rgb(line),
                ));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{hard_lines, snap_caret};

    #[test]
    fn visual_navigation_does_not_split_grapheme_clusters() {
        let input = "مِ👩‍💻b";
        assert_eq!(snap_caret(input, "م".len()), 0);
        assert_eq!(snap_caret(input, "مِ👩".len()), "مِ".len());
        assert_eq!(snap_caret(input, "مِ👩‍💻".len()), "مِ👩‍💻".len());
        assert_eq!(snap_caret(input, input.len() + 50), input.len());
    }

    #[test]
    fn hard_line_offsets_keep_mixed_endings_and_empty_rows() {
        let input = "الف\r\n\nA\rژ\n";
        let rows = hard_lines(input).collect::<Vec<_>>();
        assert_eq!(rows, [0..6, 8..8, 9..10, 11..13, 14..14]);
        assert_eq!(
            rows.iter().map(|r| &input[r.clone()]).collect::<Vec<_>>(),
            ["الف", "", "A", "ژ", ""]
        );
        assert_eq!(hard_lines("").collect::<Vec<_>>(), [0..0]);
    }
}
