//! Individually importable screenplay and novel grammar rules.
//!
//! Harper-inspired rules are adapted to Scrupulous's lightweight token spans;
//! screenplay-specific checks are implemented locally.

mod action_subjects;
mod action_support;
mod action_verb_data;
mod screenplay_nouns;
mod sentence_support;
mod verb_forms;
mod word_choice_support;

#[cfg(test)]
mod harper_tests;

pub mod action_subject_verb_agreement;
pub mod apostrophes;
pub mod articles;
pub mod avoid_contractions;
pub mod comma_splices;
pub mod compound_subject_agreement;
pub mod correct_number_suffix;
pub mod criteria_phenomena;
pub mod discourse_markers;
pub mod double_comparatives;
pub mod double_modals;
pub mod each_others_possessive;
pub mod ellipsis_length;
pub mod extra_spaces;
pub mod fewer_less;
pub mod first_person_pronoun;
pub mod indefinite_pronoun_agreement;
pub mod inflected_verb_after_helper;
pub mod inflected_verb_after_to;
pub mod introductory_commas;
pub mod it_time_auxiliary;
pub mod long_action_sentences;
pub mod mass_nouns;
pub mod missing_to;
pub mod misused_of;
pub mod modal_be_adjective;
pub mod one_of_the_plural;
pub mod plural_decades;
pub mod progressive_needs_be;
pub mod pronoun_case;
pub mod punctuation_spacing;
pub mod quote_spacing;
pub mod regular_irregulars;
pub mod repeated_words;
pub mod scene_heading_prefix;
pub mod screenplay_format;
pub mod sentence_capitalization;
pub mod sentence_spacing;
pub mod there_agreement;
pub mod unclosed_quotes;
pub mod will_non_lemma;
pub mod word_choice;
pub mod wordiness;

use super::{NovelContext, ScreenplayContext};
use crate::{Issue, Options};

pub(super) fn check(text: &str, opts: &Options, context: ScreenplayContext) -> Vec<Issue> {
    if text.is_empty() {
        return Vec::new();
    }

    let mut issues = Vec::new();
    if opts.check_formatting
        && matches!(
            context,
            ScreenplayContext::SceneHeading
                | ScreenplayContext::CharacterCue
                | ScreenplayContext::Transition
                | ScreenplayContext::Shot
        )
    {
        issues.extend(screenplay_format::check(text, context));
    }
    if opts.check_formatting && context == ScreenplayContext::SceneHeading {
        issues.extend(scene_heading_prefix::check(text));
    }

    let parenthetical = opts.is_parenthetical || context == ScreenplayContext::Parenthetical;
    if matches!(
        context,
        ScreenplayContext::Action | ScreenplayContext::Dialogue | ScreenplayContext::Parenthetical
    ) {
        if opts.check_repeated_words {
            issues.extend(repeated_words::check(text, context));
        }
        if opts.check_punctuation {
            issues.extend(punctuation_spacing::check(text));
            issues.extend(ellipsis_length::check(text));
            issues.extend(sentence_spacing::check(text));
            issues.extend(extra_spaces::check(text));
            if !parenthetical {
                issues.extend(each_others_possessive::check(text));
                issues.extend(plural_decades::check(text));
                issues.extend(quote_spacing::check(text));
                issues.extend(apostrophes::check(text));
                issues.extend(introductory_commas::check(text));
            }
        }
        if opts.check_formatting && !parenthetical {
            issues.extend(correct_number_suffix::check(text));
            issues.extend(sentence_capitalization::check(text, opts));
        }
        if opts.check_grammar_rules {
            issues.extend(articles::check(text));
        }
        if opts.check_grammar_rules && !parenthetical {
            issues.extend(first_person_pronoun::check(text));
            issues.extend(indefinite_pronoun_agreement::check(text));
            issues.extend(there_agreement::check(text));
            issues.extend(inflected_verb_after_helper::check(text));
            issues.extend(double_modals::check(text));
        }
        if opts.check_word_choice && !parenthetical {
            issues.extend(word_choice::check(text));
            issues.extend(wordiness::check(text, context == ScreenplayContext::Action));
            issues.extend(fewer_less::check(text));
            issues.extend(double_comparatives::check(text));
            issues.extend(one_of_the_plural::check(text));
            issues.extend(discourse_markers::check(text));
            issues.extend(misused_of::check(text));
        }
        if context == ScreenplayContext::Action && !parenthetical {
            if opts.avoid_contractions_in_action {
                issues.extend(avoid_contractions::check(text));
            }
            if opts.check_grammar_rules {
                issues.extend(check_narrative_additions(text));
                issues.extend(comma_splices::check(text));
                issues.extend(pronoun_case::check(text));
                issues.extend(long_action_sentences::check(text));
            }
            if opts.check_punctuation {
                issues.extend(unclosed_quotes::check(text));
            }
        }
    }

    issues.sort_by_key(|issue| (issue.start, issue.end));
    issues
}

pub(super) fn check_novel(text: &str, opts: &Options, context: NovelContext) -> Vec<Issue> {
    if text.is_empty() {
        return Vec::new();
    }

    let mut issues = Vec::new();
    match context {
        NovelContext::Heading | NovelContext::Other => {}
        NovelContext::Verse => {
            // Preserve deliberate fragments and repetitions in verse while
            // still catching mechanical spacing and punctuation errors.
            if opts.check_punctuation {
                issues.extend(punctuation_spacing::check(text));
                issues.extend(ellipsis_length::check(text));
                issues.extend(sentence_spacing::check(text));
                issues.extend(extra_spaces::check(text));
            }
        }
        NovelContext::Prose | NovelContext::Dialogue => {
            let repeated_context = if context == NovelContext::Dialogue {
                ScreenplayContext::Dialogue
            } else {
                ScreenplayContext::Other
            };
            if opts.check_repeated_words {
                issues.extend(repeated_words::check(text, repeated_context));
            }
            if opts.check_punctuation {
                issues.extend(punctuation_spacing::check(text));
                issues.extend(ellipsis_length::check(text));
                issues.extend(sentence_spacing::check(text));
                issues.extend(extra_spaces::check(text));
                issues.extend(quote_spacing::check(text));
                issues.extend(apostrophes::check(text));
                issues.extend(each_others_possessive::check(text));
                issues.extend(plural_decades::check(text));
                issues.extend(introductory_commas::check(text));
                if context == NovelContext::Prose {
                    issues.extend(unclosed_quotes::check(text));
                }
            }
            if opts.check_formatting {
                issues.extend(correct_number_suffix::check(text));
                issues.extend(sentence_capitalization::check(text, opts));
            }
            if opts.check_grammar_rules {
                issues.extend(articles::check(text));
                issues.extend(first_person_pronoun::check(text));
                issues.extend(indefinite_pronoun_agreement::check(text));
                // These agreement checks are useful in prose too. Narrative tense
                // is intentionally left to the author throughout this registry.
                issues.extend(action_subject_verb_agreement::check(text));
                issues.extend(compound_subject_agreement::check(text));
                issues.extend(there_agreement::check(text));
                issues.extend(inflected_verb_after_helper::check(text));
                issues.extend(double_modals::check(text));
                issues.extend(long_action_sentences::check(text));
                if context == NovelContext::Prose {
                    issues.extend(check_narrative_additions(text));
                    issues.extend(comma_splices::check(text));
                    issues.extend(pronoun_case::check(text));
                }
            }
            if opts.check_word_choice {
                issues.extend(word_choice::check(text));
                issues.extend(wordiness::check(text, context == NovelContext::Prose));
                issues.extend(fewer_less::check(text));
                issues.extend(double_comparatives::check(text));
                issues.extend(one_of_the_plural::check(text));
                issues.extend(discourse_markers::check(text));
                issues.extend(misused_of::check(text));
            }
        }
    }

    issues.sort_by_key(|issue| (issue.start, issue.end));
    issues
}

/// Structural and morphology additions are deliberately narrative-only. Dialogue
/// keeps its established checks and authors' dialect and character voice.
fn check_narrative_additions(text: &str) -> Vec<Issue> {
    let mut issues = modal_be_adjective::check(text);
    issues.extend(missing_to::check(text));
    issues.extend(it_time_auxiliary::check(text));
    issues.extend(inflected_verb_after_to::check(text));
    issues.extend(will_non_lemma::check(text));
    issues.extend(progressive_needs_be::check(text));
    issues.extend(criteria_phenomena::check(text));
    issues.extend(mass_nouns::check(text));
    issues.extend(regular_irregulars::check(text));
    issues
}
