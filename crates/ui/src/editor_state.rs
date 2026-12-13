//! Paragraph widgets must not retain text and undo histories after scrolling or closure.
use egui::{Context, Id, text_edit::TextEditState};
use scrupulous_studio_doc::Id as ParagraphId;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct EditorStates {
    document: Option<ParagraphId>,
    reset: bool,
    frame: u64,
    paragraphs: HashMap<ParagraphId, u64>,
}

impl EditorStates {
    pub(crate) fn reset(&mut self) {
        self.reset = true;
    }

    pub(crate) fn sync(&mut self, ctx: &Context, document: ParagraphId) {
        if self.reset || self.document != Some(document) {
            ctx.data_mut(|data| {
                for &paragraph in self.paragraphs.keys() {
                    data.remove::<TextEditState>(Id::unique(("paragraph", paragraph)));
                }
            });
            self.paragraphs = HashMap::new();
            self.document = Some(document);
            self.reset = false;
        }
    }

    pub(crate) fn begin_frame(&mut self, ctx: &Context, document: ParagraphId) {
        self.sync(ctx, document);
        self.frame = self.frame.wrapping_add(1);
    }

    pub(crate) fn visit(&mut self, paragraph: ParagraphId) {
        self.paragraphs.insert(paragraph, self.frame);
    }

    pub(crate) fn finish_frame(&mut self, ctx: &Context, keep: &[ParagraphId]) {
        // Keep the active selection/caret even if it is outside the viewport.
        ctx.data_mut(|data| {
            self.paragraphs.retain(|&paragraph, used| {
                if *used == self.frame || keep.contains(&paragraph) {
                    true
                } else {
                    data.remove::<TextEditState>(Id::unique(("paragraph", paragraph)));
                    false
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_evicts_inactive_states_and_switching_releases_selection_state() {
        let ctx = Context::default();
        let mut states = EditorStates::default();
        for paragraph in 1..=1000 {
            states.begin_frame(&ctx, 1);
            states.visit(paragraph);
            TextEditState::default().store(&ctx, Id::unique(("paragraph", paragraph)));
            states.finish_frame(&ctx, &[1]);
            assert!(states.paragraphs.len() <= 2);
        }
        assert!(TextEditState::load(&ctx, Id::unique(("paragraph", 1_u64))).is_some());
        assert!(TextEditState::load(&ctx, Id::unique(("paragraph", 999_u64))).is_none());
        states.begin_frame(&ctx, 2);
        assert!(states.paragraphs.is_empty());
        assert!(TextEditState::load(&ctx, Id::unique(("paragraph", 1_u64))).is_none());
        assert!(TextEditState::load(&ctx, Id::unique(("paragraph", 1000_u64))).is_none());

        states.visit(1);
        TextEditState::default().store(&ctx, Id::unique(("paragraph", 1_u64)));
        // Replacing a session can reuse the same document and paragraph identifiers.
        states.reset();
        states.sync(&ctx, 2);
        assert!(TextEditState::load(&ctx, Id::unique(("paragraph", 1_u64))).is_none());
    }
}
