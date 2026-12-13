//! Context-aware grammar and element-format rules.
//!
//! Individual checks live in [`rules`] modules so they can be registered, reviewed,
//! and changed independently. Harper-inspired rules are adapted to Scrupulous's
//! token spans and screenplay or novel writing contexts.

use crate::{Issue, Options};

pub mod rules;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScreenplayContext {
    /// Narrative action prose.
    #[default]
    Action,
    /// Spoken dialogue.
    Dialogue,
    /// A spoken direction such as `(quietly)`.
    Parenthetical,
    /// A scene heading such as `INT. OFFICE - NIGHT`.
    SceneHeading,
    /// A character cue such as `MARA (V.O.)`.
    CharacterCue,
    /// A transition such as `CUT TO:`.
    Transition,
    /// A shot heading.
    Shot,
    /// Non-screenplay or editorial text.
    Other,
}

/// Novel manuscript context. Headings and display text are spell-checked but
/// do not receive prose grammar suggestions; verse gets only low-risk spacing
/// checks because its punctuation and repetitions are often intentional.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NovelContext {
    /// Body prose and first paragraphs.
    #[default]
    Prose,
    /// A dialogue paragraph.
    Dialogue,
    /// Poetry or verse.
    Verse,
    /// Chapter, part, or other display heading.
    Heading,
    /// Dedications, scene breaks, and other display-only material.
    Other,
}

/// Proofing context shared by screenplay and novel editor surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProofingContext {
    Screenplay(ScreenplayContext),
    Novel(NovelContext),
}

pub fn check(text: &str, opts: &Options, context: ScreenplayContext) -> Vec<Issue> {
    rules::check(text, opts, context)
}

pub fn check_novel(text: &str, opts: &Options, context: NovelContext) -> Vec<Issue> {
    rules::check_novel(text, opts, context)
}

/// Check repeated words independently of the broader grammar setting.
pub fn check_repeated_words(text: &str, context: ProofingContext) -> Vec<Issue> {
    let repeated_context = match context {
        ProofingContext::Screenplay(context) => match context {
            ScreenplayContext::Action
            | ScreenplayContext::Dialogue
            | ScreenplayContext::Parenthetical => context,
            _ => return Vec::new(),
        },
        ProofingContext::Novel(context) => match context {
            NovelContext::Prose => ScreenplayContext::Other,
            NovelContext::Dialogue => ScreenplayContext::Dialogue,
            NovelContext::Verse | NovelContext::Heading | NovelContext::Other => {
                return Vec::new();
            }
        },
    };
    rules::repeated_words::check(text, repeated_context)
}
