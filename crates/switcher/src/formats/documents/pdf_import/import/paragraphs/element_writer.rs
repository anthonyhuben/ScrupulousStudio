use super::super::super::model::{ClassifiedLine, LineFragment};
use super::super::super::screenplay::{
    classify_screenplay_line, normalized_scene_number_token, split_cue_extension_and_parenthetical,
};
use crate::Result;
use scrupulous_studio_doc::{
    Document, Element, Paragraph, ParagraphFormatOverride, TitleAlignment,
};

pub(super) fn classify_numbered_row(line: &LineFragment, row: &[&LineFragment]) -> ClassifiedLine {
    let classified = classify_screenplay_line(&line.text, line.min_x);
    if line.min_x <= 105.0
        && matches!(classified, ClassifiedLine::Action(_))
        && let [_, .., right] = row
        && right.min_x >= 465.0
        && let Some((left, _)) = line.text.split_once(char::is_whitespace)
        && let Some(number) = normalized_scene_number_token(left)
        && normalized_scene_number_token(&right.text).as_deref() == Some(&number)
    {
        return classify_screenplay_line(&format!("{} {number}", line.text), line.min_x);
    }
    classified
}

/// Appends one classified line or folds a wrap into the preceding paragraph.
pub(super) fn write_classified_paragraph(
    doc: &mut Document,
    line: &LineFragment,
    classified: ClassifiedLine,
    is_single_spaced: bool,
    same_column: bool,
    last_character_cue: &mut Option<String>,
    row_idx: usize,
) -> Result<()> {
    // Revision notes and time qualifiers can wrap onto the next printed row.
    // Preserve them in the heading when the previous row left a parenthesis open.
    if let Some(last) = doc.paragraphs.last_mut()
        && last.kind == Element::SceneHeading
        && is_single_spaced
        && same_column
        && last.text.chars().filter(|c| *c == '(').count()
            > last.text.chars().filter(|c| *c == ')').count()
        && matches!(
            &classified,
            ClassifiedLine::Action(_) | ClassifiedLine::Parenthetical(_)
        )
    {
        line.append_to(last, &line.text);
        return Ok(());
    }

    if let Some(last_paragraph) = doc.paragraphs.last_mut()
        && last_paragraph.kind == Element::SceneHeading
        && is_single_spaced
        && same_column
        && matches!(classified, ClassifiedLine::Action(_))
        && line.text.chars().any(char::is_alphabetic)
        && line
            .text
            .chars()
            .all(|character| !character.is_alphabetic() || !character.is_lowercase())
    {
        line.append_to(last_paragraph, &line.text);
        return Ok(());
    }

    match classified {
        ClassifiedLine::SceneHeading {
            scene_num,
            heading,
            omitted,
        } => {
            let id = doc.allocate_id()?;
            let mut p = Paragraph::new(id, Element::SceneHeading, &heading);
            line.apply_to(&mut p);
            p.scene_number = scene_num;
            p.omitted = omitted;
            doc.paragraphs.push(p);
            *last_character_cue = None;
        }
        ClassifiedLine::Shot(shot_text) => {
            if let Some(last_p) = doc.paragraphs.last_mut()
                && last_p.kind == Element::Shot
                && is_single_spaced
            {
                line.append_to(last_p, &shot_text);
            } else {
                let id = doc.allocate_id()?;
                let mut p = Paragraph::new(id, Element::Shot, &shot_text);
                line.apply_to(&mut p);
                doc.paragraphs.push(p);
                *last_character_cue = None;
            }
        }
        ClassifiedLine::Transition(trans_text) => {
            let id = doc.allocate_id()?;
            let mut p = Paragraph::new(id, Element::Transition, &trans_text);
            line.apply_to(&mut p);
            doc.paragraphs.push(p);
            *last_character_cue = None;
        }
        ClassifiedLine::Centered(centered_text) => {
            let id = doc.allocate_id()?;
            let mut p = Paragraph::new(id, Element::Centered, &centered_text);
            line.apply_to(&mut p);
            // End markers can use the transition margin. Check the right edge
            // within two 12pt Courier cells before overriding the centered default.
            let text_end = line.min_x + line.text.chars().count() as f32 * 7.2;
            if line.min_x >= 400.0
                && let Some(transition) = doc.element_definition(Element::Transition.label())
                && (text_end - transition.right * 72.0).abs() <= 14.4
            {
                p.format_override = Some(ParagraphFormatOverride {
                    alignment: Some(TitleAlignment::Right),
                    right_indent_milli_inches: Some((transition.right * 1000.0).round() as i32),
                    ..ParagraphFormatOverride::default()
                });
            }
            doc.paragraphs.push(p);
            *last_character_cue = None;
        }
        ClassifiedLine::Character { name, extension } => {
            let (ext_str, inline_paren) = if let Some(ref ext) = extension {
                split_cue_extension_and_parenthetical(ext)
            } else {
                (None, None)
            };
            if row_idx == 0
                && inline_paren.is_none()
                && last_character_cue.as_ref() == Some(&name)
                && let Some(voice) = ext_str.as_deref().and_then(voice_before_continuation)
                && continues_previous_cue(doc, &name, voice)
            {
                return Ok(());
            }

            let full_name = if let Some(ext) = ext_str {
                format!("{} {}", name, ext)
            } else {
                name.clone()
            };
            *last_character_cue = Some(name);
            let id = doc.allocate_id()?;
            let mut p = Paragraph::new(id, Element::Character, &full_name);
            line.apply_to(&mut p);
            doc.paragraphs.push(p);

            if let Some(paren) = inline_paren {
                let paren_id = doc.allocate_id()?;
                let mut paren_p = Paragraph::new(paren_id, Element::Parenthetical, &paren);
                line.apply_to(&mut paren_p);
                doc.paragraphs.push(paren_p);
            }
        }
        ClassifiedLine::Parenthetical(paren_text) => {
            let id = doc.allocate_id()?;
            let mut p = Paragraph::new(id, Element::Parenthetical, &paren_text);
            line.apply_to(&mut p);
            doc.paragraphs.push(p);
        }
        ClassifiedLine::Dialogue(diag_text) => {
            if let Some(last_p) = doc.paragraphs.last_mut()
                && last_p.kind == Element::Dialogue
                && is_single_spaced
            {
                line.append_to(last_p, &diag_text);
            } else {
                let id = doc.allocate_id()?;
                let mut p = Paragraph::new(id, Element::Dialogue, &diag_text);
                line.apply_to(&mut p);
                doc.paragraphs.push(p);
            }
        }
        ClassifiedLine::Action(action_text) => {
            if let Some(last_p) = doc.paragraphs.last_mut()
                && is_single_spaced
                && (last_p.kind == Element::Action
                    || (last_p.kind == Element::Shot
                        && same_column
                        && last_p.text.chars().count() >= 45))
            {
                line.append_to(last_p, &action_text);
            } else {
                let id = doc.allocate_id()?;
                let mut p = Paragraph::new(id, Element::Action, &action_text);
                line.apply_to(&mut p);
                doc.paragraphs.push(p);
                *last_character_cue = None;
            }
        }
    }
    Ok(())
}

fn voice_before_continuation(extension: &str) -> Option<&str> {
    let (voice, continuation) = extension.rsplit_once('(')?;
    ["CONT'D)", "CONT’D)", "CONTINUED)"]
        .iter()
        .any(|marker| continuation.eq_ignore_ascii_case(marker))
        .then_some(voice.trim())
}

fn continues_previous_cue(doc: &Document, name: &str, voice: &str) -> bool {
    doc.paragraphs
        .iter()
        .rev()
        .find(|paragraph| !matches!(paragraph.kind, Element::Dialogue | Element::Parenthetical))
        .filter(|paragraph| paragraph.kind == Element::Character)
        .and_then(|paragraph| paragraph.text.strip_prefix(name))
        .filter(|extension| extension.is_empty() || extension.starts_with(' '))
        .is_some_and(|extension| {
            let extension = extension.trim();
            voice.is_empty()
                || voice_before_continuation(extension)
                    .unwrap_or(extension)
                    .eq_ignore_ascii_case(voice)
        })
}
