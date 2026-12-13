//! Classifies screenplay lines and re-exports focused line-kind rules.
mod act_break;
mod shot;
mod transition;

pub(in crate::pdf_import) use act_break::is_centered_or_act_break;
pub(in crate::pdf_import) use shot::is_shot;
pub(in crate::pdf_import) use transition::is_transition;

use super::super::model::ClassifiedLine;
use super::character::{
    is_character_cue_line, is_standalone_parenthetical, split_character_extension,
};
use super::scene_heading::parse_scene_heading;

pub(in crate::pdf_import) fn classify_screenplay_line(text: &str, min_x: f32) -> ClassifiedLine {
    let trimmed = text.trim();

    // 1. Act breaks, centered text, epigraphs, "THE END"
    if is_centered_or_act_break(trimmed, min_x) {
        return ClassifiedLine::Centered(trimmed.trim_start_matches(['•', ' ']).to_string());
    }

    if (200.0..=350.0).contains(&min_x) && is_quoted_title_card(trimmed) {
        return ClassifiedLine::Centered(trimmed.to_string());
    }

    // 2. Scene headings can end with a colon, especially sequence headings.
    if let Some((scene_num, heading, omitted)) = parse_scene_heading(trimmed) {
        return ClassifiedLine::SceneHeading {
            scene_num,
            heading,
            omitted,
        };
    }

    // 3. Transitions (e.g. CUT TO:, FADE IN:, TITLES UP:)
    if is_transition(trimmed, min_x) {
        return ClassifiedLine::Transition(trimmed.to_string());
    }

    // 4. Shots / Angles / Chyrons / Supers
    if is_shot(trimmed) {
        return ClassifiedLine::Shot(trimmed.to_string());
    }

    // 5. Parentheticals: explicit ( ... ) or positioned in parenthetical margin ~200..235pt
    if is_standalone_parenthetical(trimmed)
        && (trimmed.ends_with(')') || (201.0..=235.0).contains(&min_x))
    {
        return ClassifiedLine::Parenthetical(trimmed.to_string());
    }

    // 6. Character Cues: margin 236..365pt
    if (236.0..=365.0).contains(&min_x) && is_character_cue_line(trimmed) {
        let (name, extension) = split_character_extension(trimmed);
        return ClassifiedLine::Character { name, extension };
    }

    // 7. Dialogue: margin 141..225pt
    if (141.0..=225.0).contains(&min_x) {
        return ClassifiedLine::Dialogue(trimmed.to_string());
    }

    // 8. Left margin <= 140pt: Action
    if min_x <= 140.0 {
        return ClassifiedLine::Action(trimmed.to_string());
    }

    // 9. Fallback: Action
    ClassifiedLine::Action(trimmed.to_string())
}

pub(super) fn is_quoted_title_card(text: &str) -> bool {
    (text.starts_with('"') && text.ends_with('"') || text.starts_with('“') && text.ends_with('”'))
        && text.chars().any(char::is_alphabetic)
        && !text.chars().any(char::is_lowercase)
}
