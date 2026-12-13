use super::super::model::LineFragment;
use super::character::{
    inline_parenthetical, is_character_cue_line, is_character_extension_token,
    is_standalone_parenthetical, split_character_extension, split_cue_extension_and_parenthetical,
};
use crate::Result;
use scrupulous_studio_doc::{Document, Element, Paragraph};

pub(in crate::pdf_import) fn is_valid_dual_dialogue_start(row: &[&LineFragment]) -> bool {
    if row.len() != 2 {
        return false;
    }
    let (left, right) = (row[0], row[1]);
    left.min_x < 270.0
        && (260.0..=480.0).contains(&right.min_x)
        && is_character_cue_line(&left.text)
        && is_character_cue_line(&right.text)
}

pub(in crate::pdf_import) fn emit_dual_cluster(
    doc: &mut Document,
    cluster: Vec<&LineFragment>,
    is_dual: bool,
) -> Result<()> {
    let Some((first, speech)) = cluster.split_first() else {
        return Ok(());
    };
    let (wrapped, speech) = join_wrapped_cue(first, speech);
    let cue = wrapped.as_ref().unwrap_or(first);
    let (name, suffix) = split_character_extension(&cue.text);
    let (extension, direction) = suffix
        .as_deref()
        .map(split_cue_extension_and_parenthetical)
        .unwrap_or_default();
    let name = match extension {
        Some(extension) => format!("{name} {extension}"),
        None => name,
    };
    push_line(doc, cue, Element::Character, &name, is_dual)?;
    if let Some(direction) = direction {
        push_line(doc, cue, Element::Parenthetical, &direction, false)?;
    }

    let mut previous = cue;
    for (line_idx, line) in speech.iter().enumerate() {
        if line_idx == 0
            && line.min_x >= cue.min_x - 12.0
            && is_character_extension_token(&line.text)
            && let Some(last_p) = doc.paragraphs.last_mut()
            && last_p.kind == Element::Character
        {
            line.append_to(last_p, &line.text);
            previous = line;
            continue;
        }
        let spaced = (2.2..=20.0).contains(&(line.y - previous.y));
        if let Some(last) = doc.paragraphs.last_mut()
            && last.kind == Element::Parenthetical
            && !last.text.ends_with(')')
        {
            if spaced && line.min_x >= previous.min_x - 12.0 {
                line.append_to(last, &line.text);
                previous = line;
                continue;
            }
            last.text.push(')');
        }
        if let Some((direction, spoken)) = inline_parenthetical(&line.text) {
            push_line(doc, line, Element::Parenthetical, direction, false)?;
            push_line(doc, line, Element::Dialogue, spoken, false)?;
            previous = line;
            continue;
        }
        let kind = if is_standalone_parenthetical(&line.text) {
            Element::Parenthetical
        } else {
            Element::Dialogue
        };
        if kind == Element::Dialogue
            && spaced
            && let Some(last) = doc.paragraphs.last_mut()
            && last.kind == kind
        {
            line.append_to(last, &line.text);
        } else {
            push_line(doc, line, kind, &line.text, false)?;
        }
        previous = line;
    }
    Ok(())
}

fn join_wrapped_cue<'a>(
    first: &LineFragment,
    speech: &'a [&'a LineFragment],
) -> (Option<LineFragment>, &'a [&'a LineFragment]) {
    let mut open = parenthesis_depth(&first.text, 0);
    if open == 0 {
        return (None, speech);
    }
    let mut y = first.y;
    for (index, line) in speech.iter().take(3).enumerate() {
        if (line.min_x - first.min_x).abs() > 12.0 || !(2.2..=20.0).contains(&(line.y - y)) {
            break;
        }
        y = line.y;
        open = parenthesis_depth(&line.text, open);
        if open == 0 && line.text.ends_with(')') {
            let mut cue = Paragraph::new(0, Element::Character, &first.text);
            first.apply_to(&mut cue);
            for line in &speech[..=index] {
                line.append_to(&mut cue, &line.text);
            }
            return (
                Some(LineFragment {
                    y,
                    text: cue.text,
                    min_x: first.min_x,
                    style: cue.style,
                    style_ranges: cue.style_ranges,
                }),
                &speech[index + 1..],
            );
        }
    }
    (None, speech)
}

fn parenthesis_depth(text: &str, mut depth: usize) -> usize {
    for character in text.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

fn push_line(
    doc: &mut Document,
    line: &LineFragment,
    kind: Element,
    text: &str,
    dual: bool,
) -> Result<()> {
    let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text);
    line.apply_to(&mut paragraph);
    paragraph.dual = dual;
    doc.paragraphs.push(paragraph);
    Ok(())
}

pub(in crate::pdf_import) fn normalize_imported_document(doc: &mut Document) {
    if doc.paragraphs.len() > 1 {
        doc.paragraphs
            .retain(|paragraph| !paragraph.text.trim().is_empty());
    }
}
