//! Per-screenplay controls and short, task-specific preparation steps.
use super::WritingTask;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(super) enum Mode {
    Fast,
    #[default]
    Balanced,
    Deep,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
pub(super) struct Settings {
    pub mode: Mode,
    // None selects a compact automatic budget, zero disables native thinking.
    pub native_tokens: Option<u16>,
}

impl Settings {
    pub fn applies(self, task: WritingTask) -> bool {
        self.mode != Mode::Fast
            && matches!(
                task,
                WritingTask::Draft | WritingTask::FromPlan | WritingTask::Revise
            )
    }

    pub fn deep(self, task: WritingTask) -> bool {
        self.applies(task) && self.mode == Mode::Deep
    }

    fn automatic_budget(self) -> u16 {
        match self.mode {
            Mode::Fast => 0,
            Mode::Balanced => 128,
            Mode::Deep => 384,
        }
    }

    pub fn budget(self) -> usize {
        if self.mode == Mode::Fast {
            return 0;
        }
        usize::from(
            self.native_tokens
                .unwrap_or_else(|| self.automatic_budget())
                .min(1024),
        )
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        ui.strong("Enhanced Reasoning").on_hover_text(
            "Applies to Draft new scene, Write scene from outline and Revise scene.",
        );
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Fast, "Fast");
            ui.selectable_value(&mut self.mode, Mode::Balanced, "Balanced");
            ui.selectable_value(&mut self.mode, Mode::Deep, "Deep");
        });
        ui.small(match self.mode {
            Mode::Fast => "Draft or revise directly.",
            Mode::Balanced => "Plan the scene or edits before writing.",
            Mode::Deep => "Analyze, plan, draft, critique and rewrite. Includes Second Pass.",
        });
        if self.mode != Mode::Fast {
            let auto = self.automatic_budget();
            let label = |value| match value {
                None => format!("Auto ({auto})"),
                Some(0) => "Off".to_owned(),
                Some(n) => format!("{n} tokens"),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label("Native thinking").on_hover_text(
                    "Maximum thinking tokens during preparation on compatible models. Lower budgets are faster. Off keeps structured planning.",
                );
                egui::ComboBox::from_id_salt("native-thinking-budget")
                    .selected_text(label(self.native_tokens))
                    .show_ui(ui, |ui| {
                        for value in [None, Some(0), Some(128), Some(256), Some(512), Some(1024)] {
                            ui.selectable_value(&mut self.native_tokens, value, label(value));
                        }
                    });
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(super) enum Phase {
    Thinking,
    Analyzing,
    Planning,
    Writing,
    Critiquing,
    Rewriting,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Thinking => "Thinking on this device…",
            Self::Analyzing => "Checking intent and continuity…",
            Self::Planning => "Planning the scene…",
            Self::Writing => "Writing on this device…",
            Self::Critiquing => "Checking the draft against the brief…",
            Self::Rewriting => "Rewriting the scene…",
        }
    }
}

pub(super) const NOTES_GRAMMAR: &str = r#"
analysis ::= "Intent: " note "\nContinuity: " note "\nOutcome: " note
beats ::= "Opening: " note "\nTurn: " note "\nEnding: " note
edits ::= "Change: " note "\nKeep: " note "\nCheck: " note
critique ::= "Brief: " note "\nContinuity: " note "\nFix: " note
note ::= [^\x00-\x20] [^\x00-\x1f]*
"#;

pub(super) const ANALYZE: &str = "Read the brief and any screenplay evidence. Produce three short continuity notes in the writer's language. Intent: requested change, constraints and tone. Continuity: exact names, relationships, who knows what and where objects are. Outcome: what must be true at the end. Keep unknowns open. One sentence each. No screenplay records.";
pub(super) const CRITIQUE: &str = "Edit the draft against the original brief. One short sentence per field. Brief: check the requested action and ending. Continuity: check names, motives, knowledge, props and any fixed beats. Fix: give the most important concrete correction, including any cliché, repeated exchange or on-the-nose dialogue. Preserve what already works. No screenplay records.";

pub(super) fn plan(task: WritingTask) -> &'static str {
    match task {
        WritingTask::Revise => {
            "Plan only the requested edits to this scene. Change: identify the exact line or beat and how to adjust it. Keep: name the passages, voice and facts to preserve. Check: identify a continuity risk to verify. One short sentence each. No screenplay records."
        }
        WritingTask::FromPlan => {
            "Condense the supplied scene mapping into three playable beats. Opening: first visible attempt. Turn: show the obstacle forcing a new tactic. Ending: enact the mapped reaction and exit state. Use the writer's language. One short sentence each. No screenplay records."
        }
        _ => {
            "Sketch three linked beats for ONE new scene in the requested language. Honor the brief above all else. Invent missing details only as needed. One short sentence each. Opening: name who wants what and their first visible move. Turn: show the resistance or surprise that forces a different tactic. Ending: give the resulting choice and a concrete final image or line. Respect any required ending. No screenplay records."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_controls_show_the_active_native_budget_only_when_applicable() {
        let ctx = egui::Context::default();
        for (mode, budget) in [
            (Mode::Fast, None),
            (Mode::Balanced, Some("Auto (128)")),
            (Mode::Deep, Some("Auto (384)")),
        ] {
            let mut settings = Settings {
                mode,
                ..Default::default()
            };
            let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| settings.show(ui));
            frame.textures_delta.clear();
            let visible = |label: &str| {
                frame.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label)
            })
            };
            for label in ["Enhanced Reasoning", "Fast", "Balanced", "Deep"] {
                assert!(visible(label), "Missing {label} in {mode:?}");
            }
            assert_eq!(visible("Native thinking"), budget.is_some());
            if let Some(label) = budget {
                assert!(visible(label), "Missing {label} in {mode:?}");
            }
        }
    }

    #[test]
    fn automatic_budgets_are_bounded_and_fast_never_thinks() {
        let mut settings = Settings::default();
        assert_eq!(settings.mode, Mode::Balanced);
        assert_eq!(settings.budget(), 128);
        settings.mode = Mode::Deep;
        assert_eq!(settings.budget(), 384);
        settings.native_tokens = Some(0);
        assert_eq!(settings.budget(), 0);
        assert!(settings.deep(WritingTask::Draft));
        settings.native_tokens = Some(u16::MAX);
        assert_eq!(settings.budget(), 1024);
        settings.mode = Mode::Fast;
        assert_eq!(settings.budget(), 0);
        assert!(!settings.applies(WritingTask::Draft));
    }

    #[test]
    fn only_full_scene_tasks_enable_automatic_review() {
        let settings = Settings {
            mode: Mode::Deep,
            ..Default::default()
        };
        for task in [
            WritingTask::Draft,
            WritingTask::Revise,
            WritingTask::FromPlan,
        ] {
            assert!(settings.deep(task));
        }
        for task in [
            WritingTask::Brainstorm,
            WritingTask::Plan,
            WritingTask::PolishAction,
            WritingTask::PolishDialogue,
        ] {
            assert!(!settings.applies(task));
            assert!(!settings.deep(task));
        }
    }
}
