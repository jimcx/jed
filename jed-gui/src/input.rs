//! The input method: gpui's `EntityInputHandler` over the active text tab. Ranges are UTF-16
//! code units of the whole document (`pos::byte_to_utf16` / `utf16_to_byte`). Text with nothing
//! marked is typed like keys (`App::ime_type`), so completion, auto-close pairs and an open
//! prompt or palette see it; a composition replaces its marked range through `App::ime_replace`,
//! which edits the buffer the same way as any command (`Buffer::edit`).

use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, size};
use jed::gui::pos::{self, ByteIdx};

use crate::root::{Marked, Root};

impl Root {
    /// The byte range of UTF-16 `range` in the active buffer.
    fn bytes_of(&self, range: &Range<usize>) -> Option<(ByteIdx, ByteIdx)> {
        let rope = &self.app.active_buffer()?.rope;
        let start = pos::utf16_to_byte(rope, ByteIdx(0), range.start);
        let end = pos::utf16_to_byte(rope, start, range.end.saturating_sub(range.start));
        Some((start, end))
    }

    /// The UTF-16 range of bytes `a..b` in the active buffer.
    fn utf16_of(&self, (a, b): (ByteIdx, ByteIdx)) -> Option<Range<usize>> {
        let rope = &self.app.active_buffer()?.rope;
        let start = pos::byte_to_utf16(rope, ByteIdx(0), a);
        Some(start..start + pos::byte_to_utf16(rope, a, b))
    }

    /// The marked range, unless an edit from elsewhere has made it stale.
    pub fn marked_range(&self) -> Option<(ByteIdx, ByteIdx)> {
        let marked = self.marked.as_ref()?;
        (self.app.active_buffer()?.revision() == marked.revision).then_some(marked.range)
    }

    /// Remembers the text an input method just put at `range` as marked.
    fn mark(&mut self, range: Option<(ByteIdx, ByteIdx)>) {
        let revision = self.app.active_buffer().map(|b| b.revision());
        self.marked = range.zip(revision).map(|(range, revision)| Marked { range, revision });
    }

    fn text_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.note_input();
        window.notify_text_input_changed(&self.focus);
        self.turn(cx);
    }
}

impl EntityInputHandler for Root {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let (a, b) = self.bytes_of(&range)?;
        *actual = self.utf16_of((a, b));
        Some(self.app.active_buffer()?.rope.slice(a.0..b.0).to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (anchor, head) = self.app.ime_selection()?;
        Some(UTF16Selection {
            range: self.utf16_of((anchor.min(head), anchor.max(head)))?,
            reversed: head < anchor,
        })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.utf16_of(self.marked_range()?)
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = range
            .as_ref()
            .and_then(|r| self.bytes_of(r))
            .or_else(|| self.marked_range());
        self.marked = None;
        // A range of the buffer when the editor takes text; otherwise (nothing targeted, or a
        // prompt / palette / field has the keyboard) typing: as keys. A read-only buffer's
        // keys edit nothing.
        let replaced = target.is_some() && self.app.ime_replace(target, text, None).is_some();
        if !replaced {
            self.app.ime_type(text);
        }
        self.text_changed(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = range
            .as_ref()
            .and_then(|r| self.bytes_of(r))
            .or_else(|| self.marked_range());
        let select = selected.map(|r| (r.start, r.end));
        let placed = self.app.ime_replace(target, text, select);
        self.mark(placed.filter(|_| !text.is_empty()));
        self.text_changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let frame = self.frame.clone()?;
        let (start, end) = self.bytes_of(&range)?;
        let (cols, rows) = (frame.grid.text_cols, frame.grid.rows);
        let cell = self.app.editor_cell_of(start, rows, cols).or(frame.cursor)?;
        let width = self.app.editor_cells_between(start, end).clamp(1, cols.max(1));
        let at = frame.text_cell_origin(cell.0, cell.1);
        Some(Bounds::new(
            at,
            size(frame.metrics.advance * width.max(1) as f32, frame.metrics.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let frame = self.frame.clone()?;
        let (x, y) = frame.cell_at(p);
        let at = self.app.editor_byte_at(frame.grid, x, y)?;
        Some(self.utf16_of((at, at))?.start)
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        let rope = &self.app.active_buffer()?.rope;
        Some(pos::byte_to_utf16(rope, ByteIdx(0), ByteIdx(rope.len())))
    }
}
