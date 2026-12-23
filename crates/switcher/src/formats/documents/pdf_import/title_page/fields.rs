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
    let normalized_lines =
        join_revision_page_rows(split_embedded_revision_stamps(normalized_lines));
    let lines = normalized_lines.as_slice();
    let day_first = cover_lines.iter().any(|line| {
        find_date_in_str(&line.text)
            .as_deref()
            .and_then(numeric_date_parts)
            .is_some_and(|(first, _, _)| first > 12)
    });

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
    let mut legal_footer = None;

    for (line_index, line) in lines.iter().enumerate() {
        if line.y > 580.0
            && (is_legal_notice_line(&line.text)
                || legal_footer.is_some_and(|(y, x): (f32, f32)| {
                    (0.0..=19.0).contains(&(line.y - y))
                        && ((line.min_x - x).abs() <= 12.0
                            || ((190.0..=400.0).contains(&line.min_x)
                                && line.text.trim_end().ends_with('.')
                                && line.text.split_whitespace().nth(1).is_none()
                                && lines.get(line_index + 1).is_some_and(|next| {
                                    (0.0..=24.0).contains(&(next.y - line.y))
                                        && is_legal_notice_line(&next.text)
                                })))
                }))
        {
            legal_footer = Some((line.y, line.min_x));
            continue;
        }
        let writer_credit = writer_credit_at(lines, line_index).or_else(|| {
            author_lines
                .is_empty()
                .then(|| revision_credit(&line.text))
                .flatten()
        });
        if let Some(date) = dated_revision_line(&line.text) {
            if revision_date.as_ref().is_none_or(|current: &String| {
                date_key(&date, day_first) > date_key(current, day_first)
            }) {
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
        } else if let Some((label, name)) = revision_credit(&line.text) {
            in_author_section = false;
            in_source_section = false;
            if name.is_empty() {
                pending_secondary_credit = Some((label.to_owned(), false));
            }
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
            if let Some(date) = find_date_in_str(&line.text)
                && (draft_date.is_empty()
                    || date_key(&date, day_first) >= date_key(&draft_date, day_first))
            {
                draft_date = date;
            }
            in_author_section = false;
            in_source_section = false;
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
        } else if !title_lines.is_empty() && is_outline_label(&line.text) {
            if let Some(date) = find_date_in_str(&line.text) {
                draft_date = date;
            }
            in_author_section = false;
            in_source_section = false;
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

    if let Some(date) = revision_date
        && (draft_date.is_empty() || date_key(&date, day_first) > date_key(&draft_date, day_first))
    {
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
        [
            "SHOOTING SCRIPT",
            "PRODUCTION SCRIPT",
            "PRODUCTION DRAFT",
            "FINAL DRAFT",
        ]
        .iter()
        .any(|label| upper.contains(label))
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
    let latest_revision = join_revision_page_rows(lines.to_vec())
        .iter()
        .filter(|line| line.y > 500.0)
        .filter_map(|line| dated_revision_line(&normalize_numeric_date_spacing(&line.text)))
        .max_by_key(|date| date_key(date, false));
    let date = match (date, latest_revision) {
        (Some(draft), Some(revision)) if date_key(&draft, false) >= date_key(&revision, false) => {
            Some(draft)
        }
        (draft, revision) => revision.or(draft),
    };
    let center = lines
        .iter()
        .filter(|line| {
            let x = line.min_x;
            (100.0..=580.0).contains(&line.y)
                && ((190.0..=400.0).contains(&x)
                    || (125.0..190.0).contains(&x) && line.text.starts_with(['"', '“']))
        })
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

pub(in crate::pdf_import) fn is_cover_credit_line(text: &str) -> bool {
    split_writer_credit(text).is_some_and(|(label, author)| {
        !label.eq_ignore_ascii_case("by")
            || author.is_empty()
            || author.starts_with(char::is_uppercase)
    }) || revision_credit(text).is_some()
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
    split_credit(
        text,
        &[
            "written and created by",
            "created and written by",
            "created & written by",
            "written & created by",
            "created & co-written by",
            "written by",
            "created by",
            "teleplay by",
            "a screenplay by",
            "screenplay by",
            "original story by",
            "story pitch by",
            "story by",
            "by",
        ],
    )
}

fn revision_credit(text: &str) -> Option<(&str, &str)> {
    split_credit(
        text,
        &[
            "story revision by",
            "story revisions by",
            "teleplay revisions by",
            "revisions by",
            "revised by",
            "re-break by",
        ],
    )
}

fn split_credit<'a>(text: &'a str, labels: &[&str]) -> Option<(&'a str, &'a str)> {
    let text = text.trim();
    let text = text
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'))
        .unwrap_or(text);
    let lower = text.to_ascii_lowercase();
    for &label in labels {
        if let Some(rest) = lower.strip_prefix(label)
            && (rest.is_empty() || rest.starts_with(':') || rest.starts_with(char::is_whitespace))
        {
            let credit_end = label.len() + usize::from(rest.starts_with(':'));
            let name = text[credit_end..].trim();
            let name = if let Some(date) = find_date_in_str(name)
                && let Some(name) = name.strip_suffix(&date)
            {
                name.trim_end_matches([' ', ',', '('])
            } else {
                name
            };
            return Some((&text[..credit_end], name));
        }
    }
    None
}

fn dated_revision_line(text: &str) -> Option<String> {
    let text = text.trim_end_matches([' ', '*']);
    let date = find_date_in_str(text)?;
    date_key(&date, false)?;
    let label = text.replacen(&date, "", 1);
    let label = label.trim_matches([' ', '-', '–', '—']);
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
    (is_color_revision
        || is_revision_pages_line(label)
        || is_revision_stamp_line(label)
        || is_draft_metadata_line(label) && !lower.contains(" by"))
    .then_some(date)
}

fn numeric_date_parts(text: &str) -> Option<(u8, u8, u16)> {
    let mut parts = text.split(['/', '-', '.']);
    let (first, second, year) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || first.len() > 2 || second.len() > 2 {
        return None;
    }
    let (first, second) = (first.parse::<u8>().ok()?, second.parse::<u8>().ok()?);
    ((1..=31).contains(&first) && (1..=31).contains(&second) && first.min(second) <= 12)
        .then_some((first, second, full_year(year)?))
}

fn full_year(text: &str) -> Option<u16> {
    let text = text.trim_matches(['.', ',', '(', ')', '*']);
    let year = text.parse::<u16>().ok()?;
    match text.len() {
        2 => Some(year + if year >= 70 { 1900 } else { 2000 }),
        4 => Some(year),
        _ => None,
    }
}

fn date_key(text: &str, day_first: bool) -> Option<(u16, u8, u8)> {
    if let Some((first, second, year)) = numeric_date_parts(text) {
        return Some(if first > 12 || day_first && second <= 12 {
            (year, second, first)
        } else {
            (year, first, second)
        });
    }
    let words = text.split_whitespace().collect::<Vec<_>>();
    match words.as_slice() {
        [month, day, year] if month_number(month).is_some() => {
            Some((full_year(year)?, month_number(month)?, day_number(day)?))
        }
        [day, month, year] => Some((full_year(year)?, month_number(month)?, day_number(day)?)),
        [month, day_and_year] => {
            let (day, year) = day_and_year.split_once('/')?;
            Some((full_year(year)?, month_number(month)?, day_number(day)?))
        }
        _ => None,
    }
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

pub(in crate::pdf_import) fn is_outline_label(text: &str) -> bool {
    let text = text.trim().trim_matches(['(', ')']).to_ascii_lowercase();
    [
        "outline",
        "beat sheet",
        "story break",
        "story pitch",
        "treatment",
        "stream of consciousness document",
    ]
    .iter()
    .any(|label| {
        text == *label
            || (text.split_whitespace().count() <= 8
                && (text.ends_with(&format!(" {label}"))
                    || text.split_once(label).is_some_and(|(before, after)| {
                        !before.ends_with(char::is_alphabetic)
                            && (after.trim_matches([' ', '-', '–', '—', ':']).is_empty()
                                || find_date_in_str(after).is_some())
                    })))
    })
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
        || ([
            "this material",
            "this script",
            "this screenplay",
            "this document",
        ]
        .iter()
        .any(|prefix| lowercase.starts_with(prefix))
            && lowercase.contains("is the property of"))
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
        if !number.is_empty()
            && number
                .split('-')
                .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
        {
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
        "gold",
        "goldenrod",
        "buff",
        "salmon",
        "cherry",
    ];
    let normalized = text
        .trim()
        .trim_start_matches(|character: char| !character.is_alphanumeric())
        .to_ascii_lowercase();
    let normalized = ["full ", "double ", "2nd ", "3rd ", "4th "]
        .iter()
        .find_map(|prefix| normalized.strip_prefix(prefix))
        .unwrap_or(&normalized);
    let mut words = normalized.split_whitespace();
    let Some(color) = words.next() else {
        return false;
    };
    REVISION_COLORS.contains(&color)
        && words.next().is_some_and(|word| {
            matches!(
                word.split([':', '.']).next().unwrap_or_default(),
                "pg" | "pgs"
                    | "page"
                    | "pages"
                    | "script"
                    | "draft"
                    | "revision"
                    | "revisions"
                    | "revised"
            ) || word == "-" && words.next() == Some("full")
        })
}

fn join_revision_page_rows(lines: Vec<LineFragment>) -> Vec<LineFragment> {
    let mut joined = Vec::<LineFragment>::with_capacity(lines.len());
    for line in lines {
        if let Some(previous) = joined.last_mut()
            && previous.text.trim_end().ends_with(',')
            && is_revision_pages_line(&previous.text)
            && (2.0..=24.0).contains(&(line.y - previous.y))
            && line
                .text
                .trim_start()
                .starts_with(|c: char| c.is_ascii_digit())
            && line.text.contains(',')
        {
            previous.text.push(' ');
            previous.text.push_str(&line.text);
            previous.y = line.y;
        } else {
            joined.push(line);
        }
    }
    joined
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
    let words = text.split_whitespace().collect::<Vec<_>>();
    if matches!(words.len(), 2 | 3) && repair_ocr_month_date(text).is_some() {
        return true;
    }
    matches!(words.as_slice(), [day, month, year]
        if day_number(day).is_some()
            && full_year(year).is_some()
            && closest_month(&month.to_ascii_lowercase(), 2).is_some())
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

fn month_number(text: &str) -> Option<u8> {
    let text = text.trim_matches(|c: char| !c.is_ascii_alphabetic());
    MONTHS
        .iter()
        .position(|month| {
            month.eq_ignore_ascii_case(text)
                || (text.len() == 3 && month[..3].eq_ignore_ascii_case(text))
                || (month == &"September" && text.eq_ignore_ascii_case("sept"))
        })
        .map(|index| index as u8 + 1)
}

fn is_month_name_line(text: &str) -> bool {
    month_number(text).is_some()
}

fn day_number(text: &str) -> Option<u8> {
    let day = text
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_ascii_lowercase();
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| day.strip_suffix(suffix))
        .unwrap_or(&day);
    digits
        .parse::<u8>()
        .ok()
        .filter(|day| (1..=31).contains(day))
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
        if clean
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'/' | b'-' | b'.'))
            && numeric_date_parts(clean).is_some()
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
        if day_number(triple[0]).is_some()
            && triple[2].trim_matches(|c: char| !c.is_ascii_digit()).len() == 4
            && full_year(triple[2]).is_some()
        {
            if is_month_name_line(triple[1]) {
                return Some(triple.join(" "));
            }
            let month = triple[1].to_ascii_lowercase();
            if let Some(repaired) = closest_month(&month, 2) {
                return Some(format!("{} {repaired} {}", triple[0], triple[2]));
            }
        }
    }
    let is_year = |word: &str| full_year(word).is_some();
    for (index, month) in words.iter().enumerate() {
        if !is_month_name_line(month.trim_start_matches('(')) {
            continue;
        }
        let Some(&next) = words.get(index + 1) else {
            break;
        };
        if let Some((day, year)) = next.trim_end_matches(['.', ',', ')']).split_once('/')
            && day_number(day).is_some()
            && full_year(year).is_some()
        {
            return Some(words[index..=index + 1].join(" "));
        }
        if next.trim_end_matches(['.', ',', ')']).len() == 4 && is_year(next) {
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
        if let Some(month) = closest_month(&candidate, 3) {
            return Some(format!("{month} {}, {year}", day_digits));
        }
    }
    None
}

fn closest_month(candidate: &str, max_distance: usize) -> Option<&'static str> {
    if !(5..=12).contains(&candidate.len()) || !candidate.bytes().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let mut distances = MONTHS.map(|month| {
        (
            ascii_edit_distance(candidate, &month.to_ascii_lowercase()),
            month,
        )
    });
    distances.sort_unstable();
    (distances[0].0 <= max_distance && distances[0].0 < distances[1].0).then_some(distances[0].1)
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
