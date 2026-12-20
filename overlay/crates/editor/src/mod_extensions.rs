//! Native primitives for the Jeg host. Only pass authorized editor operations here.
use crate::{
    ChunkRenderer, ChunkRendererContext, Editor,
    display_map::ChunkRendererId,
    inlays::{Inlay, InlayContent},
};
use gpui::{AnyElement, Context, Window};
use multi_buffer::{MultiBufferOffset, MultiBufferSnapshot};
use project::InlayId;
use std::{ops::Range, sync::Arc};
use text::Bias;

pub struct TextClick {
    pub offset: usize,
    pub version: usize,
    pub position: gpui::Point<gpui::Pixels>,
}

impl gpui::EventEmitter<TextClick> for Editor {}

pub struct Decoration {
    pub offset: usize,
    pub end: Option<usize>,
    pub render: Arc<dyn Send + Sync + Fn(&mut ChunkRendererContext) -> AnyElement>,
}

/// Keep one handle per editor, mod instance and namespace. Clear on teardown.
#[derive(Default)]
pub struct Decorations(Vec<InlayId>);

fn valid(snapshot: &MultiBufferSnapshot, offset: usize) -> bool {
    let offset = MultiBufferOffset(offset);
    offset <= snapshot.len() && snapshot.clip_offset(offset, Bias::Left) == offset
}

impl Editor {
    pub fn replace_mod_decorations(
        &mut self,
        previous: &mut Decorations,
        version: usize,
        widgets: Vec<Decoration>,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        let snapshot = self.buffer().read(cx).snapshot(cx);
        if !snapshot.is_singleton() || snapshot.edit_count() != version {
            return Err("stale or unsupported editor");
        }
        if widgets.len() > 512
            || widgets.iter().any(|w| {
                !valid(&snapshot, w.offset)
                    || w.end
                        .is_some_and(|end| end <= w.offset || !valid(&snapshot, end))
            })
        {
            return Err("invalid decoration batch");
        }
        let mut ids = Vec::with_capacity(widgets.len());
        let mut inlays = Vec::with_capacity(widgets.len());
        for widget in widgets {
            let id = InlayId::Color(util::post_inc(&mut self.next_color_inlay_id));
            ids.push(id);
            let offset = MultiBufferOffset(widget.offset);
            let position = snapshot.anchor_before(offset);
            inlays.push(Inlay {
                id,
                position,
                content: InlayContent::Widget(ChunkRenderer {
                    id: ChunkRendererId::Inlay(id),
                    render: widget.render,
                    constrain_width: false,
                    measured_width: None,
                }),
            });
        }
        self.splice_inlays(&previous.0, inlays, cx);
        previous.0 = ids;
        Ok(())
    }

    pub fn clear_mod_decorations(&mut self, previous: &mut Decorations, cx: &mut Context<Self>) {
        if !previous.0.is_empty() {
            self.splice_inlays(&previous.0, Vec::new(), cx);
            previous.0.clear();
        }
    }

    pub fn apply_mod_edits(
        &mut self,
        version: usize,
        edits: Vec<(Range<usize>, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if self.read_only(cx) {
            return Err("read-only editor");
        }
        let snapshot = self.buffer().read(cx).snapshot(cx);
        if !snapshot.is_singleton() || snapshot.edit_count() != version {
            return Err("stale or unsupported editor");
        }
        let mut end = 0;
        let mut batch = Vec::new();
        for (range, replacement) in edits {
            if range.start < end
                || range.start > range.end
                || !valid(&snapshot, range.start)
                || !valid(&snapshot, range.end)
            {
                return Err("invalid or overlapping edit");
            }
            end = range.end;
            batch.push((
                MultiBufferOffset(range.start)..MultiBufferOffset(range.end),
                replacement,
            ));
        }
        // Keep one Apply independent from adjacent typing.
        self.finalize_last_transaction(cx);
        self.transact(window, cx, |editor, _, cx| editor.edit(batch, cx));
        self.finalize_last_transaction(cx);
        Ok(())
    }
}

impl Editor {
    pub fn mod_visible_text(&self, cx: &mut gpui::App) -> Option<(usize, usize, String)> {
        let display = self.display_snapshot(cx);
        let snapshot = display.buffer_snapshot();
        if !snapshot.is_singleton() {
            return None;
        }
        let range = self.multi_buffer_visible_range(&display, cx);
        let start = snapshot.point_to_offset(range.start);
        let end = snapshot.point_to_offset(range.end);
        if end.0.saturating_sub(start.0) > 65536 {
            return None;
        }
        Some((
            snapshot.edit_count(),
            start.0,
            snapshot.text_for_range(start..end).collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Editor, editor_tests::init_test};
    use gpui::{IntoElement as _, TestAppContext};

    #[gpui::test]
    async fn guarded_edits(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let (editor, cx) = cx.add_window_view(Editor::single_line);
        editor.update_in(cx, |editor, window, cx| {
            editor.set_text("é#fff", window, cx);
            let version = editor.buffer().read(cx).snapshot(cx).edit_count();
            editor.set_read_only(true);
            assert!(
                editor
                    .apply_mod_edits(version, vec![(2..6, String::new())], window, cx)
                    .is_err()
            );
            editor.set_read_only(false);
            for range in [1..2, 2..7] {
                assert!(
                    editor
                        .apply_mod_edits(version, vec![(range, String::new())], window, cx)
                        .is_err()
                );
            }
            editor
                .apply_mod_edits(version, vec![(2..6, "#000".into())], window, cx)
                .unwrap();
            assert!(
                editor
                    .apply_mod_edits(version, vec![(2..6, "#aaa".into())], window, cx)
                    .is_err()
            );
            assert_eq!(editor.display_text(cx), "é#000");
            editor.undo(&crate::Undo, window, cx);
            assert_eq!(editor.display_text(cx), "é#fff");
            editor.redo(&crate::Redo, window, cx);
            assert_eq!(editor.display_text(cx), "é#000");
        });
    }

    #[gpui::test]
    async fn markdown_source_swatch(cx: &mut TestAppContext) {
        use super::*;
        init_test(cx, |_| {});
        let (editor, cx) = cx.add_window_view(Editor::multi_line);
        editor.update_in(cx, |editor, window, cx| {
            let source = "```css\n.a {\n  color: #ffffff;\n}\n```";
            editor.set_text(source, window, cx);
            editor.set_visible_line_count(12., window, cx);
            let (version, start, text) = editor.mod_visible_text(cx).unwrap();
            assert_eq!((start, text.as_str()), (0, source));
            let offset = source.find('#').unwrap();
            let anchor = editor
                .buffer()
                .read(cx)
                .snapshot(cx)
                .anchor_before(MultiBufferOffset(offset));
            let lsp = Inlay::color(777, anchor, gpui::rgba(0xffffffff));
            let mut ids = Decorations::default();
            let swatch = || Decoration {
                offset,
                end: Some(offset + 7),
                render: Arc::new(|_| gpui::div().into_any_element()),
            };
            for provider_first in [true, false] {
                if provider_first {
                    editor.splice_inlays(&[], vec![lsp.clone()], cx);
                }
                editor
                    .replace_mod_decorations(&mut ids, version, vec![swatch()], cx)
                    .unwrap();
                if !provider_first {
                    editor.splice_inlays(&[], vec![lsp.clone()], cx);
                }
                assert_eq!(editor.text(cx), source);
                assert_eq!(editor.display_text(cx), source.replace('#', "◼#"));
                assert_eq!(editor.all_inlays(cx)[0].id, ids.0[0]);
                editor.clear_mod_decorations(&mut ids, cx);
                assert_eq!(editor.all_inlays(cx)[0].id, lsp.id);
                editor.splice_inlays(&[lsp.id], vec![], cx);
                assert_eq!(editor.display_text(cx), source);
            }
        });
    }
}
