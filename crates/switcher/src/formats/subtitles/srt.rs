//! SubRip subtitle import. Each timed cue becomes one screenplay dialogue paragraph.
use crate::{Error, Result};
use scrupulous_studio_doc::{Document, Element, Paragraph, SubtitleTiming};

/// A normalized SubRip cue with times expressed in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtitleCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Imports SubRip cues as timed dialogue blocks, discarding subtitle styling tags.
pub fn read(input: &str) -> Result<Document> {
    let cues = read_cues(input)?;
    let mut document = Document::default();
    document.title_page.title = "Untitled Subtitles".into();
    document.paragraphs.clear();
    // SRT has no screenplay element labels, so each cue becomes Dialogue; timing is kept in
    // the model separately from text so video synchronization survives later subtitle export.
    for cue in cues {
        let id = document.allocate_id()?;
        let mut paragraph = Paragraph::new(id, Element::Dialogue, cue.text);
        paragraph.subtitle_timing = Some(SubtitleTiming {
            start_ms: cue.start_ms,
            end_ms: cue.end_ms,
        });
        document.paragraphs.push(paragraph);
    }
    Ok(document)
}

/// Parses SubRip cues while preserving their timestamps for synchronized video import.
pub fn read_cues(input: &str) -> Result<Vec<SubtitleCue>> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<_> = normalized.lines().collect();
    let mut cues = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let Some((start_ms, end_ms)) = parse_timing_line(lines[index].trim()) else {
            index += 1;
            continue;
        };
        index += 1;

        let mut cue_lines = Vec::new();
        while let Some(line) = lines.get(index) {
            let line = line.trim();
            if line.is_empty() || parse_timing_line(line).is_some() {
                break;
            }
            index += 1;
            cue_lines.push(strip_subtitle_markup(line));
        }
        // SRT may wrap one cue over several physical lines. Join them into one logical cue,
        // remove markup tags, decode entities, and normalize whitespace before storing text.
        let text = cue_lines.join(" ");
        let text = crate::html::decode_html_entities(&text);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if end_ms > start_ms && !text.is_empty() {
            cues.push(SubtitleCue {
                start_ms,
                end_ms,
                text,
            });
        }

        while lines.get(index).is_some_and(|line| line.trim().is_empty()) {
            index += 1;
        }
    }

    if cues.is_empty() {
        return Err(Error::Invalid(
            "No valid subtitle cues found in SubRip (.srt) file".into(),
        ));
    }
    Ok(cues)
}

/// Identifies SRT text when there is no useful filename extension to guide import.
pub fn looks_like(input: &str) -> bool {
    input.lines().any(|line| is_timing_line(line.trim()))
}

fn is_timing_line(line: &str) -> bool {
    parse_timing_line(line).is_some()
}

fn parse_timing_line(line: &str) -> Option<(u64, u64)> {
    let Some((start, end)) = line.split_once("-->") else {
        return None;
    };
    let end = end.split_whitespace().next().unwrap_or_default();
    Some((parse_timestamp_ms(start.trim())?, parse_timestamp_ms(end)?))
}

fn parse_timestamp_ms(value: &str) -> Option<u64> {
    let mut parts = value.split(':');
    let (Some(hours), Some(minutes), Some(seconds), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let Some((seconds, milliseconds)) = seconds.split_once(',').or_else(|| seconds.split_once('.'))
    else {
        return None;
    };

    if hours.is_empty()
        || !hours.bytes().all(|byte| byte.is_ascii_digit())
        || minutes.len() != 2
        || !minutes.bytes().all(|byte| byte.is_ascii_digit())
        || seconds.len() != 2
        || !seconds.bytes().all(|byte| byte.is_ascii_digit())
        || milliseconds.len() != 3
        || !milliseconds.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let hours = hours.parse::<u64>().ok()?;
    let minutes = minutes.parse::<u64>().ok()?;
    let seconds = seconds.parse::<u64>().ok()?;
    let milliseconds = milliseconds.parse::<u64>().ok()?;
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    hours
        .checked_mul(3_600_000)?
        .checked_add(minutes * 60_000)?
        .checked_add(seconds * 1_000)?
        .checked_add(milliseconds)
}

fn strip_subtitle_markup(line: &str) -> String {
    let mut output = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();

    while let Some(character) = chars.next() {
        if character == '<' {
            let mut tag = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == '>' {
                    closed = true;
                    break;
                }
                tag.push(next);
            }
            if closed && is_html_tag(&tag) {
                let tag_name = tag
                    .trim()
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches('/');
                if tag_name.eq_ignore_ascii_case("br") {
                    output.push(' ');
                }
                continue;
            }
            output.push('<');
            output.push_str(&tag);
            if closed {
                output.push('>');
            }
        } else if character == '{' && chars.peek() == Some(&'\\') {
            // Common SubRip positioning/style extension, e.g. {\\an8}.
            let mut tag = String::from("{");
            let mut closed = false;
            for next in chars.by_ref() {
                tag.push(next);
                if next == '}' {
                    closed = true;
                    break;
                }
            }
            if !closed {
                output.push_str(&tag);
            }
        } else {
            output.push(character);
        }
    }

    output
}

fn is_html_tag(tag: &str) -> bool {
    let tag = tag.trim().trim_start_matches('/');
    !tag.is_empty()
        && tag
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic())
}
