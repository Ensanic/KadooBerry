// SPDX-License-Identifier: Apache-2.0
// Adapted from zed-industries/gpui crates/gpui/examples/input.rs at the pinned revision.
// See LICENSE-GPUI-EXAMPLE for the upstream license.

mod multiline;

use std::ops::Range;

use multiline::{AreaElement, EditArea, snap_caret};

use gpui::{
    App, Bounds, ClipboardItem, ClipboardKind, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, Font, GlobalElementId,
    Hsla, KeyBinding, LayoutId, LineLayout, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PaintQuad, Pixels, Point, ShapedLine, SharedString, Style, TextRun,
    UTF16Selection, UnderlineStyle, Window, WrapAffinity, actions, black, div, fill, point,
    prelude::*, px, relative, rgb, rgba, size,
};
use unicode_segmentation::*;

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Up,
        Down,
        SelectUp,
        SelectDown,
        Newline,
        DocumentStart,
        DocumentEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        Home,
        End,
        SelectHome,
        SelectEnd,
        Paste,
        Cut,
        Copy,
    ]
);

#[cfg(target_os = "macos")]
actions!(text_input, [ShowCharacterPalette]);

pub struct TextInput {
    palette: super::Palette,
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<InputLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    secret: bool,
    multiline: Option<EditArea>,
}

pub struct TextChanged;
impl gpui::EventEmitter<TextChanged> for TextInput {}

struct InputLine {
    shaped: ShapedLine,
    font: Font,
}

impl TextInput {
    pub fn new(
        placeholder: SharedString,
        content: SharedString,
        palette: super::Palette,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            palette,
            focus_handle: cx.focus_handle(),
            placeholder,
            content,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            secret: false,
            multiline: None,
        }
    }

    pub fn secret(mut self) -> Self {
        self.secret = true;
        self.multiline = None;
        self
    }

    pub fn multiline(mut self) -> Self {
        if !self.secret {
            self.multiline = Some(EditArea::default());
        }
        self
    }

    pub fn read_only_multiline(self, select_on_click: bool) -> Self {
        let mut input = self.multiline();
        if let Some(area) = &mut input.multiline {
            area.read_only = true;
            area.select_on_click = select_on_click;
        }
        input
    }

    fn is_read_only(&self) -> bool {
        self.multiline.as_ref().is_some_and(|area| area.read_only)
    }

    fn display(&self) -> SharedString {
        if self.secret {
            return "•".repeat(self.content.chars().count()).into();
        }
        self.content.clone()
    }

    fn display_offset(&self, offset: usize) -> usize {
        if self.secret {
            self.content[..offset].chars().count() * '•'.len_utf8()
        } else {
            offset
        }
    }

    fn content_offset(&self, offset: usize) -> usize {
        if self.secret {
            self.content
                .char_indices()
                .nth(offset / '•'.len_utf8())
                .map_or(self.content.len(), |(offset, _)| offset)
        } else {
            offset.min(self.content.len())
        }
    }

    pub fn value(&self) -> &str {
        &self.content
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_value("".into(), cx);
    }

    pub fn set_value(&mut self, value: SharedString, cx: &mut Context<Self>) {
        let changed = self.content != value;
        self.content = value;
        self.selected_range = 0..0;
        self.marked_range = None;
        self.selection_reversed = false;
        if let Some(area) = &mut self.multiline {
            area.reset_layout();
        }
        if changed {
            cx.emit(TextChanged);
        }
        cx.notify();
    }

    pub fn appearance(&mut self, palette: super::Palette, placeholder: SharedString) {
        self.palette = palette;
        self.placeholder = placeholder;
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.row_edge(false, false, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.row_edge(true, false, window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        self.row_edge(false, true, window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.row_edge(true, true, window, cx);
    }

    fn row_edge(&mut self, end: bool, select: bool, window: &Window, cx: &mut Context<Self>) {
        let (offset, affinity) = self
            .multiline
            .as_ref()
            .and_then(|area| area.row_edge(self.cursor_offset(), end))
            .unwrap_or((
                if end { self.content.len() } else { 0 },
                WrapAffinity::Downstream,
            ));
        let offset = snap_caret(&self.content, offset);
        if select {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
        if let Some(area) = &mut self.multiline {
            area.set_affinity(affinity);
        }
    }

    fn document_start(&mut self, _: &DocumentStart, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn document_end(&mut self, _: &DocumentEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn select_document_start(
        &mut self,
        _: &SelectDocumentStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(0, window, cx);
    }

    fn select_document_end(
        &mut self,
        _: &SelectDocumentEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.content.len(), window, cx);
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(-1, false, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(1, false, window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(-1, true, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(1, true, window, cx);
    }

    fn vertical(&mut self, delta: i8, select: bool, window: &Window, cx: &mut Context<Self>) {
        let cursor = self.cursor_offset();
        let Some((offset, affinity, x)) = self
            .multiline
            .as_mut()
            .and_then(|area| area.vertical_target(cursor, delta))
        else {
            return;
        };
        let offset = snap_caret(&self.content, offset);
        if select {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
        if let Some(area) = &mut self.multiline {
            area.set_affinity(affinity);
            area.set_preferred_x(x);
        }
    }

    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        if self.multiline.is_some() {
            self.replace_text_in_range(None, "\n", window, cx);
        }
    }

    fn reveal_caret(&mut self) {
        if let Some(area) = &mut self.multiline {
            area.reveal();
        }
    }

    fn scroll_area(&mut self, event: &gpui::ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let (Some(area), Some(bounds)) = (&mut self.multiline, self.last_bounds)
            && area.scroll(event, bounds)
        {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_read_only() {
            return;
        }
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_read_only() {
            return;
        }
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let select_on_click = self
            .multiline
            .as_ref()
            .is_some_and(|area| area.select_on_click);
        if self.multiline.is_some()
            && !select_on_click
            && self.last_bounds.is_some_and(|bounds| {
                event.position.x >= bounds.right() - px(1.)
                    && event.position.y >= bounds.bottom() - px(4.)
            })
        {
            return;
        }
        if select_on_click {
            self.select_all(&SelectAll, window, cx);
            return;
        }
        self.is_selecting = true;
        if !self.is_read_only() {
            window.request_virtual_keyboard();
        }

        self.point_selection(event.position, event.modifiers.shift, window, cx);
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.point_selection(event.position, true, window, cx);
        }
    }

    #[cfg(target_os = "macos")]
    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_read_only() {
            return;
        }
        if let Some(text) = cx
            .read_clipboard(ClipboardKind::Standard)
            .and_then(|item| item.text())
        {
            if self.multiline.is_some() {
                self.replace_text_in_range(None, &text, window, cx);
            } else if !self.secret || !text.contains(['\r', '\n']) {
                self.replace_text_in_range(None, &text.replace(['\r', '\n'], " "), window, cx);
            }
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.secret && !self.selected_range.is_empty() {
            cx.write_clipboard(
                ClipboardKind::Standard,
                ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()),
            );
        }
    }
    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.secret && !self.is_read_only() && !self.selected_range.is_empty() {
            cx.write_clipboard(
                ClipboardKind::Standard,
                ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()),
            );
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.reveal_caret();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn point_selection(
        &mut self,
        position: Point<Pixels>,
        select: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (offset, affinity) = self.area_hit(position).unwrap_or_else(|| {
            (
                self.index_for_mouse_position(position),
                WrapAffinity::Downstream,
            )
        });
        if select {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
        if let Some(area) = &mut self.multiline {
            area.set_affinity(affinity);
        }
    }

    fn area_hit(&self, position: Point<Pixels>) -> Option<(usize, WrapAffinity)> {
        let bounds = self.last_bounds?;
        let (offset, affinity) = self.multiline.as_ref()?.hit(position - bounds.origin)?;
        Some((snap_caret(&self.content, offset), affinity))
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }

        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        self.content_offset(line.shaped.closest_index_for_x(position.x - bounds.left()))
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.reveal_caret();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;

        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }

        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;

        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }

        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn replace_buffer(&mut self, range: &Range<usize>, text: &str) -> bool {
        if &self.content[range.clone()] == text {
            return false;
        }
        self.content =
            (self.content[..range.start].to_owned() + text + &self.content[range.end..]).into();
        true
    }

    fn text_runs(&self, len: usize, font: Font, color: Hsla) -> Vec<TextRun> {
        let run = TextRun {
            len,
            font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        if self.secret || self.content.is_empty() {
            return vec![run];
        }
        let Some(marked_range) = &self.marked_range else {
            return vec![run];
        };
        [
            TextRun {
                len: marked_range.start,
                ..run.clone()
            },
            TextRun {
                len: marked_range.end - marked_range.start,
                underline: Some(UnderlineStyle {
                    color: Some(color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                ..run.clone()
            },
            TextRun {
                len: len - marked_range.end,
                ..run
            },
        ]
        .into_iter()
        .filter(|run| run.len > 0)
        .collect()
    }
}

impl EntityInputHandler for TextInput {
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        !self.is_read_only()
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        if self.secret {
            Some("•".repeat(self.content[range].encode_utf16().count()))
        } else {
            Some(self.content[range].to_string())
        }
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        self.reveal_caret();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        self.reveal_caret();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_read_only() {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        let changed = self.replace_buffer(&range, new_text);
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        self.reveal_caret();
        window.notify_text_input_changed(&self.focus_handle);
        if changed {
            cx.emit(TextChanged);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_read_only() {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        let changed = self.replace_buffer(&range, new_text);
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;

        self.reveal_caret();
        window.notify_text_input_changed(&self.focus_handle);
        if changed {
            cx.emit(TextChanged);
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if self.multiline.is_some() {
            let range = self.range_from_utf16(&range_utf16);
            return self.area_bounds(range, bounds, window).into_iter().next();
        }
        if self.content.is_empty() {
            return Some(Bounds::new(bounds.origin, size(px(0.), bounds.size.height)));
        }

        let InputLine { shaped, font } = self.last_layout.as_ref()?;
        // An IME can request bounds after changing the text, before the next paint.
        let refreshed_layout;
        let display = self.display();
        let layout: &LineLayout = if shaped.text == display {
            shaped
        } else {
            let runs = self.text_runs(display.len(), font.clone(), black());
            refreshed_layout =
                window
                    .text_system()
                    .layout_line(display, shaped.font_size, &runs, None);
            &refreshed_layout
        };
        let range = self.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(
                bounds.left() + layout.x_for_index(self.display_offset(range.start)),
                bounds.top(),
            ),
            point(
                bounds.left() + layout.x_for_index(self.display_offset(range.end)),
                bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        if self.multiline.is_some() {
            let range = self.range_from_utf16(&range_utf16);
            return self.area_bounds(range, bounds, window);
        }
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        if self.multiline.is_some() {
            self.last_bounds?.localize(&point)?;
            let (offset, _) = self.area_hit(point)?;
            return Some(self.offset_to_utf16(offset));
        }
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = &self.last_layout.as_ref()?.shaped;

        if last_layout.text != self.display() {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x);
        Some(self.offset_to_utf16(self.content_offset(utf8_index)))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    line: Option<InputLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.display();
        let selected_range = input.display_offset(input.selected_range.start)
            ..input.display_offset(input.selected_range.end);
        let cursor = input.display_offset(input.cursor_offset());
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (
                input.placeholder.clone(),
                rgba((input.palette.muted << 8) | 204).into(),
            )
        } else {
            (content, style.color)
        };

        let font = style.font();
        let runs = input.text_runs(display_text.len(), font.clone(), text_color);
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let cursor_pos = line.x_for_index(cursor);
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_pos, bounds.top()),
                        size(px(2.), bounds.bottom() - bounds.top()),
                    ),
                    rgb(input.palette.primary),
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            bounds.left() + line.x_for_index(selected_range.start),
                            bounds.top(),
                        ),
                        point(
                            bounds.left() + line.x_for_index(selected_range.end),
                            bounds.bottom(),
                        ),
                    ),
                    rgba((input.palette.primary << 8) | 77),
                )),
                None,
            )
        };
        PrepaintState {
            line: Some(InputLine { shaped: line, font }),
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection)
        }
        let layout = prepaint.line.take().unwrap();
        layout
            .shaped
            .paint(
                bounds.origin,
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            )
            .unwrap();

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(layout);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let multiline_height = self.multiline.as_ref().map(|area| area.height);
        let multiline = multiline_height.is_some();
        let select_on_click = self
            .multiline
            .as_ref()
            .is_some_and(|area| area.select_on_click);
        let input = div()
            .id("field")
            .flex()
            .tab_stop(true)
            .hover(move |style| style.border_color(rgb(palette.line_strong)))
            .focus(move |style| {
                style
                    .border_color(rgb(palette.primary))
                    .shadow(vec![super::shadow(0., 0., 4., (palette.primary << 8) | 46)])
            })
            .key_context(if multiline {
                "TextInput Multiline"
            } else {
                "TextInput"
            })
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .when(multiline, |input| {
                input
                    .on_action(cx.listener(Self::select_home))
                    .on_action(cx.listener(Self::select_end))
                    .on_action(cx.listener(Self::up))
                    .on_action(cx.listener(Self::down))
                    .on_action(cx.listener(Self::select_up))
                    .on_action(cx.listener(Self::select_down))
                    .on_action(cx.listener(Self::newline))
                    .on_action(cx.listener(Self::document_start))
                    .on_action(cx.listener(Self::document_end))
                    .on_action(cx.listener(Self::select_document_start))
                    .on_action(cx.listener(Self::select_document_end))
                    .on_scroll(cx.listener(Self::scroll_area))
            });
        #[cfg(target_os = "macos")]
        let input = input.on_action(cx.listener(Self::show_character_palette));
        input
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .bg(rgb(palette.bg))
            .border_1()
            .border_color(rgb(palette.line))
            .rounded(px(super::CONTROL))
            .px(px(12.))
            .w_full()
            .when_some(multiline_height, |input, height| {
                let font_size = if select_on_click { 12. } else { 13.5 };
                input
                    .relative()
                    .items_center()
                    .flex_none()
                    .h(height)
                    .font_family(if cfg!(target_os = "windows") {
                        "Consolas"
                    } else {
                        "monospace"
                    })
                    .line_height(gpui::rems(font_size * 1.55 / 16.))
                    .text_size(gpui::rems(font_size / 16.))
                    .child(div().w_full().overflow_hidden().child(AreaElement {
                        input: cx.entity(),
                        height: height - px(18.),
                    }))
                    .when(!select_on_click, |input| input.child(self.resize_grip(cx)))
            })
            .when(!multiline, |input| {
                input
                    .items_center()
                    .h(px(40.))
                    .line_height(gpui::rems(22.5 / 16.))
                    .text_size(gpui::rems(15. / 16.))
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .child(TextElement { input: cx.entity() }),
                    )
            })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("TextInput")),
        KeyBinding::new("delete", Delete, Some("TextInput")),
        KeyBinding::new("left", Left, Some("TextInput")),
        KeyBinding::new("right", Right, Some("TextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("TextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("TextInput")),
        KeyBinding::new("ctrl-a", SelectAll, Some("TextInput")),
        KeyBinding::new("ctrl-v", Paste, Some("TextInput")),
        KeyBinding::new("ctrl-c", Copy, Some("TextInput")),
        KeyBinding::new("ctrl-x", Cut, Some("TextInput")),
        KeyBinding::new("home", Home, Some("TextInput")),
        KeyBinding::new("end", End, Some("TextInput")),
        KeyBinding::new("up", Up, Some("Multiline")),
        KeyBinding::new("down", Down, Some("Multiline")),
        KeyBinding::new("shift-up", SelectUp, Some("Multiline")),
        KeyBinding::new("shift-down", SelectDown, Some("Multiline")),
        KeyBinding::new("enter", Newline, Some("Multiline")),
        KeyBinding::new("shift-home", SelectHome, Some("Multiline")),
        KeyBinding::new("shift-end", SelectEnd, Some("Multiline")),
        KeyBinding::new("ctrl-home", DocumentStart, Some("Multiline")),
        KeyBinding::new("ctrl-end", DocumentEnd, Some("Multiline")),
        KeyBinding::new("ctrl-shift-home", SelectDocumentStart, Some("Multiline")),
        KeyBinding::new("ctrl-shift-end", SelectDocumentEnd, Some("Multiline")),
    ]);
}
