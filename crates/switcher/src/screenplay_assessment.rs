//! Explainable, heuristic line scores for the repair preview.
use super::{
    camera_direction, label_parts, protected_lines, speaker_name, structural_text, text, transition,
};
use serde::Serialize;

const MAX_ASSESSED_LINES: usize = 10_000;

/// A heuristic support score, not a calibrated probability.
#[derive(Debug, Serialize)]
pub struct ElementScore {
    pub element: &'static str,
    pub score: u8,
    pub evidence: Vec<&'static str>,
}

impl ElementScore {
    fn support(&mut self, score: u8, evidence: &'static str) {
        self.score = self.score.max(score);
        self.evidence.push(evidence);
    }
}

/// Assessment of one original input line. Blank and protected lines have no scores.
#[derive(Debug, Serialize)]
pub struct LineAssessment {
    pub line: usize,
    pub text: String,
    pub suggested: Option<&'static str>,
    pub confidence: &'static str,
    pub scores: Vec<ElementScore>,
    pub context_needed: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct RecoveryPreview {
    #[serde(flatten)]
    pub recovery: super::Recovery,
    pub lines: Vec<LineAssessment>,
    pub total_lines: usize,
    pub assessment_truncated: bool,
}

fn score_line(
    line: &str,
    scene_context: bool,
    cue: bool,
    follows_cue: bool,
    follows_direction: bool,
    continuing_speech: bool,
) -> Vec<ElementScore> {
    let labels = [
        "Action",
        "Character",
        "Dialogue",
        "Parenthetical",
        "Scene Heading",
        "Shot",
        "Transition",
    ];
    let mut scores: Vec<_> = labels
        .into_iter()
        .map(|element| ElementScore {
            element,
            score: 0,
            evidence: Vec::new(),
        })
        .collect();
    let label = label_parts(line);
    let value = label
        .map(|(_, value)| value)
        .filter(|value| !value.is_empty())
        .unwrap_or(line);
    scores[0].support(18, "Default for unmarked descriptive text");
    if text::smart::context::narrative_action(value) {
        scores[0].support(88, "Descriptive action wording or audience narration");
    } else if value.ends_with(['.', '!', '?']) {
        scores[0].support(35, "Complete sentence without a unique element marker");
    }
    if speaker_name(value) {
        scores[1].support(38, "Name or role-shaped line");
    }
    if cue {
        scores[1].support(90, "Cue-shaped line followed by plausible speech");
    }
    if text::smart::context::speech_evidence(value) {
        scores[2].support(42, "Wording resembles spoken language");
        if text::smart::context::dialogue_wording(value) {
            scores[2].support(48, "Recognized conversational wording");
        }
        if follows_cue
            || follows_direction
            || (continuing_speech
                && (value.ends_with(['.', '!', '?', '”', '"'])
                    || text::is_plausible_dialogue(value)))
        {
            scores[2].support(
                92,
                "Speech follows a possible speaker, delivery direction, or speech turn",
            );
        }
    }
    if text::smart::context::delivery_direction(value) {
        scores[3].support(
            if follows_cue || follows_direction {
                92
            } else {
                50
            },
            "Delivery or parenthetical wording",
        );
    }
    if text::is_screenplay_scene_heading(value) || super::repaired_scene(value).is_some() {
        scores[4].support(98, "Scene prefix or recoverable scene heading");
    } else if scene_context && text::smart::context::bare_scene_heading(value) {
        scores[4].support(84, "Generic location and time in screenplay context");
    }
    if camera_direction(value) {
        scores[5].support(96, "Camera direction wording");
    }
    if transition(value) || text::is_screenplay_transition(value) {
        scores[6].support(96, "Transition wording");
    }
    if let Some((kind, _)) = label {
        let element = if kind == "Scene" {
            "Scene Heading"
        } else {
            kind
        };
        if let Some(score) = scores.iter_mut().find(|score| score.element == element) {
            score.support(
                if element == "Action" { 58 } else { 88 },
                "Explicit source label",
            );
        }
    }
    scores.sort_by_key(|score| std::cmp::Reverse(score.score));
    scores
}

fn needed(element: Option<&str>) -> Vec<&'static str> {
    match element {
        Some("Character") => vec!["A following spoken line or repeated use as a speaker cue"],
        Some("Dialogue") => vec!["A preceding character cue or a continuing speech turn"],
        Some("Parenthetical") => vec!["A nearby speaker cue and following dialogue"],
        Some("Shot") => vec!["Camera framing syntax or nearby scene context"],
        Some("Transition") => vec!["A scene boundary or conventional transition punctuation"],
        Some("Scene Heading") => vec!["An interior/exterior prefix and time or location"],
        _ => vec!["A preceding speaker cue, camera marker, or descriptive action around this line"],
    }
}

/// Preview repairs and assess each original line using heuristic evidence.
/// Scores range from 0 to 100 and are not probabilities.
pub fn preview_source(source: &str) -> RecoveryPreview {
    let recovery = super::recover_source(source);
    if source.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return RecoveryPreview {
            recovery,
            lines: Vec::new(),
            total_lines: 0,
            assessment_truncated: true,
        };
    }
    let total_lines = source.lines().count();
    if total_lines > 100_000 {
        return RecoveryPreview {
            recovery,
            lines: Vec::new(),
            total_lines,
            assessment_truncated: true,
        };
    }
    let original: Vec<_> = source.lines().collect();
    let mut protected = protected_lines(&original);
    if let Some((first, last)) = super::fenced_body(&original) {
        protected[..=first].fill(true);
        protected[last..].fill(true);
    }
    let cleaned: Vec<_> = original
        .iter()
        .enumerate()
        .map(|(index, line)| {
            if protected[index] {
                String::new()
            } else {
                structural_text(line)
            }
        })
        .collect();
    let refs: Vec<_> = cleaned.iter().map(String::as_str).collect();
    let has_scene = text::smart::context::has_scene_context(&refs)
        || refs
            .iter()
            .any(|line| super::repaired_scene(line).is_some());
    let cues = text::smart::context::cue_mask(&refs, has_scene);
    let is_label =
        |index: usize, kind: &str| label_parts(refs[index]).is_some_and(|(label, _)| label == kind);
    let mut lines = Vec::with_capacity(total_lines.min(MAX_ASSESSED_LINES));
    let mut previous: [Option<usize>; 2] = [None, None];
    let mut speech_turn = false;
    for index in 0..total_lines.min(MAX_ASSESSED_LINES) {
        let line = refs[index].trim();
        if line.is_empty() {
            speech_turn = false;
            lines.push(LineAssessment {
                line: index + 1,
                text: original[index].to_owned(),
                suggested: None,
                confidence: "none",
                scores: Vec::new(),
                context_needed: Vec::new(),
            });
            continue;
        }
        let follows_cue = previous[0].is_some_and(|i| cues[i] || is_label(i, "Character"));
        let follows_direction = previous[0].is_some_and(|i| {
            text::smart::context::delivery_direction(refs[i]) || is_label(i, "Parenthetical")
        }) && previous[1]
            .is_some_and(|i| cues[i] || is_label(i, "Character"));
        let scores = score_line(
            line,
            has_scene,
            cues[index],
            follows_cue,
            follows_direction,
            speech_turn,
        );
        let top = scores[0].score;
        let margin = top.saturating_sub(scores[1].score);
        let suggested = (top >= 35).then_some(scores[0].element);
        let confidence = if top >= 80 && margin >= 15 {
            "high"
        } else if top >= 55 && margin >= 8 {
            "medium"
        } else {
            "low"
        };
        let context_needed = if confidence == "high" {
            Vec::new()
        } else {
            needed(suggested)
        };
        speech_turn = scores[0].element == "Dialogue" && top >= 55;
        lines.push(LineAssessment {
            line: index + 1,
            text: original[index].to_owned(),
            suggested,
            confidence,
            scores,
            context_needed,
        });
        previous = [Some(index), previous[0]];
    }
    RecoveryPreview {
        recovery,
        lines,
        total_lines,
        assessment_truncated: total_lines > MAX_ASSESSED_LINES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_explains_cues_and_ambiguity() {
        let preview = preview_source(
            "INT. ROOM - DAY\nOFFICER\n(to him)\nI don't know.\nA strange phrase\nANGLE ON THE DOOR\n",
        );
        assert_eq!(preview.total_lines, 6);
        assert_eq!(preview.lines[1].suggested, Some("Character"));
        assert_eq!(preview.lines[2].suggested, Some("Parenthetical"));
        assert_eq!(preview.lines[3].suggested, Some("Dialogue"));
        assert_eq!(preview.lines[5].suggested, Some("Shot"));
        assert_eq!(preview.lines[3].scores.len(), 7);
        assert!(!preview.lines[4].context_needed.is_empty());
        assert!(!preview.assessment_truncated);
    }

    #[test]
    fn preview_limits_output_and_preserves_protected_lines() {
        let preview = preview_source("[[a note]]\n\n");
        assert!(preview.lines[0].scores.is_empty());
        let preview = preview_source(&"\n".repeat(MAX_ASSESSED_LINES + 1));
        assert_eq!(preview.lines.len(), MAX_ASSESSED_LINES);
        assert!(preview.assessment_truncated);
    }
}
