use super::super::model::LineFragment;
use scrupulous_studio_doc::{Document, TitleField};

pub(in crate::pdf_import) fn extract_title_page(lines: &[LineFragment], doc: &mut Document) {
    let (cover_lines, cover_date) = isolate_centered_cover(lines);
    let normalized_lines = cover_lines
        .iter()
        .map(|line| {
            let mut normalized = line.clone();
            normalized.text =
                repair_title_word_spacing(&normalize_numeric_date_spacing(&line.text));
            normalized
        })
        .collect::<Vec<_>>();
    let normalized_lines = split_embedded_revision_stamps(normalized_lines);
    let lines = normalized_lines.as_slice();

    let mut title_lines = Vec::new();
    let mut credit_line = String::new();
    let mut author_lines = Vec::new();
    let mut source_lines = Vec::new();
    let mut bottom_lines = Vec::new();
    let mut contact_lines = Vec::new();
    let mut revision_lines = Vec::new();
    let mut additional_credits = Vec::new();

    let mut in_author_section = false;
    let mut footer_author_section = false;
    let mut in_source_section = false;
    let mut pending_secondary_credit: Option<(String, bool)> = None;
    let mut draft_date = cover_date.unwrap_or_default();
    let mut revision_date = None;
    let mut in_contact_section = false;

    for (line_index, line) in lines.iter().enumerate() {
        let writer_credit = writer_credit_at(lines, line_index);
        if let Some(date) = dated_revision_line(&line.text) {
            if revision_date
                .as_ref()
                .is_none_or(|current: &String| numeric_date_key(&date) > numeric_date_key(current))
            {
                revision_date = Some(date);
            }
            in_author_section = false;
            in_source_section = false;
            continue;
        }
        if is_revision_pages_line(&line.text) {
            continue;
        }
        if let Some((credit_label, retain_credit)) = pending_secondary_credit.take() {
            let name = line.text.trim();
            if retain_credit && !name.is_empty() {
                additional_credits.push(format!("{credit_label} {name}"));
            }
            continue;
        }
        let nearby_footer_author = in_author_section
            && footer_author_section
            && lines
                .get(line_index.saturating_sub(1))
                .is_some_and(|previous| {
                    previous.y > 580.0 && (0.0..=28.0).contains(&(line.y - previous.y))
                });
        if line.y > 580.0 && !nearby_footer_author && writer_credit.is_none() {
            bottom_lines.push(line.text.clone());
            in_author_section = false;
            in_source_section = false;
            continue;
        }

        let lower = line.text.trim().to_lowercase();
        if !author_lines.is_empty()
            && !credit_line
                .trim_end_matches(':')
                .eq_ignore_ascii_case("story by")
            && let Some((credit, author)) = writer_credit
            && credit
                .trim_end_matches(':')
                .eq_ignore_ascii_case("story by")
        {
            in_author_section = false;
            in_source_section = true;
            in_contact_section = false;
            source_lines.push(credit.to_string());
            if !author.is_empty() {
                source_lines.push(author.to_string());
            }
        } else if !(in_source_section && (lower == "by" || lower.starts_with("by ")))
            && let Some((credit, author)) = writer_credit
        {
            if !author_lines.is_empty() {
                additional_credits.push(format!("{credit_line}\n{}", author_lines.join(" ")));
                author_lines.clear();
            }
            credit_line = credit.to_string();
            if !author.is_empty() {
                author_lines.push(author.to_string());
            }
            in_author_section = true;
            footer_author_section = line.y > 580.0;
            in_source_section = false;
            in_contact_section = false;
        } else if is_secondary_credit_line(&lower) {
            in_author_section = false;
            in_source_section = false;
            if lower.ends_with(" by")
                || lower.ends_with(':')
                || lower.ends_with(" producer")
                || lower.ends_with(" producers")
            {
                // Consume the optional name on the following line so production credits such
                // as "Director: Matt Reeves" cannot leak into the screenplay's source field.
                // Source is reserved for material the screenplay is based on; writer credits
                // are handled separately by `writer_credit_at` above.
                pending_secondary_credit = Some((line.text.trim().to_string(), false));
            }
        } else if is_date_only_line(&line.text) {
            if let Some(date) = find_date_in_str(&line.text) {
                draft_date = date;
            }
        } else if is_partial_month_day_line(&line.text) {
            in_author_section = false;
            in_source_section = false;
        } else if is_month_name_line(&line.text) {
            in_author_section = false;
            in_source_section = false;
        } else if is_draft_metadata_line(&line.text) {
            in_author_section = false;
            in_source_section = false;
            if let Some(date) = find_date_in_str(&line.text) {
                draft_date = date;
            }
        } else if is_episode_identifier(&line.text) {
            in_author_section = false;
            in_source_section = false;
        } else if is_production_status_line(&line.text) {
            in_author_section = false;
            in_source_section = false;
            in_contact_section = false;
        } else if matches!(
            lower.trim_matches(['(', ')', '"', '“', '”']),
            "pilot" | "pilot episode"
        ) {
            title_lines.push(line.text.trim().to_string());
            in_author_section = false;
            in_source_section = false;
        } else if in_author_section && is_isolated_copyright_mark(&line.text) {
            // OCR commonly reads a small copyright glyph as a standalone C.
            // Keep it out of the writer's name while retaining the raw line in debug evidence.
        } else if in_author_section && matches!(lower.as_str(), "&" | "and") {
            author_lines.push(line.text.trim().to_string());
        } else if is_noise_contact_fragment(&line.text) {
            in_author_section = false;
            in_source_section = false;
        } else if is_contact_line(&line.text)
            || lines.get(line_index + 1).is_some_and(|next| {
                is_contact_line(&next.text)
                    && matches!(
                        line.text.to_lowercase().trim(),
                        "bojack" | "script" | "studio"
                    )
            })
        {
            in_author_section = false;
            in_source_section = false;
            in_contact_section = true;
            contact_lines.push(line.text.trim().to_string());
        } else if is_source_intro(&line.text) {
            in_author_section = false;
            in_source_section = true;
            in_contact_section = false;
            source_lines.push(line.text.trim().to_string());
        } else if in_source_section {
            source_lines.push(line.text.trim().to_string());
        } else if in_author_section {
            let t = line.text.trim();
            author_lines.push(t.to_string());
        } else if is_revision_stamp_line(line.text.trim()) {
            revision_lines.push(line.text.trim().trim_end_matches(['.', ' ']).to_string());
        } else if in_contact_section {
            contact_lines.push(line.text.trim().to_string());
        } else {
            title_lines.push(line.text.trim().to_string());
        }
    }

    for bline in bottom_lines {
        if let Some(date) = dated_revision_line(&bline) {
            if revision_date
                .as_ref()
                .is_none_or(|current| numeric_date_key(&date) > numeric_date_key(current))
            {
                revision_date = Some(date);
            }
            continue;
        }
        if is_revision_stamp_line(&bline) {
            revision_lines.push(bline.trim().trim_end_matches(['.', ' ']).to_string());
            continue;
        }
        let mut remaining = bline.clone();
        if let Some(date_str) = find_date_in_str(&bline) {
            draft_date = date_str.clone();
            if is_fuzzy_month_date_only(&bline) {
                remaining.clear();
            } else {
                remaining = remaining.replace(&date_str, "").trim().to_string();
            }
        }
        if is_draft_metadata_line(&bline) || is_legal_notice_line(&remaining) {
            continue;
        }
        if is_noise_contact_fragment(&remaining) {
            continue;
        }
        if !remaining.is_empty() {
            let rem_lower = remaining.to_lowercase();
            if rem_lower.starts_with("an animated")
                || rem_lower.starts_with("a limited-series")
                || rem_lower.starts_with("a feature")
                || rem_lower.starts_with("a comedy")
            {
                source_lines.push(remaining);
            } else {
                contact_lines.push(remaining);
            }
        }
    }

    if let Some(date) = revision_date {
        draft_date = date;
    }
    if !revision_lines.is_empty() && draft_date.is_empty() {
        let revision_label = revision_lines.join("; ");
        draft_date = revision_label;
    }

    source_lines.extend(additional_credits);
    // A labelled logo or scan artifact is not a title when a credited title is present.
    // Retain it as a fallback if it is the only available title text.
    if !credit_line.is_empty()
        && title_lines
            .iter()
            .any(|line| !is_cover_artifact_label(line) && has_readable_title_text(line))
    {
        title_lines.retain(|line| !is_cover_artifact_label(line));
    }
    if title_lines
        .iter()
        .any(|line| line.chars().count() > 2 && has_readable_title_text(line))
    {
        title_lines.retain(|line| {
            line.chars().count() > 2
                || (!line.contains(['?', '\u{fffd}']) && !is_isolated_copyright_mark(line))
        });
    }
    let title = close_unmatched_title_quotes(&sanitize_title_field(&title_lines.join("\n")));
    let title = repair_title_possessive_s(&title);
    let author = sanitize_title_field(&author_lines.join(" "))
        .trim_end_matches(|c: char| c == '©' || c.is_whitespace())
        .to_string();
    let source = sanitize_title_field(&source_lines.join("\n"));
    let credit = sanitize_title_field(&credit_line);
    let draft_date = sanitize_title_field(&draft_date);
    let contact = sanitize_title_field(&contact_lines.join("\n"));

    if has_readable_title_text(&title) {
        doc.title_page.title = title;
    }
    if !credit.is_empty() {
        doc.title_page.credit = credit;
    }
    if !author.is_empty() {
        doc.title_page.author = author;
    }
    if !source.is_empty() {
        doc.title_page.source = source;
    }
    if !draft_date.is_empty() {
        doc.title_page.draft_date = draft_date;
    }
    if !contact.is_empty() {
        doc.title_page.contact = contact;
    }

    for field in TitleField::ALL {
        let value = doc.title_page.text(field);
        if value.is_empty() {
            continue;
        }
        let styles: Option<Vec<_>> = value
            .lines()
            .map(|value| {
                lines
                    .iter()
                    .enumerate()
                    .find(|(index, line)| {
                        line.text.trim().eq_ignore_ascii_case(value)
                            || matches!(field, TitleField::Credit | TitleField::Author)
                                && writer_credit_at(lines, *index).is_some_and(
                                    |(credit, author)| {
                                        let source = if field == TitleField::Credit {
                                            credit
                                        } else {
                                            author
                                        };
                                        source.eq_ignore_ascii_case(value)
                                    },
                                )
                    })
                    .map(|(_, line)| line.style)
            })
            .collect();
        if let Some(style) = styles
            .into_iter()
            .flatten()
            .reduce(|a, b| a.intersection(b))
        {
            let mut format = doc.title_page.format(field);
            format.style = style;
            doc.title_page.formats.insert(field, format);
        }
    }
    doc.include_title_page = true;
}

/// Production covers often put staff credits and revision logs in side columns.
/// Use the centered block only when those columns and a centered writing credit
/// provide independent evidence of that layout.
fn isolate_centered_cover(lines: &[LineFragment]) -> (Vec<LineFragment>, Option<String>) {
    let has_side_credits = lines.iter().any(|line| {
        let text = line.text.trim().to_ascii_lowercase();
        line.min_x < 150.0
            && (text.starts_with("executive producer")
                || text.starts_with("production company")
                || text.starts_with("director:"))
    });
    let has_center_credit = lines.iter().any(|line| {
        (190.0..=400.0).contains(&line.min_x)
            && (180.0..=570.0).contains(&line.y)
            && split_writer_credit(&line.text).is_some()
    });
    if !has_side_credits || !has_center_credit {
        return (lines.to_vec(), None);
    }
    let date = lines.iter().enumerate().find_map(|(index, line)| {
        let upper = line.text.to_ascii_uppercase();
        (upper.contains("SHOOTING SCRIPT") || upper.contains("FINAL DRAFT"))
            .then(|| {
                find_date_in_str(&line.text).or_else(|| {
                    lines
                        .get(index + 1)
                        .filter(|next| (0.0..=24.0).contains(&(next.y - line.y)))
                        .and_then(|next| find_date_in_str(&next.text))
                })
            })
            .flatten()
    });
    let center = lines
        .iter()
        .filter(|line| (190.0..=400.0).contains(&line.min_x) && (100.0..=580.0).contains(&line.y))
        .cloned()
        .collect();
    (center, date)
}

pub(in crate::pdf_import) fn has_title_page_credit(lines: &[LineFragment]) -> bool {
    (0..lines.len()).any(|index| {
        writer_credit_at(lines, index)
            .is_some_and(|(label, _)| !label.trim_end_matches(':').eq_ignore_ascii_case("by"))
    })
}

fn writer_credit_at(lines: &[LineFragment], index: usize) -> Option<(&str, &str)> {
    let line = lines.get(index)?;
    if let Some(credit) = split_writer_credit(&line.text) {
        return Some(credit);
    }

    // A missing doubled T can come from the artwork or OCR. Require a standalone
    // label with a readable title above and a nearby name below before accepting it.
    let label = line.text.trim();
    if !label
        .trim_end_matches(':')
        .eq_ignore_ascii_case("writen by")
    {
        return None;
    }
    let title = lines.get(index.checked_sub(1)?)?;
    let author = lines.get(index + 1)?;
    ((0.0..=110.0).contains(&(line.y - title.y))
        && (0.0..=44.0).contains(&(author.y - line.y))
        && has_readable_title_text(&title.text)
        && has_readable_title_text(&author.text)
        && author.text.split_whitespace().nth(1).is_some()
        && !is_contact_line(&author.text))
    .then_some((label, ""))
}

fn split_writer_credit(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    for label in [
        "written and created by",
        "created and written by",
        "created & written by",
        "written & created by",
        "created & co-written by",
        "written by",
        "created by",
        "teleplay by",
        "screenplay by",
        "story by",
        "by",
    ] {
        if let Some(rest) = lower.strip_prefix(label)
            && (rest.is_empty() || rest.starts_with(':') || rest.starts_with(char::is_whitespace))
        {
            let credit_end = label.len() + usize::from(rest.starts_with(':'));
            return Some((&text[..credit_end], text[credit_end..].trim()));
        }
    }
    None
}

fn dated_revision_line(text: &str) -> Option<String> {
    let date = find_date_in_str(text)?;
    numeric_date_key(&date)?;
    let label = text
        .strip_prefix(&date)
        .or_else(|| text.strip_suffix(&date))?
        .trim()
        .trim_matches('-')
        .trim();
    let lower = label
        .trim_start_matches(|character: char| !character.is_alphanumeric())
        .to_ascii_lowercase();
    let color_label = lower.strip_prefix("double ").unwrap_or(&lower);
    let mut words = color_label.split_whitespace();
    let color = words.next()?;
    let is_color = [
        "white",
        "blue",
        "pink",
        "yellow",
        "green",
        "goldenrod",
        "buff",
        "salmon",
        "cherry",
    ]
    .contains(&color);
    let is_color_revision = is_color
        && words.all(|word| {
            let word = word.trim_matches([':', '.', '-']);
            matches!(
                word,
                "" | "page"
                    | "pages"
                    | "draft"
                    | "revision"
                    | "revisions"
                    | "revised"
                    | "rev"
                    | "script"
            )
        });
    (is_color_revision || is_revision_stamp_line(label) || is_draft_metadata_line(label))
        .then_some(date)
}

fn numeric_date_key(text: &str) -> Option<(u16, u8, u8)> {
    let parts = text.split(['/', '-', '.']).collect::<Vec<_>>();
    if parts.len() != 3 {
        return None;
    }
    let mut year = parts[2].parse::<u16>().ok()?;
    if parts[2].len() == 2 {
        year += if year >= 70 { 1900 } else { 2000 };
    }
    Some((year, parts[0].parse().ok()?, parts[1].parse().ok()?))
}

fn normalize_numeric_date_spacing(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if character.is_whitespace() {
            let previous = result.chars().last();
            let next = characters
                .clone()
                .find(|character| !character.is_whitespace());
            if (previous == Some('/') && next.is_some_and(|c| c.is_ascii_digit()))
                || (previous.is_some_and(|c| c.is_ascii_digit()) && next == Some('/'))
            {
                continue;
            }
        }
        result.push(character);
    }
    let mut normalized_date = false;
    let normalized = result
        .split_whitespace()
        .map(|token| {
            let separators = token
                .chars()
                .filter(|character| matches!(character, '/' | '-' | '.'))
                .count();
            if separators != 2
                || !token.chars().all(|character| {
                    character.is_ascii_digit()
                        || matches!(
                            character,
                            '/' | '-' | '.' | 'O' | 'o' | 'I' | 'l' | '|' | 'S' | 's' | '§'
                        )
                })
            {
                return token.to_owned();
            }
            let repaired = token
                .chars()
                .map(|character| match character {
                    'O' | 'o' => '0',
                    'I' | 'l' | '|' => '1',
                    'S' | 's' => '5',
                    '§' => '8',
                    _ => character,
                })
                .collect::<String>();
            normalized_date |= repaired != token;
            repaired
        })
        .collect::<Vec<_>>()
        .join(" ");
    if normalized_date { normalized } else { result }
}

pub(in crate::pdf_import) fn is_revision_stamp_line(text: &str) -> bool {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if !(2..=8).contains(&tokens.len()) {
        return false;
    }
    let clean_token = |token: &str| {
        token
            .trim_matches(|c: char| !c.is_ascii_alphanumeric())
            .to_ascii_uppercase()
    };
    let first = clean_token(tokens[0]);
    let revision_prefix = matches!(first.as_str(), "REV" | "REVISION" | "REVISED" | "FULL");
    let color_index = usize::from(revision_prefix);
    let Some(color) = tokens.get(color_index).map(|token| clean_token(token)) else {
        return false;
    };
    const REVISION_COLORS: &[&str] = &[
        "WHITE",
        "BLUE",
        "PINK",
        "YELLOW",
        "GREEN",
        "GOLDENROD",
        "BUFF",
        "SALMON",
        "CHERRY",
    ];
    REVISION_COLORS.contains(&color.as_str())
        && (revision_prefix
            || tokens.iter().skip(color_index + 1).any(|token| {
                matches!(
                    clean_token(token).as_str(),
                    "DRAFT" | "REV" | "REVISION" | "REVISED" | "AMENDMENT" | "AMENDS"
                )
            })
            || find_date_in_str(text).is_some())
}

fn split_embedded_revision_stamps(lines: Vec<LineFragment>) -> Vec<LineFragment> {
    let mut separated = Vec::with_capacity(lines.len());
    for line in lines {
        let split = line.text.char_indices().find_map(|(index, character)| {
            if !character.is_whitespace() {
                return None;
            }
            let suffix_start = line.text[index..]
                .find(|character: char| !character.is_whitespace())
                .map(|offset| index + offset)?;
            let prefix = line.text[..suffix_start].trim_end();
            let suffix = line.text[suffix_start..].trim();
            let first = suffix
                .split_whitespace()
                .next()?
                .trim_matches(|character: char| !character.is_ascii_alphanumeric())
                .to_ascii_uppercase();
            (!prefix.is_empty()
                && matches!(first.as_str(), "REV" | "REVISION" | "REVISED" | "FULL")
                && is_revision_stamp_line(suffix))
            .then_some((prefix.to_owned(), suffix.to_owned()))
        });
        if let Some((left, right)) = split {
            let mut left_line = line.clone();
            left_line.text = left;
            let mut revision_line = line;
            revision_line.text = right;
            separated.push(left_line);
            separated.push(revision_line);
        } else {
            separated.push(line);
        }
    }
    separated
}

fn is_secondary_credit_line(lowercase_text: &str) -> bool {
    lowercase_text.starts_with("ep:")
        || lowercase_text.starts_with("nw/ep:")
        || lowercase_text.starts_with("director:")
        || [
            "directed by",
            "produced by",
            "executive producer",
            "executive producers",
            "co-executive producer",
            "co-executive producers",
            "supervising producer",
            "supervising producers",
            "current revision by",
            "current revisions by",
        ]
        .iter()
        .any(|label| lowercase_text == *label || lowercase_text.starts_with(&format!("{label} ")))
}

fn is_source_intro(text: &str) -> bool {
    let lowercase_text = text.trim().to_lowercase();
    [
        "based on",
        "adapted from",
        "an animated",
        "a limited-series",
        "a feature",
        "a comedy-horror",
    ]
    .iter()
    .any(|marker| lowercase_text.starts_with(marker))
}

fn is_cover_artifact_label(text: &str) -> bool {
    let normalized = text.trim().to_ascii_lowercase();
    let words = normalized.split_whitespace().collect::<Vec<_>>();
    matches!(
        words.as_slice(),
        ["logo" | "watermark"]
            | ["logo", "mark" | "placeholder"]
            | ["page" | "scan", "noise" | "artifact" | "artifacts"]
    )
}

fn is_draft_metadata_line(text: &str) -> bool {
    let lowercase_text = text.to_lowercase();
    [
        "draft",
        "revision",
        "revised",
        "final script",
        "production script",
        "shooting script",
        "pink pages",
        "pilot presentation",
    ]
    .iter()
    .any(|marker| lowercase_text.contains(marker))
        || matches!(
            lowercase_text.trim(),
            "locked" | "record" | "animation" | "re-shoots & new scenes" | "reshoots & new scenes"
        )
}

/// Some handwritten script titles lose their apostrophe and are grouped as three tokens,
/// such as `DAWSON S CREEK`. Repair only that isolated middle `S` pattern in a title line.
fn repair_title_possessive_s(title: &str) -> String {
    title
        .lines()
        .map(|line| {
            let words = line.split_whitespace().collect::<Vec<_>>();
            if words.len() == 3
                && words[0].chars().count() >= 3
                && words[1].eq_ignore_ascii_case("s")
                && words[0].chars().all(char::is_alphabetic)
                && words[2].chars().all(char::is_alphabetic)
            {
                format!("{}'S {}", words[0], words[2])
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_production_status_line(text: &str) -> bool {
    let normalized = text.trim().to_ascii_lowercase();
    [
        "shooting script",
        "production script",
        "final script",
        "pink pages",
        "re-shoots & new scenes",
        "reshoots & new scenes",
    ]
    .iter()
    .any(|label| {
        normalized == *label
            || normalized
                .strip_prefix(label)
                .is_some_and(|suffix| suffix.starts_with([' ', ':', '-', '–', '—']))
    })
}

fn is_legal_notice_line(text: &str) -> bool {
    let trimmed = text.trim();
    let lowercase = trimmed.to_ascii_lowercase();
    lowercase.starts_with('©')
        || lowercase.starts_with("(c)")
        || trimmed.starts_with('|')
        || lowercase.contains("prior written consent")
        || lowercase.contains("may be performed, reproduced")
        || lowercase.contains("all rights reserved")
}

fn is_episode_identifier(text: &str) -> bool {
    let normalized = text
        .trim()
        .trim_matches(['(', ')'])
        .trim()
        .to_ascii_lowercase();
    if let Some(number) = normalized
        .strip_prefix("prod.")
        .or_else(|| normalized.strip_prefix("production"))
    {
        let number = number.trim().trim_start_matches(['#', ':', ' ']);
        if !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    if let Some(episode_number) = normalized
        .strip_prefix("episode ")
        .or_else(|| normalized.strip_prefix("formerly #"))
        .or_else(|| normalized.strip_prefix("formerly episode "))
    {
        let episode_number = episode_number
            .trim()
            .strip_prefix('#')
            .unwrap_or(episode_number.trim());
        return !episode_number.is_empty()
            && episode_number
                .chars()
                .all(|character| character.is_ascii_digit());
    }

    let mut parts = text.split_whitespace();
    let Some(series_code) = parts.next() else {
        return false;
    };
    let Some(episode_number) = parts.next() else {
        return false;
    };
    let episode_number = episode_number.strip_prefix('#').unwrap_or(episode_number);
    parts.next().is_none()
        && (2..=5).contains(&series_code.len())
        && series_code
            .chars()
            .all(|character| character.is_ascii_uppercase())
        && !episode_number.is_empty()
        && episode_number
            .chars()
            .all(|character| character.is_ascii_digit())
}

fn is_revision_pages_line(text: &str) -> bool {
    const REVISION_COLORS: &[&str] = &[
        "white",
        "blue",
        "pink",
        "yellow",
        "green",
        "goldenrod",
        "buff",
        "salmon",
        "cherry",
    ];
    let mut normalized = text
        .trim()
        .trim_start_matches(|character: char| !character.is_alphanumeric())
        .to_ascii_lowercase();
    if let Some(rest) = normalized.strip_prefix("double ") {
        normalized = rest.to_owned();
    }

    let mut words = normalized.split_whitespace();
    let Some(color) = words.next() else {
        return false;
    };
    REVISION_COLORS.contains(&color)
        && words.next().is_some_and(|word| {
            matches!(
                word.trim_end_matches([':', '.']),
                "page" | "pages" | "script" | "draft" | "revision" | "revisions" | "revised"
            )
        })
}

fn close_unmatched_title_quotes(title: &str) -> String {
    title
        .split('\n')
        .map(|line| {
            let open_curly = line.chars().filter(|character| *character == '“').count();
            let close_curly = line.chars().filter(|character| *character == '”').count();
            let plain_quotes = line.chars().filter(|character| *character == '"').count();
            let mut corrected = line.to_owned();
            if open_curly > close_curly {
                corrected.push('”');
            }
            if plain_quotes % 2 == 1 {
                corrected.push('"');
            }
            corrected
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_contact_line(text: &str) -> bool {
    let lowercase_text = text.to_lowercase();
    lowercase_text.contains("production")
        || lowercase_text.trim() == "llc"
        || lowercase_text.contains("@")
        || [
            " drive",
            " street",
            " avenue",
            " road",
            " boulevard",
            " suite",
        ]
        .iter()
        .any(|marker| lowercase_text.contains(marker))
        || (text.chars().any(|character| character.is_ascii_digit()) && text.contains(','))
}

fn is_date_only_line(text: &str) -> bool {
    if is_fuzzy_month_date_only(text) {
        return true;
    }
    let Some(date) = find_date_in_str(text) else {
        return false;
    };
    text.replace(&date, "")
        .trim_matches(|character: char| !character.is_alphanumeric())
        .is_empty()
}

fn is_fuzzy_month_date_only(text: &str) -> bool {
    matches!(text.split_whitespace().count(), 2 | 3) && repair_ocr_month_date(text).is_some()
}

pub(super) fn is_partial_month_day_line(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let Some(month) = words.next() else {
        return false;
    };
    let Some(day) = words.next() else {
        return false;
    };
    let day = day.trim_end_matches([',', '.']).to_ascii_lowercase();
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| day.strip_suffix(suffix))
        .unwrap_or(&day);
    words.next().is_none()
        && is_month_name_line(month)
        && digits.len() <= 2
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && digits
            .parse::<u8>()
            .is_ok_and(|day| (1..=31).contains(&day))
}

fn is_month_name_line(text: &str) -> bool {
    [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ]
    .contains(&text.trim().to_ascii_lowercase().as_str())
}

fn is_noise_contact_fragment(text: &str) -> bool {
    let trimmed = text.trim();
    let visible = trimmed.chars().filter(|c| !c.is_whitespace()).count();
    let alphanumeric = trimmed.chars().filter(|c| c.is_alphanumeric()).count();
    (alphanumeric == 0 || (visible <= 12 && alphanumeric * 2 < visible))
        || (trimmed.len() <= 2 && trimmed.chars().all(char::is_lowercase))
        || is_short_punctuated_ocr_fragment(trimmed)
        || is_numbered_revision_line(trimmed)
}

fn is_short_punctuated_ocr_fragment(text: &str) -> bool {
    let visible = text
        .chars()
        .filter(|character| !character.is_whitespace())
        .count();
    let alphanumeric = text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .count();
    let tokens = text.split_whitespace().collect::<Vec<_>>();
    visible <= 8
        && alphanumeric <= 3
        && tokens.len() >= 2
        && text
            .chars()
            .any(|character| !character.is_alphanumeric() && !character.is_whitespace())
}

fn is_isolated_copyright_mark(text: &str) -> bool {
    matches!(text.trim(), "C" | "©")
}

fn is_numbered_revision_line(text: &str) -> bool {
    let parts: Vec<&str> = text.split(',').map(str::trim).collect();
    parts.len() >= 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 4
                && part
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric())
                && part.chars().any(|character| character.is_ascii_digit())
        })
}

pub(in crate::pdf_import) fn sanitize_title_field(s: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect();
    let mut clean = clean
        .split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n");
    if clean.len() > 8000 {
        let mut idx = 8000;
        while !clean.is_char_boundary(idx) {
            idx = idx.saturating_sub(1);
        }
        clean.truncate(idx);
    }
    clean
}

pub(in crate::pdf_import) fn has_readable_title_text(title: &str) -> bool {
    if title.trim().chars().count() > 180 {
        return false;
    }
    if title
        .chars()
        .any(|character| matches!(character, '<' | '>'))
    {
        return false;
    }

    let trimmed = title.trim();
    let initialism_letters = trimmed
        .chars()
        .filter(|character| character.is_ascii_alphabetic())
        .count();
    if (2..=6).contains(&initialism_letters)
        && trimmed.chars().all(|character| {
            character.is_ascii_uppercase() || character == '.' || character.is_whitespace()
        })
    {
        return true;
    }

    let visible_characters = title.chars().filter(|character| !character.is_whitespace());
    let mut visible_count = 0;
    let mut letter_count = 0;
    for character in visible_characters {
        visible_count += 1;
        letter_count += usize::from(character.is_alphabetic());
    }
    letter_count >= 3 && letter_count * 20 >= visible_count * 11
}

fn repair_title_word_spacing(text: &str) -> String {
    let mut repaired = String::with_capacity(text.len());
    let mut lowercase_run = 0_usize;
    let mut previous_lowercase = false;
    for character in text.chars() {
        if previous_lowercase
            && character.is_ascii_uppercase()
            && lowercase_run >= 2
            && !repaired.chars().last().is_some_and(char::is_whitespace)
        {
            repaired.push(' ');
        }
        repaired.push(character);
        if character.is_ascii_lowercase() {
            lowercase_run += 1;
        } else {
            lowercase_run = 0;
        }
        previous_lowercase = character.is_ascii_lowercase();
    }
    repaired
}

pub(in crate::pdf_import) fn find_date_in_str(s: &str) -> Option<String> {
    let normalized = normalize_numeric_date_spacing(s);
    let s = normalized.as_str();
    for part in s.split_whitespace() {
        let clean = part.trim_matches(|c: char| !c.is_ascii_digit());
        let Some(separator) = clean.chars().find(|c| matches!(c, '/' | '-' | '.')) else {
            continue;
        };
        let components = clean.split(separator).collect::<Vec<_>>();
        if components.len() == 3
            && components[0].len() <= 2
            && components[1].len() <= 2
            && matches!(components[2].len(), 2 | 4)
            && components.iter().all(|component| {
                !component.is_empty()
                    && component
                        .chars()
                        .all(|character| character.is_ascii_digit())
            })
            && components[0]
                .parse::<u8>()
                .is_ok_and(|month| (1..=12).contains(&month))
            && components[1]
                .parse::<u8>()
                .is_ok_and(|day| (1..=31).contains(&day))
        {
            return Some(clean.to_string());
        }
    }
    if let Some(date) = repair_ocr_month_date(s) {
        return Some(date);
    }
    // Match Month Year and Month Day, Year as complete tokens, preserving their case.
    let words = s.split_whitespace().collect::<Vec<_>>();
    // Day-first dates are common on shooting covers, including ordinal days.
    for triple in words.windows(3) {
        let day = triple[0]
            .trim_matches(|c: char| !c.is_ascii_alphanumeric())
            .to_ascii_lowercase();
        let digits = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|suffix| day.strip_suffix(suffix))
            .unwrap_or(&day);
        if digits
            .parse::<u8>()
            .is_ok_and(|day| (1..=31).contains(&day))
            && is_month_name_line(triple[1].trim_end_matches(','))
            && triple[2].trim_end_matches(['.', ',']).len() == 4
            && triple[2]
                .trim_end_matches(['.', ','])
                .bytes()
                .all(|c| c.is_ascii_digit())
        {
            return Some(triple.join(" "));
        }
    }
    let is_year = |word: &str| {
        let digits = word.trim_end_matches(['.', ',', ')']);
        digits.len() == 4 && digits.bytes().all(|byte| byte.is_ascii_digit())
    };
    for (index, month) in words.iter().enumerate() {
        if !is_month_name_line(month.trim_start_matches('(')) {
            continue;
        }
        let Some(&next) = words.get(index + 1) else {
            break;
        };
        if is_year(next) {
            return Some(words[index..=index + 1].join(" "));
        }
        let day_token = next.trim_end_matches(',');
        let day_digits = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|suffix| {
                day_token
                    .to_ascii_lowercase()
                    .strip_suffix(suffix)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| day_token.to_owned());
        if day_digits
            .parse::<u8>()
            .is_ok_and(|day| (1..=31).contains(&day))
            && words.get(index + 2).is_some_and(|year| is_year(year))
        {
            return Some(words[index..=index + 2].join(" "));
        }
    }
    None
}

/// OCR often turns script-font month names into near-matches (for example, JANUARY into
/// SAMUARY). Repair only when the token is followed by a valid day and four-digit year, so
/// ordinary screenplay prose and titles are never rewritten as dates.
fn repair_ocr_month_date(text: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let words = text.split_whitespace().collect::<Vec<_>>();
    for index in 0..words.len().saturating_sub(1) {
        let candidate = words[index]
            .trim_matches(|character: char| !character.is_ascii_alphabetic())
            .to_ascii_lowercase();
        if candidate.len() < 5 {
            continue;
        }
        let (day_token, year_token) = if let Some((day, year)) = words[index + 1].split_once(',')
            && !year.is_empty()
        {
            (day, year)
        } else if let Some(year) = words.get(index + 2) {
            (words[index + 1].trim_end_matches(','), *year)
        } else {
            continue;
        };
        let day_token = day_token
            .trim_matches(|character: char| !character.is_ascii_alphanumeric())
            .to_ascii_lowercase();
        let day_digits = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|suffix| day_token.strip_suffix(suffix).map(str::to_owned))
            .unwrap_or(day_token);
        let year = year_token.trim_matches(|character: char| !character.is_ascii_digit());
        if !day_digits
            .parse::<u8>()
            .is_ok_and(|day| (1..=31).contains(&day))
            || year.len() != 4
            || !year.bytes().all(|byte| byte.is_ascii_digit())
        {
            continue;
        }
        let mut best = None;
        let mut tied = false;
        for month in MONTHS {
            let distance = ascii_edit_distance(&candidate, &month.to_ascii_lowercase());
            match best {
                None => best = Some((month, distance)),
                Some((_, best_distance)) if distance < best_distance => {
                    best = Some((month, distance));
                    tied = false;
                }
                Some((_, best_distance)) if distance == best_distance => tied = true,
                _ => {}
            }
        }
        if let Some((month, distance)) = best
            && distance <= 3
            && !tied
        {
            return Some(format!("{month} {}, {year}", day_digits));
        }
    }
    None
}

fn ascii_edit_distance(left: &str, right: &str) -> usize {
    let mut previous = (0..=right.len()).collect::<Vec<_>>();
    let mut current = vec![0; right.len() + 1];
    for (left_index, left_byte) in left.bytes().enumerate() {
        current[0] = left_index + 1;
        for (right_index, right_byte) in right.bytes().enumerate() {
            current[right_index + 1] = (previous[right_index + 1] + 1)
                .min(current[right_index] + 1)
                .min(previous[right_index] + usize::from(left_byte != right_byte));
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()]
}
