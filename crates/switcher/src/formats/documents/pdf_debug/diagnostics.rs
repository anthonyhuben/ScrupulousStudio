use super::common::{XmlTextLine, normalized_text, xml_text_lines};
use super::model::*;
use super::summary::*;
use crate::Result;
use crate::pdf_import::PdfScreenplayPageStatus;

/// Return the generated diagnostic summary as JSON for focused CLI analysis.
pub fn summary_json(bundle: &PdfDebugBundle) -> Result<serde_json::Value> {
    Ok(serde_json::to_value(chatgpt_summary(bundle))?)
}

pub(super) fn page_metrics(page: &PdfDebugPageRecord) -> PdfDebugPageMetrics {
    let (visible, alphanumeric, short_lines) = line_quality(&page.ocr_recognized_lines);
    let ratio =
        (visible > 0).then_some(((alphanumeric as f32 / visible as f32) * 100.0).round() as u8);
    PdfDebugPageMetrics {
        page_number: page.page_number,
        pdf_text_lines: page.pdf_text_layer_lines.len(),
        ocr_lines: page.ocr_recognized_lines.len(),
        extracted_lines: page.extracted_lines.len(),
        ocr_alphanumeric_ratio_percent: ratio,
        ocr_short_lines: short_lines,
        changed_line_positions: changed_line_positions(page),
        ocr_matches_extracted: page_texts_match(page),
        layout_ready_lines: page.layout_ready_lines.as_ref().map(Vec::len),
        layout_ready_matches_extracted: page.layout_ready_lines.as_ref().map(|ready| {
            ready
                .iter()
                .map(|line| &line.text)
                .eq(page.extracted_lines.iter().map(|line| &line.text))
        }),
        ocr_raster_dpi_x: dpi(page.ocr_image_width_px, page.page_width_points),
        ocr_raster_dpi_y: dpi(page.ocr_image_height_px, page.page_height_points),
        source_image_available: page.source_image.is_some(),
        ocr_image_available: page.ocr_image.is_some(),
        orientation_attempts: page.orientation_attempts.len(),
        recognition_observations: page.recognition_observations.len(),
        observed_stages: page.stage_history.len(),
        screenplay_page_status: page.body_page_status,
        imported_elements: page.imported_elements.len(),
        capture_errors: page.capture_errors.len(),
    }
}

fn dpi(pixels: u32, points: f32) -> Option<f32> {
    (pixels > 0 && points.is_finite() && points > 0.0).then_some(pixels as f32 * 72.0 / points)
}

pub(super) fn page_texts_match(page: &PdfDebugPageRecord) -> Option<bool> {
    (!page.ocr_recognized_lines.is_empty()).then(|| {
        page.ocr_recognized_lines.len() == page.extracted_lines.len()
            && page
                .ocr_recognized_lines
                .iter()
                .zip(&page.extracted_lines)
                .all(|(ocr, extracted)| ocr.text == extracted.text)
    })
}

fn changed_line_positions(page: &PdfDebugPageRecord) -> Option<usize> {
    if page.ocr_recognized_lines.is_empty() {
        return None;
    }
    let paired_changes = page
        .ocr_recognized_lines
        .iter()
        .zip(&page.extracted_lines)
        .filter(|(ocr, extracted)| ocr.text != extracted.text)
        .count();
    Some(
        paired_changes
            + page
                .ocr_recognized_lines
                .len()
                .abs_diff(page.extracted_lines.len()),
    )
}

pub(super) fn screenplay_analysis(xml: &str) -> PdfDebugScreenplayAnalysis {
    let body_lines = xml_text_lines(xml);
    let mut body_element_counts = std::collections::BTreeMap::new();
    for line in &body_lines {
        *body_element_counts.entry(line.kind.clone()).or_insert(0) += 1;
    }
    let first_body_elements = body_lines
        .iter()
        .take(12)
        .map(|line| PdfDebugXmlElement {
            xml_line_number: line.physical_line,
            kind: line.kind.clone(),
            text: truncate_debug_text(&line.text, 180),
        })
        .collect();
    PdfDebugScreenplayAnalysis {
        body_text_lines: body_lines.len(),
        body_element_counts,
        first_body_elements,
    }
}

pub(super) fn title_page_analysis(bundle: &PdfDebugBundle) -> PdfDebugTitlePageAnalysis {
    let mut candidates = std::collections::BTreeMap::<String, (String, Vec<usize>)>::new();
    for page in &bundle.pages {
        let occurrence_counts = page
            .ocr_recognized_lines
            .iter()
            .map(|line| running_header_key(&line.text))
            .filter(|key| !key.is_empty())
            .fold(
                std::collections::BTreeMap::<String, usize>::new(),
                |mut counts, key| {
                    *counts.entry(key).or_default() += 1;
                    counts
                },
            );
        for line in &page.ocr_recognized_lines {
            if !(0.0..=140.0).contains(&line.y) {
                continue;
            }
            let text = line.text.trim();
            let key = running_header_key(text);
            if key.chars().count() < 8 {
                continue;
            }
            // A speaker cue can land in the upper page band when dialogue starts near a page
            // break. If the same text occurs again on that page, it is body content, not a
            // running header.
            if occurrence_counts.get(&key).copied().unwrap_or_default() > 1 {
                continue;
            }
            let entry = candidates
                .entry(key)
                .or_insert_with(|| (text.to_string(), Vec::new()));
            if !entry.1.contains(&page.page_number) {
                entry.1.push(page.page_number);
            }
        }
    }
    let mut repeated_running_headers = candidates
        .into_values()
        .filter(|(_, pages)| pages.len() >= 3)
        .map(|(text, mut pages)| {
            pages.sort_unstable();
            PdfDebugRunningHeader {
                text,
                page_count: pages.len(),
                example_pages: pages.into_iter().take(5).collect(),
            }
        })
        .collect::<Vec<_>>();
    repeated_running_headers.sort_by(|left, right| {
        right
            .page_count
            .cmp(&left.page_count)
            .then_with(|| left.text.cmp(&right.text))
    });
    repeated_running_headers.truncate(5);
    let pdf_metadata_has_title = bundle
        .pdf_document_info
        .as_ref()
        .and_then(|info| info.title.as_deref())
        .is_some_and(|title| !title.trim().is_empty());
    let pdf_metadata_has_author = bundle
        .pdf_document_info
        .as_ref()
        .and_then(|info| info.author.as_deref())
        .is_some_and(|author| !author.trim().is_empty());
    let mut unresolved_fields = Vec::new();
    let imported_title = bundle.title_page.title.trim();
    if (imported_title.is_empty() || imported_title.eq_ignore_ascii_case("Untitled Screenplay"))
        && !pdf_metadata_has_title
    {
        unresolved_fields.push("title".into());
    }
    if bundle.title_page.author.trim().is_empty() && !pdf_metadata_has_author {
        unresolved_fields.push("author".into());
    }
    PdfDebugTitlePageAnalysis {
        imported_title_lines: bundle
            .title_page
            .title
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| truncate_debug_text(line, 180))
            .collect(),
        repeated_running_headers,
        unresolved_fields,
        pdf_metadata_has_title,
        pdf_metadata_has_author,
    }
}

fn running_header_key(text: &str) -> String {
    normalized_text(text)
        .trim_start_matches(|character: char| character.is_ascii_digit())
        .to_string()
}

pub(super) fn opening_marker_anomaly(
    lines: &[XmlTextLine],
) -> Option<(&XmlTextLine, &XmlTextLine)> {
    let first_heading = lines.iter().position(|line| line.kind == "heading")?;
    let opening = &lines[..first_heading];
    let short_cue = opening.iter().find(|line| {
        line.kind == "character"
            && line.text.trim().chars().count() == 1
            && line
                .text
                .trim()
                .chars()
                .all(|character| character.is_ascii_alphabetic())
    })?;
    let prefixed_transition = opening.iter().find(|line| {
        line.kind != "transition"
            && prefixed_transition_marker(&line.text).is_some_and(|marker| {
                short_cue
                    .text
                    .trim()
                    .eq_ignore_ascii_case(&marker.to_string())
            })
    })?;
    Some((short_cue, prefixed_transition))
}

fn prefixed_transition_marker(text: &str) -> Option<char> {
    let trimmed = text.trim();
    let marker = trimmed.chars().next()?;
    if !marker.is_ascii_alphabetic() {
        return None;
    }
    let rest = normalized_text(trimmed[marker.len_utf8()..].trim_start());
    [
        "FADEIN",
        "FADEOUT",
        "CUTTO",
        "DISSOLVETO",
        "SMASHCUTTO",
        "WIPE",
    ]
    .iter()
    .any(|transition| rest.starts_with(transition))
    .then_some(marker)
}

pub(super) fn truncate_debug_text(text: &str, maximum_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix = chars.by_ref().take(maximum_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

pub(super) fn suggest_chatgpt_pages(
    pages: &[PdfDebugPageRecord],
    screenplay_body_start_page: Option<usize>,
) -> Vec<usize> {
    let mut selected = Vec::new();
    if let Some(first) = pages.first() {
        push_unique_page(&mut selected, first.page_number);
    }
    if let Some(page) = pages.iter().find(|page| {
        is_import_body_page(page, screenplay_body_start_page)
            && page
                .ocr_recognized_lines
                .iter()
                .chain(&page.extracted_lines)
                .any(|line| looks_like_scene_heading(&line.text))
    }) {
        push_unique_page(&mut selected, page.page_number);
    }
    for page in pages
        .iter()
        .filter(|page| looks_like_cast_location_page(page))
        .take(2)
    {
        push_unique_page(&mut selected, page.page_number);
    }
    for page in pages.iter().filter(|page| {
        is_import_body_page(page, screenplay_body_start_page)
            && page_has_unexpected_dialogue_indent(page)
    }) {
        if selected.len() >= 6 {
            break;
        }
        push_unique_page(&mut selected, page.page_number);
    }
    if let Some(last) = pages.last() {
        push_unique_page(&mut selected, last.page_number);
    }
    let mut outliers = pages
        .iter()
        .map(|page| (page.page_number, page_attention_score(page)))
        .collect::<Vec<_>>();
    outliers.sort_by(|left, right| right.1.cmp(&left.1));
    for (page_number, _) in outliers {
        if selected.len() >= 6 {
            break;
        }
        push_unique_page(&mut selected, page_number);
    }
    selected.sort_unstable();
    selected
}

fn push_unique_page(selected: &mut Vec<usize>, page_number: usize) {
    if !selected.contains(&page_number) {
        selected.push(page_number);
    }
}

fn page_attention_score(page: &PdfDebugPageRecord) -> u32 {
    let (visible, alphanumeric, short_lines) = line_quality(&page.ocr_recognized_lines);
    let low_alphanumeric = if visible > 0 {
        ((visible - alphanumeric) * 30 / visible) as u32
    } else {
        0
    };
    let short_line_score = if visible > 0 && alphanumeric as f32 / visible as f32 <= 0.88 {
        (short_lines * 25 / page.ocr_recognized_lines.len().max(1)) as u32
    } else {
        0
    };
    let stage_difference_score = changed_line_positions(page).unwrap_or(0).min(20) as u32 * 4;
    low_alphanumeric
        + short_line_score
        + stage_difference_score
        + u32::from(looks_like_cast_location_page(page)) * 50
        + u32::from(page.pdf_text_layer_lines.is_empty() && !page.ocr_recognized_lines.is_empty())
}

pub(super) fn line_quality(lines: &[PdfDebugEvidenceLine]) -> (usize, usize, usize) {
    let mut visible = 0;
    let mut alphanumeric = 0;
    let mut short_lines = 0;
    for line in lines {
        let trimmed = line.text.trim();
        if !trimmed.is_empty() && trimmed.chars().count() <= 2 {
            short_lines += 1;
        }
        for character in line.text.chars() {
            if !character.is_whitespace() {
                visible += 1;
            }
            if character.is_alphanumeric() {
                alphanumeric += 1;
            }
        }
    }
    (visible, alphanumeric, short_lines)
}

pub(super) fn looks_like_cast_location_page(page: &PdfDebugPageRecord) -> bool {
    let mut cast = false;
    let mut interiors = false;
    let mut exteriors = false;
    for line in page
        .ocr_recognized_lines
        .iter()
        .chain(&page.extracted_lines)
    {
        let label = line
            .text
            .trim()
            .trim_end_matches([':', '.', ' '])
            .to_ascii_uppercase();
        cast |= matches!(label.as_str(), "CAST" | "CAST LIST" | "CAST OF CHARACTERS");
        interiors |= label == "INTERIORS";
        exteriors |= label == "EXTERIORS";
    }
    cast && (interiors && exteriors
        || page.ocr_recognized_lines.iter().any(|line| {
            line.text
                .trim()
                .trim_end_matches([':', '.', ' '])
                .eq_ignore_ascii_case("GUEST CAST")
        }))
}

pub(super) fn front_matter_labels(page: &PdfDebugPageRecord) -> Vec<&'static str> {
    const LABELS: &[&str] = &["CAST", "GUEST CAST", "INTERIORS", "EXTERIORS", "SETS"];
    LABELS
        .iter()
        .copied()
        .filter(|label| {
            let expected = normalized_text(label);
            page.ocr_recognized_lines
                .iter()
                .chain(&page.extracted_lines)
                .any(|line| normalized_text(&line.text) == expected)
        })
        .collect()
}

pub(super) fn looks_like_scene_heading(text: &str) -> bool {
    let Some(text) = canonical_scene_heading_text(text) else {
        return false;
    };
    let upper = text.to_ascii_uppercase();
    ["INT.", "EXT.", "INT./EXT.", "EXT./INT.", "I/E."]
        .iter()
        .any(|prefix| upper.starts_with(prefix))
}

pub(super) fn unmatched_scene_heading_candidates(
    pages: &[PdfDebugPageRecord],
    body_lines: &[XmlTextLine],
    screenplay_body_start_page: Option<usize>,
) -> Vec<(usize, f32, f32, String)> {
    let imported_headings = body_lines
        .iter()
        .filter(|line| line.kind == "heading")
        .filter_map(|line| scene_heading_match_key(&line.text))
        .collect::<std::collections::BTreeSet<_>>();
    if imported_headings.is_empty() {
        return Vec::new();
    }
    let mut unmatched = Vec::new();
    for page in pages {
        if !is_import_body_page(page, screenplay_body_start_page)
            || looks_like_cast_location_page(page)
        {
            continue;
        }
        let lines = page
            .layout_ready_lines
            .as_deref()
            .unwrap_or(&page.extracted_lines);
        for line in lines {
            let Some(candidate) = scene_heading_match_key(&line.text) else {
                continue;
            };
            if !imported_headings.contains(&candidate) {
                unmatched.push((page.page_number, line.x, line.y, line.text.clone()));
            }
        }
    }
    unmatched
}

pub(super) fn is_import_body_page(
    page: &PdfDebugPageRecord,
    screenplay_body_start_page: Option<usize>,
) -> bool {
    if let Some(status) = page.body_page_status {
        return matches!(status, PdfScreenplayPageStatus::Body);
    }
    screenplay_body_start_page.is_none_or(|start| page.page_number >= start)
}

fn page_has_unexpected_dialogue_indent(page: &PdfDebugPageRecord) -> bool {
    let lines = page
        .layout_ready_lines
        .as_deref()
        .unwrap_or(&page.extracted_lines);
    lines.iter().enumerate().any(|(index, line)| {
        (line.x < 36.0
            && !looks_like_scene_heading(&line.text)
            && line
                .text
                .chars()
                .filter(|character| character.is_alphanumeric())
                .count()
                >= 2)
            || is_dialogue_line_between_parentheticals(lines, index)
    })
}

pub(super) fn is_dialogue_line_between_parentheticals(
    lines: &[PdfDebugEvidenceLine],
    index: usize,
) -> bool {
    let Some(line) = lines.get(index) else {
        return false;
    };
    if !(90.0..140.0).contains(&line.x)
        || looks_like_scene_heading(&line.text)
        || line
            .text
            .chars()
            .filter(|character| character.is_alphanumeric())
            .count()
            < 3
    {
        return false;
    }
    let parenthetical = |candidate: &&PdfDebugEvidenceLine| {
        let text = candidate.text.trim();
        text.starts_with('(') && text.chars().any(char::is_alphabetic)
    };
    let before = lines[..index]
        .iter()
        .rev()
        .find(|candidate| (0.0..=28.0).contains(&(line.y - candidate.y)));
    let after = lines[index + 1..]
        .iter()
        .find(|candidate| (0.0..=28.0).contains(&(candidate.y - line.y)));
    before.as_ref().is_some_and(parenthetical) && after.as_ref().is_some_and(parenthetical)
}

fn canonical_scene_heading_text(text: &str) -> Option<String> {
    let mut words = text
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if words.len() >= 3 && is_mirrored_ocr_page_label(&words[0], &words[words.len() - 1]) {
        words.remove(0);
        words.pop();
    }
    let joined = words.join(" ");
    let without_section = strip_section_scene_number(&joined);
    if without_section != joined {
        words = without_section
            .split_whitespace()
            .map(str::to_owned)
            .collect();
    }
    if words
        .first()
        .is_some_and(|word| word.eq_ignore_ascii_case("SC"))
        && words.get(1).is_some_and(|word| {
            word.trim_matches(['#', '*', '.'])
                .chars()
                .all(|character| character.is_ascii_digit())
        })
    {
        words.drain(..2);
    } else if words.first().is_some_and(|word| {
        !word.is_empty() && word.chars().all(|character| character.is_ascii_digit())
    }) {
        words.remove(0);
    }
    if words.last().is_some_and(|word| {
        !word.is_empty() && word.chars().all(|character| character.is_ascii_digit())
    }) {
        words.pop();
    }
    let candidate = words.join(" ");
    let upper = candidate.to_ascii_uppercase();
    ["INT.", "EXT.", "INT./EXT.", "EXT./INT.", "I/E."]
        .iter()
        .any(|prefix| upper.starts_with(prefix))
        .then_some(candidate)
}

fn scene_heading_match_key(text: &str) -> Option<String> {
    let heading = canonical_scene_heading_text(text)?;
    Some(normalized_text(strip_trailing_day_marker(&heading)))
}

fn strip_trailing_day_marker(heading: &str) -> &str {
    let Some(open) = heading.rfind(" (") else {
        return heading;
    };
    let Some(marker) = heading[open + 2..].strip_suffix(')') else {
        return heading;
    };
    let mut words = marker.split_whitespace();
    let Some(daypart) = words.next() else {
        return heading;
    };
    if !matches!(daypart.to_ascii_uppercase().as_str(), "DAY" | "NIGHT") {
        return heading;
    }
    if words.next().is_some_and(|number| {
        number.is_empty() || !number.chars().all(|character| character.is_ascii_digit())
    }) || words.next().is_some()
    {
        return heading;
    }
    heading[..open].trim_end()
}

fn is_mirrored_ocr_page_label(first: &str, last: &str) -> bool {
    first.len() == 2
        && first.as_bytes()[0].is_ascii_alphabetic()
        && matches!(first.as_bytes()[1], b'0'..=b'9' | b'I' | b'i' | b'l' | b'|')
        && first.eq_ignore_ascii_case(last)
}

pub(super) fn title_page_metadata_issues(bundle: &PdfDebugBundle) -> Vec<String> {
    let mut issues = Vec::new();
    let title = normalized_text(&bundle.title_page.title);
    if (title.contains("RESHOTS") || title.contains("RESHOOTS")) && title.contains("NEWSCENES") {
        let pilot_candidate = bundle.pages.first().is_some_and(|page| {
            page.ocr_recognized_lines
                .iter()
                .any(|line| normalized_text(&line.text).trim_matches(['"', '“', '”']) == "PILOT")
        });
        issues.push(if pilot_candidate {
            format!(
                "Imported title {:?} resembles a revision/status label, while cover OCR also contains the separate label PILOT",
                truncate_debug_text(&bundle.title_page.title, 120)
            )
        } else {
            format!(
                "Imported title {:?} resembles a revision/status label",
                truncate_debug_text(&bundle.title_page.title, 120)
            )
        });
    }
    let author = normalized_text(&bundle.title_page.author);
    if author.contains("SHOOTINGSCRIPT") || author.contains("PRODUCTIONSCRIPT") {
        issues.push(format!(
            "Imported author {:?} contains a script-status label",
            truncate_debug_text(&bundle.title_page.author, 120)
        ));
    }
    let contact = normalized_text(&bundle.title_page.contact);
    if contact.contains("PRIORWRITTENCONSENT")
        || contact.contains("QUOTEDORPUBLISHED")
        || contact.contains("ALLRIGHTSRESERVED")
    {
        issues.push("Imported contact text contains a copyright or legal notice".into());
    }
    let title_and_contact = format!("{title} {contact}");
    if ["REVGREEN", "REVYELLOW", "REVPINK", "REVBLUE", "FULLWHITE"]
        .iter()
        .any(|marker| title_and_contact.contains(marker))
    {
        issues.push("Imported title or contact fields contain colored revision-page labels".into());
    }
    let draft_date = bundle.title_page.draft_date.trim();
    if draft_date.starts_with('/') || draft_date.contains("//") {
        issues.push(format!(
            "Imported draft date {draft_date:?} is malformed and may have come from PDF metadata"
        ));
    }
    if let Some(cover) = bundle.pages.first() {
        let cover_lines = cover
            .layout_ready_lines
            .as_deref()
            .unwrap_or(&cover.extracted_lines);
        let cover_date_lines = cover_lines
            .iter()
            .filter(|line| looks_like_cover_date_line(&line.text))
            .collect::<Vec<_>>();
        if let Some(date_line) = cover_date_lines
            .iter()
            .find(|line| contact.contains(&normalized_text(&line.text)))
        {
            issues.push(format!(
                "Imported contact contains a date-like cover line {:?}; it may belong in the draft-date field",
                truncate_debug_text(&date_line.text, 100)
            ));
        }
        if let Some(pdf_info) = bundle.pdf_document_info.as_ref()
            && let Some(creation_date) = pdf_info.creation_date_normalized.as_deref()
            && normalized_text(draft_date) == normalized_text(creation_date)
            && let Some(date_line) = cover_date_lines
                .iter()
                .find(|line| normalized_text(&line.text) != normalized_text(creation_date))
        {
            issues.push(format!(
                "Imported draft date {draft_date:?} matches the PDF creation date, while cover OCR contains a separate date-like line {:?}; the PDF timestamp may describe scanning or conversion",
                truncate_debug_text(&date_line.text, 100)
            ));
        }
    }
    if let Some(cover) = bundle.pages.first() {
        for line in cover
            .layout_ready_lines
            .as_deref()
            .unwrap_or(&cover.extracted_lines)
        {
            let title_contains_line = bundle
                .title_page
                .title
                .lines()
                .any(|title_line| normalized_text(title_line) == normalized_text(&line.text));
            let visible = line
                .text
                .chars()
                .filter(|character| !character.is_whitespace())
                .count();
            let alphanumeric = line
                .text
                .chars()
                .filter(|character| character.is_alphanumeric())
                .count();
            if title_contains_line
                && line.x < 140.0
                && (400.0..580.0).contains(&line.y)
                && visible <= 8
                && alphanumeric <= 3
            {
                issues.push(format!(
                    "Imported title includes a short, low-confidence OCR fragment {:?} from the lower-left cover at ({:.1}, {:.1})",
                    truncate_debug_text(&line.text, 60),
                    line.x,
                    line.y
                ));
                break;
            }
        }
    }
    issues
}

fn looks_like_cover_date_line(text: &str) -> bool {
    let normalized = normalized_text(text);
    let has_year = normalized.split_whitespace().any(|word| {
        word.trim_matches(|character: char| !character.is_ascii_digit())
            .len()
            == 4
            && word.chars().any(|character| character.is_ascii_digit())
    });
    if !has_year {
        return false;
    }
    let has_month_name = [
        "JANUARY",
        "FEBRUARY",
        "MARCH",
        "APRIL",
        "MAY",
        "JUNE",
        "JULY",
        "AUGUST",
        "SEPTEMBER",
        "OCTOBER",
        "NOVEMBER",
        "DECEMBER",
    ]
    .iter()
    .any(|month| normalized.contains(month));
    let separator_count = text
        .chars()
        .filter(|character| matches!(character, '/' | '-' | '.'))
        .count();
    has_month_name || separator_count >= 2
}

fn strip_section_scene_number(text: &str) -> &str {
    let text = text.trim_start();
    let Some(section) = text.chars().next() else {
        return text;
    };
    if !section.is_ascii_alphabetic() {
        return text;
    }
    let remainder = &text[section.len_utf8()..];
    let Some(number) = remainder.strip_prefix('(') else {
        return text;
    };
    let Some(close_index) = number.find(')') else {
        return text;
    };
    let scene_number = &number[..close_index];
    if scene_number.is_empty()
        || !scene_number
            .chars()
            .any(|character| character.is_ascii_digit())
        || !scene_number
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return text;
    }
    number[close_index + 1..].trim_start()
}
