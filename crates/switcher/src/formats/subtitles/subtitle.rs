//! Timed-text subtitle import adapters.
//!
//! Subtitle cues are imported as screenplay dialogue. This module intentionally
//! handles text subtitle formats only; bitmap subtitle tracks need OCR and are
//! not screenplay text imports.
use crate::{Error, Result};
use regex::Regex;
use scrupulous_studio_doc::{Document, Element, Paragraph, SubtitleTiming};
use serde_json::Value;

pub use crate::srt::SubtitleCue;

/// Text-based subtitle filename extensions supported by the importer.
pub const SUPPORTED_TEXT_EXTENSIONS: &[&str] = &[
    "srt",
    "vtt",
    "ass",
    "ssa",
    "sub",
    "json",
    "sami",
    "smi",
    "sbv",
    "ttml",
    "dfxp",
    "xml",
    "lrc",
    "mpl2",
    "scc",
    "stl",
    "rt",
    "qtxt",
    "aqt",
    "pjs",
    "vplayer",
    "dks",
    "ttxt",
    "txt",
    "tts",
    "scr",
    "pac",
    "rac",
    "ultrastar",
    "subviewer",
    "mpsub",
];

/// Imports subtitle cues as dialogue paragraphs with their start and end times in milliseconds.
pub fn read(input: &str) -> Result<Document> {
    let cues = read_cues(input, None)?;
    document_from_cues(cues)
}

/// Imports a subtitle using its filename extension to disambiguate formats.
pub fn read_with_extension(input: &str, extension: &str) -> Result<Document> {
    let cues = read_cues(input, Some(extension))?;
    document_from_cues(cues)
}

/// Parses a subtitle file while retaining original bytes for EBU STL and PAC.
pub fn read_bytes_with_extension(bytes: &[u8], extension: &str) -> Result<Document> {
    read_bytes(bytes, Some(extension))
}

/// Imports subtitle bytes, detecting text formats and binary text captions.
pub fn read_bytes(bytes: &[u8], extension: Option<&str>) -> Result<Document> {
    document_from_cues(read_cues_from_bytes(bytes, extension)?)
}

/// Parses subtitle bytes with optional extension guidance.
pub fn read_cues_from_bytes(bytes: &[u8], extension: Option<&str>) -> Result<Vec<SubtitleCue>> {
    let extension = extension
        .unwrap_or_default()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    // PAC/RAC and EBU STL are binary; route them before generic text decoding, which would
    // corrupt their fixed-width records and make plausible-looking but invalid cue text.
    if extension == "pac" || extension == "rac" {
        return require_cues(parse_pac(bytes));
    }
    if (extension == "stl" || extension.is_empty()) && is_binary_ebu_stl(bytes) {
        return require_cues(parse_ebu_stl(bytes));
    }
    if extension.is_empty() {
        let text = crate::decode_text(bytes);
        if let Ok(cues) = read_cues(&text, None) {
            return Ok(cues);
        }
        return require_cues(parse_pac(bytes));
    }
    read_cues(&crate::decode_text(bytes), Some(&extension))
}

fn document_from_cues(cues: Vec<SubtitleCue>) -> Result<Document> {
    let mut document = Document::default();
    document.title_page.title = "Untitled Subtitles".into();
    document.paragraphs.clear();
    // Each cue becomes one editable dialogue paragraph. Cue text and timing survive in
    // the document model. Track-level data such as style definitions needs its own mapping.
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

/// Exports nonempty dialogue as SubRip, reusing stored cue times and synthesizing durations
/// for dialogue that has no timing yet.
pub fn write_srt(document: &Document) -> String {
    let mut output = String::new();
    let mut next_start_ms = 0_u64;
    let mut cue_number = 1_usize;
    for paragraph in document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == Element::Dialogue)
    {
        let text = paragraph.text.trim();
        if text.is_empty() {
            continue;
        }
        let (start_ms, end_ms) = paragraph.subtitle_timing.map_or_else(
            || {
                let end_ms = next_start_ms.saturating_add(2_500);
                (next_start_ms, end_ms)
            },
            |timing| (timing.start_ms, timing.end_ms),
        );
        output.push_str(&cue_number.to_string());
        output.push('\n');
        output.push_str(&format_srt_timestamp(start_ms));
        output.push_str(" --> ");
        output.push_str(&format_srt_timestamp(end_ms));
        output.push('\n');
        output.push_str(&text.replace("\r\n", "\n").replace('\r', "\n"));
        output.push_str("\n\n");
        next_start_ms = end_ms.saturating_add(200);
        cue_number += 1;
    }
    output
}

/// Exports dialogue paragraphs as a normalized WebVTT track.
pub fn write_vtt(document: &Document) -> String {
    let mut output = String::from("WEBVTT\n\n");
    let mut next_start_ms = 0_u64;
    for paragraph in document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == Element::Dialogue)
    {
        let text = paragraph.text.trim();
        if text.is_empty() {
            continue;
        }
        let (start_ms, end_ms) = export_timing(paragraph, next_start_ms);
        output.push_str(&format_vtt_timestamp(start_ms));
        output.push_str(" --> ");
        output.push_str(&format_vtt_timestamp(end_ms));
        output.push('\n');
        output.push_str(&escape_vtt_text(text));
        output.push_str("\n\n");
        next_start_ms = end_ms.saturating_add(200);
    }
    output
}

/// Exports dialogue paragraphs as Advanced SubStation Alpha (ASS).
pub fn write_ass(document: &Document) -> String {
    write_ass_track(document, true)
}

/// Exports dialogue paragraphs as SubStation Alpha (SSA).
pub fn write_ssa(document: &Document) -> String {
    write_ass_track(document, false)
}

fn write_ass_track(document: &Document, advanced: bool) -> String {
    let mut output = String::from("[Script Info]\n");
    output.push_str("; Script generated by Scrupulous\n");
    output.push_str(if advanced {
        "ScriptType: v4.00+\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\n"
    } else {
        "ScriptType: v4.00\nWrapStyle: 0\n\n[V4 Styles]\n"
    });
    if advanced {
        output.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
        output.push_str("Style: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H64000000,0,0,1,2,0,2,10,10,10,1\n\n[Events]\n");
        output.push_str(
            "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        );
    } else {
        output.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\n");
        output.push_str("Style: Default,Arial,20,16777215,65535,0,8421504,0,0,1,2,0,2,10,10,10,0,1\n\n[Events]\n");
        output
            .push_str("Format: Marked, Start, End, Style, Name, MarginL, MarginR, Effect, Text\n");
    }

    // Use absolute times for timed paragraphs. Untimed dialogue uses a default duration and
    // gap, beginning at zero or continuing after the preceding cue.
    let mut next_start_ms = 0_u64;
    for paragraph in document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == Element::Dialogue)
    {
        let text = paragraph.text.trim();
        if text.is_empty() {
            continue;
        }
        let (start_ms, end_ms) = export_timing(paragraph, next_start_ms);
        if advanced {
            output.push_str(&format!(
                "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
                format_ass_timestamp(start_ms),
                format_ass_timestamp(end_ms),
                escape_ass_text(text)
            ));
        } else {
            output.push_str(&format!(
                "Dialogue: Marked=0,{},{},Default,,0000,0000,,{}\n",
                format_ass_timestamp(start_ms),
                format_ass_timestamp(end_ms),
                escape_ass_text(text)
            ));
        }
        next_start_ms = end_ms.saturating_add(200);
    }
    output
}

fn export_timing(paragraph: &Paragraph, next_start_ms: u64) -> (u64, u64) {
    paragraph.subtitle_timing.map_or_else(
        || {
            let end_ms = next_start_ms.saturating_add(2_500);
            (next_start_ms, end_ms)
        },
        |timing| (timing.start_ms, timing.end_ms),
    )
}

fn format_vtt_timestamp(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn format_ass_timestamp(milliseconds: u64) -> String {
    let centiseconds = milliseconds.saturating_add(5) / 10;
    let hours = centiseconds / 360_000;
    let minutes = (centiseconds / 6_000) % 60;
    let seconds = (centiseconds / 100) % 60;
    let fraction = centiseconds % 100;
    format!("{hours}:{minutes:02}:{seconds:02}.{fraction:02}")
}

fn escape_vtt_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

fn escape_ass_text(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('{', "\\{")
        .replace('}', "\\}")
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\\N")
}

fn format_srt_timestamp(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

/// Parses supported timed-text cues. `extension` guides ambiguous formats such
/// as `.sub`, `.txt`, and `.xml`; unknown extensions are detected by content.
pub fn read_cues(input: &str, extension: Option<&str>) -> Result<Vec<SubtitleCue>> {
    let input = input.trim_start_matches('\u{feff}');
    let format = extension
        .and_then(|extension| format_for_extension(extension.trim_start_matches('.')))
        .filter(|format| *format != Format::Auto)
        .unwrap_or_else(|| detect_format(input));
    let cues = match format {
        Format::Srt => crate::srt::read_cues(input)?,
        Format::Vtt => parse_vtt(input),
        Format::Ass => parse_ass(input),
        Format::Sub => parse_sub(input),
        Format::Json => parse_json(input),
        Format::Sami => parse_sami(input),
        Format::Sbv => parse_sbv(input),
        Format::Ttml => parse_ttml(input),
        Format::Xml => parse_xml(input),
        Format::Lrc => parse_lrc(input),
        Format::Mpl2 => parse_mpl2(input),
        Format::Scc => parse_scc(input),
        Format::SpruceStl => parse_spruce_stl(input),
        Format::RealText => parse_realtext(input),
        Format::QuickTimeText => parse_quicktime_text(input),
        Format::AqTitle => parse_aqtitle(input),
        Format::Pjs => parse_pjs(input),
        Format::VPlayer => parse_vplayer(input),
        Format::Dks => parse_dks(input),
        Format::Ttxt => parse_ttxt(input),
        Format::UltraStar => parse_ultrastar(input),
        Format::SubViewer => parse_subviewer(input),
        Format::MpSub => parse_mpsub(input),
        Format::Pac => Vec::new(),
        Format::Auto => Vec::new(),
    };
    require_cues(cues)
}

fn require_cues(mut cues: Vec<SubtitleCue>) -> Result<Vec<SubtitleCue>> {
    cues.retain(|cue| cue.end_ms > cue.start_ms && !cue.text.trim().is_empty());
    if cues.is_empty() {
        return Err(Error::Invalid("No valid text subtitle cues found".into()));
    }
    Ok(cues)
}

/// Returns whether a filename extension belongs to a text subtitle format.
pub fn is_supported_extension(extension: &str) -> bool {
    format_for_extension(extension.trim_start_matches('.')).is_some()
}

/// Detects recognizable subtitle text without relying on its filename.
pub fn looks_like(input: &str) -> bool {
    let trimmed = input.trim_start_matches('\u{feff}').trim_start();
    let format = detect_format(trimmed);
    if format == Format::Auto {
        return false;
    }
    read_cues(trimmed, None).is_ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Auto,
    Srt,
    Vtt,
    Ass,
    Sub,
    Json,
    Sami,
    Sbv,
    Ttml,
    Xml,
    Lrc,
    Mpl2,
    Scc,
    SpruceStl,
    RealText,
    QuickTimeText,
    AqTitle,
    Pjs,
    VPlayer,
    Dks,
    Ttxt,
    UltraStar,
    SubViewer,
    MpSub,
    Pac,
}

fn format_for_extension(extension: &str) -> Option<Format> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "srt" => Format::Srt,
        "vtt" => Format::Vtt,
        "ass" | "ssa" => Format::Ass,
        "sub" | "tts" | "scr" => Format::Sub,
        "json" => Format::Json,
        "sami" | "smi" => Format::Sami,
        "sbv" => Format::Sbv,
        "ttml" | "dfxp" => Format::Ttml,
        "xml" => Format::Xml,
        "lrc" => Format::Lrc,
        "mpl2" => Format::Mpl2,
        "scc" => Format::Scc,
        "stl" => Format::SpruceStl,
        "rt" => Format::RealText,
        "qtxt" => Format::QuickTimeText,
        "aqt" => Format::AqTitle,
        "pjs" => Format::Pjs,
        "vplayer" => Format::VPlayer,
        "dks" => Format::Dks,
        "ttxt" => Format::Ttxt,
        "ultrastar" => Format::UltraStar,
        "subviewer" => Format::SubViewer,
        "mpsub" => Format::MpSub,
        "pac" | "rac" => Format::Pac,
        "txt" => Format::Auto,
        _ => return None,
    })
}

fn detect_format(input: &str) -> Format {
    let sample = input
        .chars()
        .take(4_000)
        .collect::<String>()
        .to_ascii_lowercase();
    let sample = sample.trim_start();
    if sample.starts_with("webvtt") {
        Format::Vtt
    } else if sample.contains("[script info]")
        || sample.contains("[v4+ styles]")
        || sample.contains("[v4 styles]")
    {
        Format::Ass
    } else if sample.contains("scenarist_scc")
        || sample.lines().any(|line| line.contains("9420 9420"))
    {
        Format::Scc
    } else if sample.contains("$tapeoffset")
        || sample.contains("$fontname")
        || sample.contains("$fontsize")
    {
        Format::SpruceStl
    } else if sample.contains("<textstream") || sample.contains("<textsample") {
        Format::Ttxt
    } else if sample.contains("<sami") || sample.contains("<sync") {
        Format::Sami
    } else if sample.contains("<time") && (sample.contains("begin=") || sample.contains("<window"))
    {
        Format::RealText
    } else if sample.contains("<tt ") || sample.contains("<tt>") || sample.contains("<tt:") {
        Format::Ttml
    } else if sample.contains("{qttext}") || sample.contains("{font:") {
        Format::QuickTimeText
    } else if sample.contains("format=time")
        || sample.contains("state=built-in")
        || sample.contains("format=25")
    {
        Format::MpSub
    } else if sample.contains("[information]") && sample.contains("[subtitle]") {
        Format::SubViewer
    } else if sample.contains("#bpm:")
        && sample
            .lines()
            .any(|line| line.trim_start().starts_with(':'))
    {
        Format::UltraStar
    } else if sample.contains("-->>") {
        Format::AqTitle
    } else if (sample.trim_start().starts_with('{') || sample.trim_start().starts_with('['))
        && serde_json::from_str::<Value>(input).is_ok()
    {
        Format::Json
    } else if sample
        .lines()
        .any(|line| line.trim_start().starts_with("[") && line.contains("]["))
    {
        Format::Mpl2
    } else if sample
        .lines()
        .any(|line| line.trim_start().starts_with('{') && line.matches('}').count() >= 2)
    {
        Format::Sub
    } else if sample
        .lines()
        .any(|line| line.contains("-->") && parse_time_range(line).is_some())
    {
        if sample.lines().any(|line| line.contains("WEBVTT")) {
            Format::Vtt
        } else {
            Format::Srt
        }
    } else if sample
        .lines()
        .any(|line| line.contains(',') && parse_sbv_range(line).is_some())
    {
        Format::Sbv
    } else if sample
        .lines()
        .any(|line| parse_dks_line(line).is_some_and(|has_end| has_end))
    {
        Format::Dks
    } else if sample.lines().any(|line| parse_lrc_line(line).is_some()) {
        Format::Lrc
    } else if sample
        .lines()
        .any(|line| line.trim_start().starts_with('[') && line.contains(':') && line.contains(']'))
    {
        Format::QuickTimeText
    } else if sample
        .lines()
        .any(|line| parse_vplayer_line(line).is_some())
    {
        Format::VPlayer
    } else if sample.lines().any(|line| parse_dks_line(line).is_some()) {
        Format::Dks
    } else if sample.lines().any(|line| parse_pjs_line(line).is_some()) {
        Format::Pjs
    } else if sample.lines().any(|line| {
        line.trim_start().starts_with("[") && line.contains(':') && !line.contains("][")
    }) {
        Format::SubViewer
    } else if sample.contains("<") && sample.contains("begin=") {
        Format::Xml
    } else {
        Format::Auto
    }
}

fn parse_ass(input: &str) -> Vec<SubtitleCue> {
    let mut fields: Vec<String> = Vec::new();
    let mut cues = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if let Some(format) = line
            .strip_prefix("Format:")
            .or_else(|| line.strip_prefix("format:"))
        {
            fields = format
                .split(',')
                .map(|field| field.trim().to_ascii_lowercase())
                .collect();
            continue;
        }
        let Some(payload) = line
            .strip_prefix("Dialogue:")
            .or_else(|| line.strip_prefix("dialogue:"))
        else {
            continue;
        };
        let default_fields = [
            "layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect",
            "text",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let columns = if fields.is_empty() {
            &default_fields
        } else {
            &fields
        };
        let values = split_csv_fields(payload.trim(), columns.len());
        let value = |name: &str| {
            columns
                .iter()
                .position(|column| column == name)
                .and_then(|index| values.get(index))
                .map(String::as_str)
        };
        let (Some(start), Some(end), Some(text)) = (
            value("start").and_then(parse_ass_time),
            value("end").and_then(parse_ass_time),
            value("text"),
        ) else {
            continue;
        };
        cues.push(cue(
            start,
            end,
            text.replace("\\N", "\n")
                .replace("\\n", "\n")
                .replace("\\h", " "),
        ));
    }
    cues
}

fn parse_sub(input: &str) -> Vec<SubtitleCue> {
    if input.to_ascii_uppercase().contains("FORMAT=") {
        return parse_mpsub(input);
    }
    if input
        .lines()
        .any(|line| line.trim_start().starts_with('{') && line.matches('}').count() >= 2)
    {
        let mut fps = 25.0;
        let mut cues = Vec::new();
        let Ok(pattern) = Regex::new(r"^\s*\{(\d+)\}\{(\d+)\}(.*)$") else {
            return Vec::new();
        };
        for line in input.lines() {
            let Some(captures) = pattern.captures(line) else {
                continue;
            };
            let (Some(start), Some(end)) = (
                captures[1].parse::<u64>().ok(),
                captures[2].parse::<u64>().ok(),
            ) else {
                continue;
            };
            let mut text = captures[3].trim().to_owned();
            if cues.is_empty() && start == 1 && end == 1 {
                if let Ok(value) = text.parse::<f64>() {
                    if value > 0.0 && value < 240.0 {
                        fps = value;
                        continue;
                    }
                }
            }
            text = text.replace('|', "\n");
            let text = strip_microdvd_styles(&text);
            cues.push(cue(
                (start as f64 * 1_000.0 / fps) as u64,
                (end as f64 * 1_000.0 / fps) as u64,
                text,
            ));
        }
        return cues;
    }
    parse_subviewer(input)
}

fn parse_sbv(input: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let mut lines = input.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((start, end)) = parse_sbv_range(line) else {
            continue;
        };
        let mut text = Vec::new();
        while let Some(next) = lines.peek() {
            if next.trim().is_empty() {
                break;
            }
            text.push(lines.next().unwrap_or_default());
        }
        if !text.is_empty() {
            cues.push(cue(start, end, text.join("\n")));
        }
    }
    cues
}

fn parse_vtt(input: &str) -> Vec<SubtitleCue> {
    let lines = input.lines().collect::<Vec<_>>();
    let mut cues = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let Some((start, end)) = parse_time_range(lines[index].trim()) else {
            index += 1;
            continue;
        };
        index += 1;
        let mut text = Vec::new();
        while index < lines.len() && !lines[index].trim().is_empty() {
            text.push(lines[index]);
            index += 1;
        }
        cues.push(cue(start, end, text.join("\n")));
    }
    cues
}

fn parse_json(input: &str) -> Vec<SubtitleCue> {
    let Ok(value) = serde_json::from_str::<Value>(input) else {
        return Vec::new();
    };
    let mut cues = Vec::new();
    let mut entries: Vec<&Value> = Vec::new();
    match &value {
        Value::Array(items) => entries.extend(items),
        Value::Object(object) => {
            for key in ["subtitles", "captions", "segments", "cues", "events"] {
                if let Some(Value::Array(items)) = object.get(key) {
                    entries.extend(items);
                    break;
                }
            }
        }
        _ => {}
    }
    for entry in entries {
        let Some(object) = entry.as_object() else {
            continue;
        };
        let text = object
            .get("text")
            .and_then(Value::as_str)
            .or_else(|| object.get("content").and_then(Value::as_str))
            .or_else(|| object.get("utf8").and_then(Value::as_str))
            .map(str::to_owned)
            .or_else(|| {
                object
                    .get("segs")
                    .and_then(Value::as_array)
                    .map(|segments| {
                        segments
                            .iter()
                            .filter_map(|segment| segment.get("utf8").and_then(Value::as_str))
                            .collect::<String>()
                    })
            })
            .unwrap_or_default();
        let start_ms = object
            .get("startMs")
            .or_else(|| object.get("tStartMs"))
            .and_then(number_value)
            .or_else(|| {
                object
                    .get("start")
                    .or_else(|| object.get("begin"))
                    .and_then(time_value)
                    .map(|value| value as f64)
            });
        let Some(start_ms) = start_ms else { continue };
        let end_ms = object
            .get("endMs")
            .and_then(number_value)
            .or_else(|| {
                object
                    .get("end")
                    .and_then(time_value)
                    .map(|value| value as f64)
            })
            .or_else(|| {
                object
                    .get("dDurationMs")
                    .and_then(number_value)
                    .map(|duration| start_ms + duration)
            })
            .or_else(|| {
                object
                    .get("duration")
                    .and_then(number_value)
                    .map(|duration| start_ms + duration * 1_000.0)
            })
            .unwrap_or(start_ms + 4_000.0);
        cues.push(cue(finite_ms(start_ms), finite_ms(end_ms), text));
    }
    cues
}

fn parse_sami(input: &str) -> Vec<SubtitleCue> {
    let Ok(pattern) = Regex::new(r"(?is)<sync\b([^>]*)>") else {
        return Vec::new();
    };
    let Ok(end_tag) = Regex::new(r"(?is)</(?:body|sami)\s*>") else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut tags = pattern.captures_iter(input).peekable();
    while let Some(captures) = tags.next() {
        let attributes = parse_attributes(&captures[1]);
        let Some(start) = attributes
            .get("start")
            .and_then(|value| value.parse::<u64>().ok())
        else {
            continue;
        };
        let Some(tag) = captures.get(0) else { continue };
        let end = tags
            .peek()
            .and_then(|next| next.get(0))
            .map_or(input.len(), |next| next.start());
        let body = &input[tag.end()..end];
        let body = end_tag
            .find(body)
            .map_or(body, |closing| &body[..closing.start()]);
        let text = clean_text(&body.replace("&nbsp;", " ").replace("&nbsp", " "));
        entries.push((start, text));
    }
    entries
        .iter()
        .enumerate()
        .filter_map(|(index, (start, text))| {
            if text.is_empty() {
                return None;
            }
            let end = entries
                .get(index + 1)
                .map(|entry| entry.0)
                .filter(|end| *end > *start)
                .unwrap_or(start.saturating_add(5_000));
            Some(cue(*start, end, text.clone()))
        })
        .collect()
}

fn parse_ttml(input: &str) -> Vec<SubtitleCue> {
    let Ok(pattern) = Regex::new(r"(?is)<p\b([^>]*)>(.*?)</p\s*>") else {
        return Vec::new();
    };
    pattern
        .captures_iter(input)
        .filter_map(|captures| {
            let attributes = parse_attributes(&captures[1]);
            let start = attributes
                .get("begin")
                .and_then(|value| parse_ttml_time(value))?;
            let end = attributes
                .get("end")
                .and_then(|value| parse_ttml_time(value))
                .or_else(|| {
                    attributes
                        .get("dur")
                        .and_then(|value| parse_ttml_time(value))
                        .map(|duration| start.saturating_add(duration))
                })?;
            Some(cue(start, end, clean_text(&captures[2])))
        })
        .collect()
}

fn parse_xml(input: &str) -> Vec<SubtitleCue> {
    if input.to_ascii_lowercase().contains("<textsample") {
        parse_ttxt(input)
    } else if input.to_ascii_lowercase().contains("<sync")
        || input.to_ascii_lowercase().contains("<sami")
    {
        parse_sami(input)
    } else {
        parse_ttml(input)
    }
}

fn parse_lrc(input: &str) -> Vec<SubtitleCue> {
    let Ok(pattern) = Regex::new(r"\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]") else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for line in input.lines() {
        let matches = pattern.captures_iter(line).collect::<Vec<_>>();
        let Some(last) = matches.last() else { continue };
        let Some(last_match) = last.get(0) else {
            continue;
        };
        let text = clean_text(&line[last_match.end()..]);
        if text.is_empty() {
            continue;
        }
        for capture in matches {
            let minutes = capture[1].parse::<u64>().unwrap_or(0);
            let seconds = capture[2].parse::<u64>().unwrap_or(0);
            let fraction = capture
                .get(3)
                .map_or(0, |value| decimal_fraction_ms(value.as_str()));
            entries.push((
                minutes
                    .saturating_mul(60_000)
                    .saturating_add(seconds.saturating_mul(1_000))
                    .saturating_add(fraction),
                text.clone(),
            ));
        }
    }
    entries.sort_by_key(|entry| entry.0);
    entries
        .iter()
        .enumerate()
        .map(|(index, (start, text))| {
            let end = entries
                .get(index + 1)
                .map(|entry| entry.0.max(start.saturating_add(1)))
                .unwrap_or(start.saturating_add(5_000));
            cue(*start, end, text.clone())
        })
        .collect()
}

fn parse_mpl2(input: &str) -> Vec<SubtitleCue> {
    let Ok(pattern) = Regex::new(r"^\s*\[(\d+)\]\[(\d+)\](.*)$") else {
        return Vec::new();
    };
    input
        .lines()
        .filter_map(|line| {
            let captures = pattern.captures(line)?;
            let start = captures[1].parse::<u64>().ok()?.saturating_mul(100);
            let end = captures[2].parse::<u64>().ok()?.saturating_mul(100);
            Some(cue(start, end, captures[3].replace('|', "\n")))
        })
        .collect()
}

fn parse_spruce_stl(input: &str) -> Vec<SubtitleCue> {
    let mut offset = 0;
    let mut cues = Vec::new();
    for line in input.lines().map(str::trim) {
        if let Some(value) = line
            .strip_prefix("$TapeOffset")
            .and_then(|value| value.split_once('=').map(|(_, value)| value.trim()))
        {
            offset = parse_timestamp(value).unwrap_or(0);
            continue;
        }
        if line.is_empty() || line.starts_with('$') || line.starts_with("//") {
            continue;
        }
        let parts = line.splitn(3, ',').collect::<Vec<_>>();
        if parts.len() != 3 {
            continue;
        }
        let (Some(start), Some(end)) = (parse_timestamp(parts[0]), parse_timestamp(parts[1]))
        else {
            continue;
        };
        let text = parts[2]
            .replace('|', "\n")
            .replace("\\n", "\n")
            .replace("^I", "<i>")
            .replace("^B", "<b>");
        cues.push(cue(
            start.saturating_sub(offset),
            end.saturating_sub(offset),
            text,
        ));
    }
    cues
}

fn is_binary_ebu_stl(bytes: &[u8]) -> bool {
    bytes.len() >= 1_152 && bytes.get(3..6).is_some_and(|signature| signature == b"STL")
}

fn parse_ebu_stl(bytes: &[u8]) -> Vec<SubtitleCue> {
    if !is_binary_ebu_stl(bytes) {
        return Vec::new();
    }
    let code = String::from_utf8_lossy(&bytes[3..11]);
    let fps = if code.contains("30") {
        30.0
    } else if code.contains("24") {
        24.0
    } else if code.contains("23") {
        23.976
    } else {
        25.0
    };
    let mut cues = Vec::new();
    for block in bytes[1_024..].chunks_exact(128) {
        if block[3] == 0xfe {
            continue;
        }
        let time = |offset: usize| -> u64 {
            let hours = u64::from(block[offset]);
            let minutes = u64::from(block[offset + 1]);
            let seconds = u64::from(block[offset + 2]);
            let frames = u64::from(block[offset + 3]);
            hours
                .saturating_mul(3_600_000)
                .saturating_add(minutes.saturating_mul(60_000))
                .saturating_add(seconds.saturating_mul(1_000))
                .saturating_add((frames as f64 * 1_000.0 / fps).round() as u64)
        };
        let start = time(5);
        let end = time(9);
        let mut text = String::new();
        for byte in &block[16..128] {
            match *byte {
                0x7f | 0x8f => break,
                0x8a => text.push('\n'),
                0x80 | 0x82 => {}
                0x81 | 0x83 => {}
                0x20..=0x7e | 0xa0..=0xff => text.push(char::from(*byte)),
                _ => {}
            }
        }
        cues.push(cue(start, end, text));
    }
    cues
}

fn parse_pac(bytes: &[u8]) -> Vec<SubtitleCue> {
    if bytes.len() < 24 {
        return Vec::new();
    }
    let mut cursor = if bytes.len() > 256 && bytes[0] == 1 && bytes[1] == 0 {
        256
    } else {
        0
    };
    let mut cues = Vec::new();
    while cursor + 9 <= bytes.len() {
        let start_parts = &bytes[cursor..cursor + 4];
        let end_parts = &bytes[cursor + 4..cursor + 8];
        cursor += 8;
        let text_length = usize::from(bytes[cursor]);
        cursor += 1;
        if cursor + text_length > bytes.len() {
            break;
        }
        let text = bytes[cursor..cursor + text_length]
            .iter()
            .map(|byte| {
                if *byte == b'\r' {
                    '\n'
                } else {
                    char::from(*byte)
                }
            })
            .collect::<String>();
        cursor += text_length;
        let timestamp = |parts: &[u8]| {
            u64::from(parts[0])
                .saturating_mul(3_600_000)
                .saturating_add(u64::from(parts[1]).saturating_mul(60_000))
                .saturating_add(u64::from(parts[2]).saturating_mul(1_000))
                .saturating_add(u64::from(parts[3]).saturating_mul(40))
        };
        let start = timestamp(start_parts);
        let end = timestamp(end_parts).max(start.saturating_add(500));
        cues.push(cue(start, end, text));
    }
    cues
}

fn parse_scc(input: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let mut start_ms = 0;
    let mut displayed = String::new();
    let mut nondisplayed = Vec::<String>::new();
    let mut line = String::new();
    let mut last_control = None;
    for source_line in input.lines().map(str::trim) {
        if source_line.is_empty()
            || source_line.starts_with("Scenarist_SCC")
            || source_line.starts_with('#')
        {
            continue;
        }
        let mut parts = source_line.split_whitespace();
        let Some(timecode) = parts.next().and_then(parse_timestamp) else {
            continue;
        };
        for token in parts {
            let Ok(word) = u16::from_str_radix(token, 16) else {
                continue;
            };
            if token.len() != 4 {
                continue;
            }
            let first = ((word >> 8) & 0x7f) as u8;
            let second = (word & 0x7f) as u8;
            if (0x10..=0x1f).contains(&first) {
                let control = (first, second);
                if last_control == Some(control) {
                    continue;
                }
                last_control = Some(control);
                match control {
                    (0x14, 0x2c) => {
                        if !displayed.trim().is_empty() && timecode > start_ms {
                            cues.push(cue(start_ms, timecode, displayed.clone()));
                        }
                        displayed.clear();
                    }
                    (0x14, 0x2e) => nondisplayed.clear(),
                    (0x14, 0x2f) => {
                        if !line.is_empty() {
                            nondisplayed.push(std::mem::take(&mut line));
                        }
                        if !displayed.trim().is_empty() && timecode > start_ms {
                            cues.push(cue(start_ms, timecode, displayed.clone()));
                        }
                        displayed = nondisplayed.join("\n").trim().to_owned();
                        nondisplayed.clear();
                        start_ms = timecode;
                    }
                    _ => {}
                }
            } else {
                last_control = None;
                for byte in [first, second] {
                    if (0x20..=0x7e).contains(&byte) {
                        line.push(char::from(byte));
                    }
                }
            }
        }
        if !line.is_empty() {
            nondisplayed.push(std::mem::take(&mut line));
        }
    }
    if !displayed.trim().is_empty() {
        cues.push(cue(start_ms, start_ms.saturating_add(4_000), displayed));
    }
    cues
}

fn parse_realtext(input: &str) -> Vec<SubtitleCue> {
    let Ok(pattern) = Regex::new(r"(?is)<time\b([^>]*)>") else {
        return Vec::new();
    };
    let mut tags = pattern.captures_iter(input).peekable();
    let mut entries = Vec::new();
    while let Some(captures) = tags.next() {
        let entry = (|| {
            let attributes = parse_attributes(&captures[1]);
            let start = attributes
                .get("begin")
                .and_then(|value| parse_timestamp(value))?;
            let end = attributes
                .get("end")
                .and_then(|value| parse_timestamp(value))
                .unwrap_or(start.saturating_add(4_000));
            let tag = captures.get(0)?;
            let end_offset = tags
                .peek()
                .and_then(|next| next.get(0))
                .map_or(input.len(), |next| next.start());
            Some((
                start,
                end,
                clean_text(
                    &input[tag.end()..end_offset]
                        .replace("<clear/>", "")
                        .replace("<clear />", ""),
                ),
            ))
        })();
        if let Some(entry) = entry {
            entries.push(entry);
        }
    }
    entries
        .into_iter()
        .filter_map(|(start, end, text)| {
            (!text.is_empty()).then(|| cue(start, end.max(start.saturating_add(500)), text))
        })
        .collect()
}

fn parse_quicktime_text(input: &str) -> Vec<SubtitleCue> {
    let Ok(pattern) = Regex::new(r"\[(\d{1,3}:\d{2}:\d{2}(?:[.:]\d{1,3})?)\]") else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut current: Option<(u64, Vec<String>)> = None;
    for line in input.lines().map(str::trim) {
        if line.starts_with('{') && line.ends_with('}') {
            continue;
        }
        if let Some(captures) = pattern.captures(line) {
            if let Some((start, text)) = current.take() {
                entries.push((start, text.join("\n")));
            }
            current = parse_timestamp(&captures[1]).map(|start| (start, Vec::new()));
        } else if let Some((_, text)) = current.as_mut() {
            if !line.is_empty() {
                text.push(line.to_owned());
            }
        }
    }
    if let Some((start, text)) = current {
        entries.push((start, text.join("\n")));
    }
    entries
        .iter()
        .enumerate()
        .filter_map(|(index, (start, text))| {
            if text.trim().is_empty() {
                return None;
            }
            let end = entries
                .get(index + 1)
                .map(|entry| entry.0)
                .filter(|end| *end > *start)
                .unwrap_or(start.saturating_add(4_000));
            Some(cue(*start, end, text.clone()))
        })
        .collect()
}

fn parse_aqtitle(input: &str) -> Vec<SubtitleCue> {
    let mut entries = Vec::new();
    let mut current: Option<(u64, Vec<String>)> = None;
    for line in input.lines().map(str::trim) {
        if let Some(frame) = line
            .strip_prefix("-->>")
            .and_then(|value| value.trim().parse::<u64>().ok())
        {
            if let Some((start, text)) = current.take() {
                entries.push((start, frame.saturating_mul(40), text.join("\n")));
            }
            current = Some((frame.saturating_mul(40), Vec::new()));
        } else if let Some((_, text)) = current.as_mut() {
            if !line.is_empty() {
                text.push(line.to_owned());
            }
        }
    }
    if let Some((start, text)) = current {
        entries.push((start, start.saturating_add(4_000), text.join("\n")));
    }
    entries
        .into_iter()
        .map(|(start, end, text)| cue(start, end, text))
        .collect()
}

fn parse_pjs(input: &str) -> Vec<SubtitleCue> {
    input
        .lines()
        .filter_map(|line| {
            let (start, rest) = line.trim().split_once(',')?;
            let (end, text) = rest.split_once(',')?;
            let start = start.trim().parse::<f64>().ok()?;
            let end = end.trim().parse::<f64>().ok()?;
            let text = text.trim().trim_matches('"').replace('|', "\n");
            Some(cue(finite_ms(start * 100.0), finite_ms(end * 100.0), text))
        })
        .collect()
}

fn parse_vplayer(input: &str) -> Vec<SubtitleCue> {
    let mut entries = input
        .lines()
        .filter_map(|line| {
            let fields = line.trim().splitn(4, ':').collect::<Vec<_>>();
            if fields.len() != 4 {
                return None;
            }
            let start = parse_timestamp(&fields[..3].join(":"))?;
            let text = fields[3].replace('|', "\n");
            (!text.trim().is_empty()).then_some((start, text))
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.0);
    entries
        .iter()
        .enumerate()
        .map(|(index, (start, text))| {
            let end = entries
                .get(index + 1)
                .map(|entry| entry.0)
                .filter(|end| *end > *start)
                .unwrap_or(start.saturating_add(4_000));
            cue(*start, end, text.clone())
        })
        .collect()
}

fn parse_dks(input: &str) -> Vec<SubtitleCue> {
    input
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let after_open = line.strip_prefix('[')?;
            let (start_text, rest) = after_open.split_once(']')?;
            let start = parse_timestamp(start_text)?;
            let mut text = rest;
            let mut end = start.saturating_add(4_000);
            if let Some(open) = rest.rfind('[') {
                if let Some((end_text, suffix)) = rest[open + 1..].split_once(']') {
                    if suffix.trim().is_empty() {
                        if let Some(parsed) = parse_timestamp(end_text) {
                            end = parsed;
                            text = &rest[..open];
                        }
                    }
                }
            }
            Some(cue(
                start,
                end.max(start.saturating_add(500)),
                text.replace("[br]", "\n"),
            ))
        })
        .collect()
}

fn parse_ttxt(input: &str) -> Vec<SubtitleCue> {
    let Ok(pattern) = Regex::new(r"(?is)<textsample\b([^>]*?)(?:>(.*?)</textsample\s*>|/\s*>)")
    else {
        return Default::default();
    };
    let mut entries = Vec::new();
    for captures in pattern.captures_iter(input) {
        let attributes = parse_attributes(&captures[1]);
        let Some(start) = attributes
            .get("sampletime")
            .and_then(|value| parse_timestamp(value))
        else {
            continue;
        };
        let text = captures
            .get(2)
            .map(|value| clean_text(value.as_str()))
            .or_else(|| attributes.get("text").map(|value| clean_text(value)))
            .unwrap_or_default();
        if !text.is_empty() {
            entries.push((start, text));
        }
    }
    entries
        .iter()
        .enumerate()
        .map(|(index, (start, text))| {
            let end = entries
                .get(index + 1)
                .map(|entry| entry.0)
                .filter(|end| *end > *start)
                .unwrap_or(start.saturating_add(4_000));
            cue(*start, end, text.clone())
        })
        .collect()
}

fn parse_ultrastar(input: &str) -> Vec<SubtitleCue> {
    let mut bpm = 120.0f64;
    let mut gap = 0.0f64;
    let mut notes = Vec::<(f64, f64, String)>::new();
    let mut cues = Vec::new();
    for line in input.lines().map(str::trim) {
        if let Some(value) = line.strip_prefix("#BPM:") {
            bpm = value.trim().replace(',', ".").parse().unwrap_or(120.0);
            continue;
        }
        if let Some(value) = line.strip_prefix("#GAP:") {
            gap = value.trim().parse().unwrap_or(0.0);
            continue;
        }
        if line.starts_with(':') || line.starts_with('*') || line.starts_with('F') {
            let fields = line.split_whitespace().collect::<Vec<_>>();
            if fields.len() >= 5 {
                if let (Ok(beat), Ok(duration)) =
                    (fields[1].parse::<f64>(), fields[2].parse::<f64>())
                {
                    let ms_per_beat = (60.0 / (bpm * 4.0)) * 1_000.0;
                    notes.push((
                        gap + beat * ms_per_beat,
                        duration * ms_per_beat,
                        fields[4..].join(" "),
                    ));
                }
            }
        } else if line.starts_with('-') || line.starts_with('E') {
            if let Some(cue) = finish_ultrastar_line(&mut notes) {
                cues.push(cue);
            }
        }
    }
    if let Some(cue) = finish_ultrastar_line(&mut notes) {
        cues.push(cue);
    }
    cues
}

fn finish_ultrastar_line(notes: &mut Vec<(f64, f64, String)>) -> Option<SubtitleCue> {
    if notes.is_empty() {
        return None;
    }
    let start = notes.first()?.0;
    let (last_start, last_duration, _) = notes.last()?;
    let end = last_start + last_duration;
    let text = notes.iter().map(|note| note.2.as_str()).collect::<String>();
    notes.clear();
    Some(cue(
        finite_ms(start),
        finite_ms(end.max(start + 500.0)),
        text,
    ))
}

fn parse_subviewer(input: &str) -> Vec<SubtitleCue> {
    let lines = input.lines().collect::<Vec<_>>();
    let mut cues = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index].trim();
        if let Some((start, end)) = line.split_once(',').and_then(|(start, end)| {
            Some((
                parse_timestamp(start)?,
                parse_timestamp(end.split_whitespace().next()?)?,
            ))
        }) {
            index += 1;
            let mut text = Vec::new();
            while index < lines.len() && !lines[index].trim().is_empty() {
                text.push(lines[index].replace("[br]", "\n"));
                index += 1;
            }
            cues.push(cue(
                start,
                end.max(start.saturating_add(500)),
                text.join("\n"),
            ));
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.contains(':') {
            if let Some(start) = parse_timestamp(&line[1..line.len() - 1]) {
                index += 1;
                let mut text = Vec::new();
                while index < lines.len()
                    && !lines[index].trim().is_empty()
                    && !lines[index].trim().starts_with('[')
                {
                    text.push(lines[index]);
                    index += 1;
                }
                cues.push(cue(start, start.saturating_add(4_000), text.join("\n")));
                continue;
            }
        }
        index += 1;
    }
    cues
}

fn parse_mpsub(input: &str) -> Vec<SubtitleCue> {
    let mut factor = 1.0;
    let mut running = 0.0;
    let mut lines = input.lines().peekable();
    let mut cues = Vec::new();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("FORMAT=") {
            if let Ok(fps) = value.trim().parse::<f64>() {
                if fps > 0.0 {
                    factor = 1.0 / fps;
                }
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with("STATE=") {
            continue;
        }
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() < 2 {
            continue;
        }
        let (Ok(delay), Ok(duration)) = (fields[0].parse::<f64>(), fields[1].parse::<f64>()) else {
            continue;
        };
        running += delay * factor;
        let start = finite_ms(running * 1_000.0);
        let end = finite_ms((running + duration * factor) * 1_000.0).max(start.saturating_add(500));
        running += duration * factor;
        let mut text = Vec::new();
        while let Some(next) = lines.peek() {
            if next.trim().is_empty() {
                break;
            }
            text.push(lines.next().unwrap_or_default());
        }
        cues.push(cue(start, end, text.join("\n")));
    }
    cues
}

fn parse_time_range(line: &str) -> Option<(u64, u64)> {
    let (start, end) = line.split_once("-->")?;
    Some((
        parse_timestamp(start.trim())?,
        parse_timestamp(end.split_whitespace().next()?)?,
    ))
}

fn parse_sbv_range(line: &str) -> Option<(u64, u64)> {
    let (start, end) = line.split_once(',')?;
    Some((parse_timestamp(start.trim())?, parse_timestamp(end.trim())?))
}

fn parse_lrc_line(line: &str) -> Option<()> {
    let timestamp = line.trim().strip_prefix('[')?.split_once(']')?.0;
    let (minutes, seconds) = timestamp.split_once(':')?;
    let (seconds, fraction) = seconds
        .split_once(|character| character == '.' || character == ':')
        .map_or((seconds, None), |(seconds, fraction)| {
            (seconds, Some(fraction))
        });
    (minutes.len() <= 3
        && !minutes.is_empty()
        && minutes.bytes().all(|byte| byte.is_ascii_digit())
        && seconds.len() == 2
        && seconds.bytes().all(|byte| byte.is_ascii_digit())
        && fraction.is_none_or(|fraction| {
            (1..=3).contains(&fraction.len()) && fraction.bytes().all(|byte| byte.is_ascii_digit())
        }))
    .then_some(())
}

fn parse_pjs_line(line: &str) -> Option<()> {
    let fields = line.trim().splitn(3, ',').collect::<Vec<_>>();
    (fields.len() == 3
        && fields[0].trim().parse::<f64>().is_ok()
        && fields[1].trim().parse::<f64>().is_ok())
    .then_some(())
}

fn parse_vplayer_line(line: &str) -> Option<()> {
    let line = line.trim();
    let (time, _) = line.split_once(':')?;
    let prefix = line.splitn(4, ':').take(3).collect::<Vec<_>>().join(":");
    (time.len() == 2 && parse_timestamp(&prefix).is_some() && line.matches(':').count() >= 3)
        .then_some(())
}

fn parse_dks_line(line: &str) -> Option<bool> {
    let (start, rest) = line.trim().strip_prefix('[')?.split_once(']')?;
    parse_timestamp(start)?;
    Some(
        rest.rfind('[')
            .and_then(|index| rest[index + 1..].split_once(']'))
            .is_some(),
    )
}

fn parse_timestamp(value: &str) -> Option<u64> {
    let value = value
        .trim()
        .trim_matches(&['[', ']', '(', ')', '{', '}'][..]);
    if let Ok(seconds) = value.parse::<f64>() {
        if seconds.is_finite() && seconds >= 0.0 {
            return Some(finite_ms(seconds * 1_000.0));
        }
    }
    let parts = value.split(':').collect::<Vec<_>>();
    if !(2..=4).contains(&parts.len()) {
        return None;
    }
    let mut hours = 0u64;
    let minutes: u64;
    let seconds_text;
    match parts.len() {
        2 => {
            minutes = parts[0].parse().ok()?;
            seconds_text = parts[1];
        }
        3 => {
            hours = parts[0].parse().ok()?;
            minutes = parts[1].parse().ok()?;
            seconds_text = parts[2];
        }
        4 => {
            hours = parts[0].parse().ok()?;
            minutes = parts[1].parse().ok()?;
            let seconds = parts[2].parse::<u64>().ok()?;
            let frame_ms = parts[3]
                .split(|character| matches!(character, ';' | '.' | ','))
                .next()?
                .parse::<u64>()
                .ok()?
                .saturating_mul(40);
            if minutes >= 60 || seconds >= 60 {
                return None;
            }
            return Some(
                hours
                    .saturating_mul(3_600_000)
                    .saturating_add(minutes.saturating_mul(60_000))
                    .saturating_add(seconds.saturating_mul(1_000))
                    .saturating_add(frame_ms),
            );
        }
        _ => return None,
    }
    if let Some((seconds, frames)) = seconds_text.split_once(';') {
        let seconds = seconds.parse::<u64>().ok()?;
        let frame_ms = frames.parse::<u64>().ok()?.saturating_mul(40);
        if minutes >= 60 || seconds >= 60 {
            return None;
        }
        return Some(
            hours
                .saturating_mul(3_600_000)
                .saturating_add(minutes.saturating_mul(60_000))
                .saturating_add(seconds.saturating_mul(1_000))
                .saturating_add(frame_ms),
        );
    }
    let (seconds_text, fraction) = seconds_text
        .split_once(|character| matches!(character, '.' | ','))
        .map_or((seconds_text, None), |(seconds, fraction)| {
            (seconds, Some(fraction))
        });
    let seconds = seconds_text.parse::<u64>().ok()?;
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    let fraction_ms = fraction.map(decimal_fraction_ms).unwrap_or(0);
    Some(
        hours
            .saturating_mul(3_600_000)
            .saturating_add(minutes.saturating_mul(60_000))
            .saturating_add(seconds.saturating_mul(1_000))
            .saturating_add(fraction_ms),
    )
}

fn parse_ass_time(value: &str) -> Option<u64> {
    let (hour, rest) = value.trim().split_once(':')?;
    let (minute, rest) = rest.split_once(':')?;
    let (second, fraction) = rest.split_once('.').unwrap_or((rest, "0"));
    let cs = fraction
        .chars()
        .take(2)
        .collect::<String>()
        .parse::<u64>()
        .unwrap_or(0);
    Some(
        hour.parse::<u64>()
            .ok()?
            .saturating_mul(3_600_000)
            .saturating_add(minute.parse::<u64>().ok()?.saturating_mul(60_000))
            .saturating_add(second.parse::<u64>().ok()?.saturating_mul(1_000))
            .saturating_add(cs.saturating_mul(10)),
    )
}

fn parse_ttml_time(value: &str) -> Option<u64> {
    let value = value.trim();
    if let Some(ms) = value.strip_suffix("ms") {
        return ms.parse::<f64>().ok().map(finite_ms);
    }
    if let Some(seconds) = value.strip_suffix('s') {
        return seconds
            .parse::<f64>()
            .ok()
            .map(|seconds| finite_ms(seconds * 1_000.0));
    }
    parse_timestamp(value)
}

fn decimal_fraction_ms(value: &str) -> u64 {
    let digits = value.chars().take(3).collect::<String>();
    let number = digits.parse::<u64>().unwrap_or(0);
    match digits.len() {
        0 => 0,
        1 => number * 100,
        2 => number * 10,
        _ => number,
    }
}

fn cue(start_ms: u64, end_ms: u64, text: impl AsRef<str>) -> SubtitleCue {
    SubtitleCue {
        start_ms,
        end_ms,
        text: clean_text(text.as_ref()),
    }
}

fn clean_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut in_tag = false;
    let mut tag = String::new();
    let mut in_override = false;
    for character in text.chars() {
        if in_tag {
            if character == '>' {
                let name = tag
                    .trim()
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or_default();
                if name.eq_ignore_ascii_case("br") {
                    output.push('\n');
                }
                tag.clear();
                in_tag = false;
            } else {
                tag.push(character);
            }
        } else if character == '<' {
            in_tag = true;
        } else if in_override {
            if character == '}' {
                in_override = false;
            }
        } else if character == '{' {
            in_override = true;
        } else {
            output.push(character);
        }
    }
    if in_tag {
        output.push('<');
        output.push_str(&tag);
    }
    let decoded = crate::html::decode_html_entities(&output);
    decoded
        .replace('\r', "")
        .split('\n')
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_attributes(input: &str) -> std::collections::HashMap<String, String> {
    let Ok(pattern) = Regex::new(r#"(?i)([a-z_:][a-z0-9_:.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')"#)
    else {
        return Default::default();
    };
    pattern
        .captures_iter(input)
        .filter_map(|captures| {
            let key = captures[1].to_ascii_lowercase();
            let value = captures
                .get(2)
                .or_else(|| captures.get(3))?
                .as_str()
                .to_owned();
            Some((key, value))
        })
        .collect()
}

fn split_csv_fields(input: &str, field_count: usize) -> Vec<String> {
    if field_count == 0 {
        return Vec::new();
    }
    let mut fields = Vec::with_capacity(field_count);
    let mut rest = input;
    for _ in 1..field_count {
        let Some((field, remaining)) = rest.split_once(',') else {
            break;
        };
        fields.push(field.trim().to_owned());
        rest = remaining;
    }
    fields.push(rest.trim().to_owned());
    fields
}

fn strip_microdvd_styles(text: &str) -> String {
    let Ok(pattern) = Regex::new(r"\{[^}]*\}") else {
        return text.to_owned();
    };
    pattern.replace_all(text, "").into_owned()
}

fn number_value(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|number| number as f64))
        .filter(|number| number.is_finite() && *number >= 0.0)
}

fn time_value(value: &Value) -> Option<u64> {
    match value {
        Value::String(value) => parse_timestamp(value),
        Value::Number(_) => number_value(value).map(|number| finite_ms(number * 1_000.0)),
        _ => None,
    }
}

fn finite_ms(milliseconds: f64) -> u64 {
    if !milliseconds.is_finite() || milliseconds <= 0.0 {
        0
    } else {
        milliseconds.min(u64::MAX as f64).round() as u64
    }
}

#[cfg(test)]
mod timed_markup_tests {
    use super::*;

    #[test]
    fn sami_and_realtext_split_at_the_next_time_tag() {
        let sami = parse_sami(
            "<SAMI><BODY><SYNC Start=\"1000\"><P>First<SYNC Start=\"2500\"><P>Second</BODY></SAMI>",
        );
        assert_eq!(sami.len(), 2);
        assert_eq!(sami[0].text, "First");
        assert_eq!(sami[0].end_ms, 2500);
        assert_eq!(sami[1].text, "Second");

        let realtext = parse_realtext(
            "<time begin=\"00:00:01.000\" end=\"00:00:02.000\"/>First<time begin=\"00:00:03.000\"/>Second",
        );
        assert_eq!(realtext.len(), 2);
        assert_eq!(realtext[0].text, "First");
        assert_eq!(realtext[1].text, "Second");
    }
}
