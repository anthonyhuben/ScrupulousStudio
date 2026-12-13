//! Self-contained, offline animated screenplay player exports.
mod render;
mod srt;
mod timeline;

use scrupulous_studio_doc::{Document, Element};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("animated export supports screenplays, not {0}")]
    UnsupportedDocument(String),
    #[error("there are no screenplay cues to export")]
    EmptyDocument,
    #[error("invalid animated export option: {0}")]
    InvalidOption(String),
    #[error("could not write {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not serialize cue data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid player template: expected exactly one {0} placeholder")]
    Template(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExportWarning {
    ColorContrast {
        character: String,
        color: String,
        light_ratio: f64,
        dark_ratio: f64,
    },
    ConflictingCharacterColor {
        character: String,
        selected_name: String,
        selected_color: String,
        ignored_name: String,
        ignored_color: String,
    },
}

impl std::fmt::Display for ExportWarning {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ColorContrast {
                character,
                color,
                light_ratio,
                dark_ratio,
            } => write!(
                formatter,
                "{character}'s custom color {color} has {light_ratio:.1}:1 contrast in light mode and {dark_ratio:.1}:1 in dark mode; the palette color will replace it in any theme below 4.5:1"
            ),
            Self::ConflictingCharacterColor {
                character,
                selected_name,
                selected_color,
                ignored_name,
                ignored_color,
            } => write!(
                formatter,
                "conflicting colors for {character}: using {selected_color} from '{selected_name}' and ignoring {ignored_color} from '{ignored_name}'"
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportOptions {
    pub default_wpm: u32,
    pub base_pause: f32,
    pub theme: Theme,
    pub language: Option<String>,
    pub include_srt: bool,
    pub character_colors: Option<HashMap<String, String>>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            default_wpm: 150,
            base_pause: 0.8,
            theme: Theme::Auto,
            language: None,
            include_srt: false,
            character_colors: None,
        }
    }
}

impl ExportOptions {
    pub fn validate(&self) -> Result<(), ExportError> {
        if self.default_wpm == 0 {
            return Err(ExportError::InvalidOption(
                "default_wpm must be greater than zero".into(),
            ));
        }
        if !self.base_pause.is_finite() || self.base_pause < 0.0 {
            return Err(ExportError::InvalidOption(
                "base_pause must be finite and non-negative".into(),
            ));
        }
        if self
            .language
            .as_deref()
            .is_some_and(|language| !is_bcp47_language_tag(language))
        {
            return Err(ExportError::InvalidOption(
                "language must be a valid BCP 47 language tag".into(),
            ));
        }
        if self
            .character_colors
            .as_ref()
            .is_some_and(|colors| colors.values().any(|color| !is_hex_color(color)))
        {
            return Err(ExportError::InvalidOption(
                "character colors must use #RGB or #RRGGBB hex notation".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueKind {
    TitlePage,
    Scene,
    Action,
    Character,
    Parenthetical,
    Dialogue,
    Lyrics,
    Centered,
    ActBreak,
    Transition,
    Pause,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub kind: CueKind,
    pub text: String,
    pub speaker: Option<String>,
    pub words: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_override: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_override: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parentheticals: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaker_key: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub continued: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

fn is_bcp47_language_tag(tag: &str) -> bool {
    const GRANDFATHERED: &[&str] = &[
        "en-gb-oed",
        "i-ami",
        "i-bnn",
        "i-default",
        "i-enochian",
        "i-hak",
        "i-klingon",
        "i-lux",
        "i-mingo",
        "i-navajo",
        "i-pwn",
        "i-tao",
        "i-tay",
        "i-tsu",
        "sgn-be-fr",
        "sgn-be-nl",
        "sgn-ch-de",
        "art-lojban",
        "cel-gaulish",
        "no-bok",
        "no-nyn",
        "zh-guoyu",
        "zh-hakka",
        "zh-min",
        "zh-min-nan",
        "zh-xiang",
    ];
    if GRANDFATHERED
        .iter()
        .any(|known| tag.eq_ignore_ascii_case(known))
    {
        return true;
    }
    if tag.is_empty() || !tag.is_ascii() {
        return false;
    }
    let parts = tag.split('-').collect::<Vec<_>>();
    if parts.iter().any(|part| {
        part.is_empty() || part.len() > 8 || !part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    }) {
        return false;
    }
    if parts[0].eq_ignore_ascii_case("x") {
        return parts.len() > 1;
    }

    let is_alpha = |part: &str| part.bytes().all(|byte| byte.is_ascii_alphabetic());
    let is_digit = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let language = parts[0];
    if !(language.len() >= 2 && language.len() <= 8 && is_alpha(language)) {
        return false;
    }
    let mut index = 1;
    if language.len() <= 3 {
        let mut extlangs = 0;
        while index < parts.len()
            && parts[index].len() == 3
            && is_alpha(parts[index])
            && extlangs < 3
        {
            index += 1;
            extlangs += 1;
        }
    }
    if index < parts.len() && parts[index].len() == 4 && is_alpha(parts[index]) {
        index += 1;
    }
    if index < parts.len()
        && ((parts[index].len() == 2 && is_alpha(parts[index]))
            || (parts[index].len() == 3 && is_digit(parts[index])))
    {
        index += 1;
    }
    let mut variants = std::collections::HashSet::new();
    while index < parts.len()
        && ((5..=8).contains(&parts[index].len())
            || (parts[index].len() == 4 && parts[index].as_bytes()[0].is_ascii_digit()))
    {
        if !variants.insert(parts[index].to_ascii_lowercase()) {
            return false;
        }
        index += 1;
    }
    let mut extensions = std::collections::HashSet::new();
    while index < parts.len() && parts[index].len() == 1 && !parts[index].eq_ignore_ascii_case("x")
    {
        let singleton = parts[index].to_ascii_lowercase();
        if !extensions.insert(singleton) {
            return false;
        }
        index += 1;
        let extension_start = index;
        while index < parts.len() && (2..=8).contains(&parts[index].len()) {
            index += 1;
        }
        if index == extension_start {
            return false;
        }
    }
    if index < parts.len() && parts[index].eq_ignore_ascii_case("x") {
        index += 1;
        if index == parts.len() {
            return false;
        }
        while index < parts.len() && (1..=8).contains(&parts[index].len()) {
            index += 1;
        }
    }
    index == parts.len()
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Style {
    hold: Option<f32>,
    color: Option<String>,
}

impl Style {
    /// Keep the left-hand style when present, then fill missing values from the right.
    fn or(self, other: Self) -> Self {
        Self {
            hold: self.hold.or(other.hold),
            color: self.color.or(other.color),
        }
    }
}

#[derive(Default)]
struct Hints {
    text: String,
    style: Style,
    pause: Option<f32>,
}

#[derive(Clone)]
struct PendingSpeaker {
    name: String,
    key: String,
    style: Style,
    has_spoken: bool,
}

struct PendingParenthetical {
    text: String,
    style: Style,
}

struct CueSpec {
    kind: CueKind,
    text: String,
    speaker: Option<String>,
    speaker_key: Option<String>,
    style: Style,
    parentheticals: Vec<String>,
}

fn write_file(directory: &Path, name: &str, contents: &[u8]) -> Result<(), ExportError> {
    let path = directory.join(name);
    fs::write(&path, contents).map_err(|source| ExportError::Io { path, source })
}

/// Write an offline animated screenplay player into `out_dir`.
pub fn export_animated(
    doc: &Document,
    opts: &ExportOptions,
    out_dir: &Path,
) -> Result<Vec<ExportWarning>, ExportError> {
    if !doc.kind.is_screenplay() {
        return Err(ExportError::UnsupportedDocument(
            doc.kind.label().to_owned(),
        ));
    }
    opts.validate()?;
    let language = opts
        .language
        .as_deref()
        .or(doc.language.as_deref())
        .unwrap_or("en");
    if !is_bcp47_language_tag(language) {
        return Err(ExportError::InvalidOption(
            "document language metadata must be a valid BCP 47 language tag".into(),
        ));
    }

    // Normalize screenplay paragraphs once into timed player cues. The browser renderer and
    // optional SRT writer consume this same cue list, so speaker grouping and pauses stay aligned.
    let cues = map_cues(doc);
    if cues.is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    let rules = timeline::TimelineRules::default();
    let (colors, mut warnings) = render::normalized_colors(opts);
    warnings.extend(render::cue_color_warnings(&cues));

    fs::create_dir_all(out_dir).map_err(|source| ExportError::Io {
        path: out_dir.to_path_buf(),
        source,
    })?;
    let cues_json = serde_json::to_string_pretty(&cues)?;
    write_file(out_dir, "cues.json", cues_json.as_bytes())?;
    write_file(
        out_dir,
        "index.html",
        render::index_html(opts.theme, &doc.title_page.title, language)?.as_bytes(),
    )?;
    write_file(out_dir, "style.css", render::STYLE.as_bytes())?;
    let script = render::script(&cues, opts, &rules, colors.as_ref())?;
    write_file(out_dir, "script.js", script.as_bytes())?;
    if opts.include_srt {
        let subtitle = srt::write_srt(&cues, opts, &rules);
        write_file(out_dir, "screenplay.srt", subtitle.as_bytes())?;
    }
    Ok(warnings)
}

fn is_cjk_or_thai(character: char) -> bool {
    matches!(
        character as u32,
        0x0e00..=0x0e7f
            | 0x1100..=0x11ff
            | 0x2e80..=0x2fff
            | 0x3000..=0x30ff
            | 0x3100..=0x31bf
            | 0x3400..=0x9fff
            | 0xac00..=0xd7af
            | 0xf900..=0xfaff
            | 0xff00..=0xffef
    )
}

fn word_count(text: &str) -> usize {
    let whitespace_words = text.split_whitespace().count();
    let characters = text
        .chars()
        .filter(|character| !character.is_whitespace())
        .count();
    if characters == 0 {
        return 0;
    }
    let contains_cjk = text.chars().any(is_cjk_or_thai);
    let estimated = if contains_cjk {
        characters.div_ceil(2)
    } else {
        characters.div_ceil(5)
    };
    whitespace_words.max(estimated)
}

fn is_hex_color(color: &str) -> bool {
    let Some(hex) = color.strip_prefix('#') else {
        return false;
    };
    (hex.len() == 3 || hex.len() == 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn speaker_key(name: &str) -> String {
    name.split('(')
        .next()
        .unwrap_or(name)
        .trim()
        .trim_end_matches('^')
        .trim()
        .to_uppercase()
}

fn hex_rgb(color: &str) -> Option<(u8, u8, u8)> {
    let hex = color.strip_prefix('#')?;
    let expanded;
    let value = if hex.len() == 3 {
        let mut chars = hex.chars();
        let r = chars.next()?;
        let g = chars.next()?;
        let b = chars.next()?;
        expanded = format!("{r}{r}{g}{g}{b}{b}");
        expanded.as_str()
    } else if hex.len() == 6 {
        hex
    } else {
        return None;
    };
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&value[range], 16).ok();
    Some((channel(0..2)?, channel(2..4)?, channel(4..6)?))
}

fn relative_luminance(color: &str) -> Option<f64> {
    let (red, green, blue) = hex_rgb(color)?;
    let linear = |component: u8| {
        let value = f64::from(component) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue))
}

fn color_contrast_ratio(foreground: &str, background: &str) -> Option<f64> {
    let foreground = relative_luminance(foreground)?;
    let background = relative_luminance(background)?;
    let (lighter, darker) = if foreground >= background {
        (foreground, background)
    } else {
        (background, foreground)
    };
    Some((lighter + 0.05) / (darker + 0.05))
}

pub(crate) fn color_contrast_ratios(color: &str) -> Option<(f64, f64)> {
    Some((
        color_contrast_ratio(color, "#FFFFFF")?,
        color_contrast_ratio(color, "#181A20")?,
    ))
}

fn extract_hints(source: &str) -> Hints {
    let mut hints = Hints::default();
    let mut displayed = String::with_capacity(source.len());
    let mut remaining = source;
    while let Some(start) = remaining.find("[[") {
        displayed.push_str(&remaining[..start]);
        let after_open = &remaining[start + 2..];
        let Some(end) = after_open.find("]]") else {
            displayed.push_str(&remaining[start..]);
            remaining = "";
            break;
        };
        let hint = after_open[..end].trim();
        if let Some((key, value)) = hint.split_once(':') {
            let value = value.trim();
            if key.trim().eq_ignore_ascii_case("hold") {
                if let Ok(seconds) = value.parse::<f32>()
                    && seconds.is_finite()
                    && seconds >= 0.0
                {
                    hints.style.hold = Some(timeline::clamp_hold(seconds));
                }
            } else if key.trim().eq_ignore_ascii_case("pause") {
                if let Ok(seconds) = value.parse::<f32>()
                    && seconds.is_finite()
                    && seconds >= 0.0
                {
                    hints.pause = Some(timeline::clamp_hold(seconds));
                }
            } else if key.trim().eq_ignore_ascii_case("color") && is_hex_color(value) {
                hints.style.color = Some(value.to_owned());
            }
        }
        remaining = &after_open[end + 2..];
    }
    displayed.push_str(remaining);
    hints.text = displayed.split_whitespace().collect::<Vec<_>>().join(" ");
    hints
}

fn cue(spec: CueSpec, continued: bool) -> Cue {
    let words = word_count(&spec.text)
        + spec
            .parentheticals
            .iter()
            .map(|value| word_count(value))
            .sum::<usize>();
    Cue {
        kind: spec.kind,
        text: spec.text,
        speaker: spec.speaker,
        words,
        hold_override: spec.style.hold,
        color_override: spec.style.color,
        parentheticals: spec.parentheticals,
        speaker_key: spec.speaker_key,
        continued,
    }
}

fn push_cues(cues: &mut Vec<Cue>, spec: CueSpec) {
    let chunks = if matches!(
        spec.kind,
        CueKind::TitlePage | CueKind::Scene | CueKind::Transition | CueKind::ActBreak
    ) {
        vec![spec.text.clone()]
    } else {
        timeline::split_long_line(&spec.text)
    };
    let text_weights = chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            word_count(chunk)
                + if index == 0 {
                    spec.parentheticals
                        .iter()
                        .map(|value| word_count(value))
                        .sum()
                } else {
                    0
                }
        })
        .collect::<Vec<_>>();
    let total_weight = text_weights.iter().sum::<usize>().max(1);
    for (index, chunk) in chunks.into_iter().enumerate() {
        let chunk_parentheticals = if index == 0 {
            spec.parentheticals.clone()
        } else {
            Vec::new()
        };
        let chunk_hold = spec.style.hold.map(|hold| {
            timeline::clamp_hold(hold * text_weights[index] as f32 / total_weight as f32)
        });
        cues.push(cue(
            CueSpec {
                kind: spec.kind,
                text: chunk,
                speaker: spec.speaker.clone(),
                speaker_key: spec.speaker_key.clone(),
                style: Style {
                    hold: chunk_hold,
                    color: spec.style.color.clone(),
                },
                parentheticals: chunk_parentheticals,
            },
            index > 0,
        ));
    }
}

fn flush_speaker(
    cues: &mut Vec<Cue>,
    speaker: Option<PendingSpeaker>,
    parentheticals: Vec<PendingParenthetical>,
) {
    let Some(speaker) = speaker else {
        for parenthetical in parentheticals {
            push_cues(
                cues,
                CueSpec {
                    kind: CueKind::Parenthetical,
                    text: parenthetical.text,
                    speaker: None,
                    speaker_key: None,
                    style: parenthetical.style,
                    parentheticals: Vec::new(),
                },
            );
        }
        return;
    };
    if !speaker.has_spoken {
        let parenthetical_style = parentheticals
            .iter()
            .fold(Style::default(), |style, item| style.or(item.style.clone()));
        push_cues(
            cues,
            CueSpec {
                kind: CueKind::Character,
                text: speaker.name.clone(),
                speaker: Some(speaker.name),
                speaker_key: Some(speaker.key),
                style: parenthetical_style.or(speaker.style),
                parentheticals: parentheticals.into_iter().map(|item| item.text).collect(),
            },
        );
    } else {
        for parenthetical in parentheticals {
            push_cues(
                cues,
                CueSpec {
                    kind: CueKind::Parenthetical,
                    text: parenthetical.text,
                    speaker: Some(speaker.name.clone()),
                    speaker_key: Some(speaker.key.clone()),
                    style: parenthetical.style.or(speaker.style.clone()),
                    parentheticals: Vec::new(),
                },
            );
        }
    }
}

fn map_cues(doc: &Document) -> Vec<Cue> {
    let mut cues = Vec::new();
    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        let mut title = doc.title_page.title.trim().to_owned();
        if !doc.title_page.author.trim().is_empty() {
            title.push_str("\nWritten by ");
            title.push_str(doc.title_page.author.trim());
        }
        push_cues(
            &mut cues,
            CueSpec {
                kind: CueKind::TitlePage,
                text: title,
                speaker: None,
                speaker_key: None,
                style: Style::default(),
                parentheticals: Vec::new(),
            },
        );
    }
    // Character cues start a pending spoken block; dialogue and parentheticals attach to it
    // until another character, action-like paragraph, or end of script flushes the block.
    let mut speaker: Option<PendingSpeaker> = None;
    let mut parentheticals = Vec::<PendingParenthetical>::new();
    for paragraph in &doc.paragraphs {
        if (!paragraph.kind.is_printed() && paragraph.kind != Element::Section) || paragraph.omitted
        {
            continue;
        }
        let hints = extract_hints(&paragraph.text);
        if hints.text.is_empty() {
            if let Some(pause) = hints.pause {
                push_cues(
                    &mut cues,
                    CueSpec {
                        kind: CueKind::Pause,
                        text: "Beat".into(),
                        speaker: None,
                        speaker_key: None,
                        style: Style {
                            hold: Some(pause),
                            color: None,
                        },
                        parentheticals: Vec::new(),
                    },
                );
            }
            continue;
        }
        match paragraph.kind {
            Element::Character => {
                flush_speaker(
                    &mut cues,
                    speaker.take(),
                    std::mem::take(&mut parentheticals),
                );
                let key = speaker_key(&hints.text);
                speaker = Some(PendingSpeaker {
                    name: hints.text,
                    key,
                    style: hints.style,
                    has_spoken: false,
                });
            }
            Element::Parenthetical => {
                if speaker.is_some() {
                    parentheticals.push(PendingParenthetical {
                        text: hints.text,
                        style: hints.style,
                    });
                } else {
                    push_cues(
                        &mut cues,
                        CueSpec {
                            kind: CueKind::Parenthetical,
                            text: hints.text,
                            speaker: None,
                            speaker_key: None,
                            style: hints.style,
                            parentheticals: Vec::new(),
                        },
                    );
                }
            }
            Element::Dialogue | Element::Lyrics => {
                let parenthetical_style = parentheticals
                    .iter()
                    .fold(Style::default(), |style, item| style.or(item.style.clone()));
                let speaker_style = speaker
                    .as_ref()
                    .map(|current| current.style.clone())
                    .unwrap_or_default();
                let style = hints
                    .style
                    .clone()
                    .or(parenthetical_style)
                    .or(speaker_style);
                push_cues(
                    &mut cues,
                    CueSpec {
                        kind: if paragraph.kind == Element::Lyrics {
                            CueKind::Lyrics
                        } else {
                            CueKind::Dialogue
                        },
                        text: hints.text,
                        speaker: speaker.as_ref().map(|current| current.name.clone()),
                        speaker_key: speaker.as_ref().map(|current| current.key.clone()),
                        style,
                        parentheticals: std::mem::take(&mut parentheticals)
                            .into_iter()
                            .map(|item| item.text)
                            .collect(),
                    },
                );
                if let Some(current) = &mut speaker {
                    current.has_spoken = true;
                }
            }
            Element::SceneHeading => {
                flush_speaker(
                    &mut cues,
                    speaker.take(),
                    std::mem::take(&mut parentheticals),
                );
                push_cues(
                    &mut cues,
                    CueSpec {
                        kind: CueKind::Scene,
                        text: hints.text,
                        speaker: None,
                        speaker_key: None,
                        style: hints.style,
                        parentheticals: Vec::new(),
                    },
                );
            }
            Element::Transition => {
                flush_speaker(
                    &mut cues,
                    speaker.take(),
                    std::mem::take(&mut parentheticals),
                );
                push_cues(
                    &mut cues,
                    CueSpec {
                        kind: CueKind::Transition,
                        text: hints.text,
                        speaker: None,
                        speaker_key: None,
                        style: hints.style,
                        parentheticals: Vec::new(),
                    },
                );
            }
            Element::Centered => {
                flush_speaker(
                    &mut cues,
                    speaker.take(),
                    std::mem::take(&mut parentheticals),
                );
                push_cues(
                    &mut cues,
                    CueSpec {
                        kind: CueKind::Centered,
                        text: hints.text,
                        speaker: None,
                        speaker_key: None,
                        style: hints.style,
                        parentheticals: Vec::new(),
                    },
                );
            }
            Element::Section => {
                flush_speaker(
                    &mut cues,
                    speaker.take(),
                    std::mem::take(&mut parentheticals),
                );
                push_cues(
                    &mut cues,
                    CueSpec {
                        kind: CueKind::ActBreak,
                        text: hints.text,
                        speaker: None,
                        speaker_key: None,
                        style: hints.style,
                        parentheticals: Vec::new(),
                    },
                );
            }
            _ => {
                flush_speaker(
                    &mut cues,
                    speaker.take(),
                    std::mem::take(&mut parentheticals),
                );
                push_cues(
                    &mut cues,
                    CueSpec {
                        kind: CueKind::Action,
                        text: hints.text,
                        speaker: None,
                        speaker_key: None,
                        style: hints.style,
                        parentheticals: Vec::new(),
                    },
                );
            }
        }
    }
    flush_speaker(&mut cues, speaker, parentheticals);
    cues
}

#[cfg(test)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::Paragraph;

    fn fixture() -> Document {
        let mut document = Document::default();
        document.paragraphs = vec![
            Paragraph::new(1, Element::SceneHeading, "INT. KITCHEN - NIGHT"),
            Paragraph::new(2, Element::Action, "Rain taps the window."),
            Paragraph::new(3, Element::Action, "Mara turns off the light."),
            Paragraph::new(4, Element::Character, "MARA"),
            Paragraph::new(5, Element::Parenthetical, "(whispering)"),
            Paragraph::new(6, Element::Dialogue, "Did you hear that?"),
            Paragraph::new(7, Element::Character, "JON"),
            Paragraph::new(8, Element::Dialogue, "It was only the rain."),
            Paragraph::new(9, Element::Character, "MARA"),
            Paragraph::new(10, Element::Dialogue, "Then why did it stop?"),
            Paragraph::new(11, Element::Transition, "CUT TO:"),
        ];
        document
    }

    fn document(paragraphs: Vec<Paragraph>) -> Document {
        Document {
            paragraphs,
            ..Document::default()
        }
    }

    #[test]
    fn hint_parser_strips_notes_clamps_holds_and_preserves_unclosed_notes() {
        let parsed = extract_hints(
            "Hello [[quiet note]]there [[hold: 2.25]] [[color: #ABC]] [[mystery: x]] [[hold: 1e30]]",
        );
        assert_eq!(parsed.text, "Hello there");
        assert_eq!(parsed.style.hold, Some(120.0));
        assert_eq!(parsed.style.color.as_deref(), Some("#ABC"));
        assert_eq!(
            extract_hints("Visible [[unclosed").text,
            "Visible [[unclosed"
        );
    }

    #[test]
    fn mid_speech_parenthetical_and_split_dialogue_keep_the_speaker() {
        let cues = map_cues(&document(vec![
            Paragraph::new(1, Element::Character, "MARA"),
            Paragraph::new(2, Element::Dialogue, "Did you hear that?"),
            Paragraph::new(3, Element::Parenthetical, "(beat)"),
            Paragraph::new(4, Element::Dialogue, "Because I did."),
        ]));
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].speaker.as_deref(), Some("MARA"));
        assert_eq!(cues[0].parentheticals, Vec::<String>::new());
        assert_eq!(cues[1].speaker.as_deref(), Some("MARA"));
        assert_eq!(cues[1].parentheticals, ["(beat)"]);
        assert_eq!(cues[1].speaker_key.as_deref(), Some("MARA"));
    }

    #[test]
    fn character_extensions_share_a_normalized_color_key() {
        let cues = map_cues(&document(vec![
            Paragraph::new(1, Element::Character, "MARA"),
            Paragraph::new(2, Element::Dialogue, "Hello."),
            Paragraph::new(3, Element::Character, "MARA (V.O.)"),
            Paragraph::new(4, Element::Dialogue, "This is a voice-over."),
            Paragraph::new(5, Element::Character, "MARA ^ (CONT'D)"),
            Paragraph::new(6, Element::Dialogue, "I am continuing."),
        ]));
        assert_eq!(
            cues.iter()
                .map(|cue| cue.speaker_key.as_deref())
                .collect::<Vec<_>>(),
            [Some("MARA"), Some("MARA"), Some("MARA")]
        );
        assert_eq!(speaker_key("MARA (V.O.)"), speaker_key("MARA"));
        assert_eq!(speaker_key("MARA ^ (CONT'D)"), speaker_key("MARA"));
    }

    #[test]
    fn dialogue_hint_overrides_parenthetical_then_character_hint() {
        let cues = map_cues(&document(vec![
            Paragraph::new(1, Element::Character, "MARA [[hold: 1]] [[color: #005A9C]]"),
            Paragraph::new(
                2,
                Element::Parenthetical,
                "(quiet) [[hold: 2]] [[color: #8C2F55]]",
            ),
            Paragraph::new(
                3,
                Element::Dialogue,
                "Hello. [[hold: 3]] [[color: #286B35]]",
            ),
        ]));
        assert_eq!(cues[0].hold_override, Some(3.0));
        assert_eq!(cues[0].color_override.as_deref(), Some("#286B35"));

        let parenthetical_wins = map_cues(&document(vec![
            Paragraph::new(1, Element::Character, "MARA [[hold: 1]] [[color: #005A9C]]"),
            Paragraph::new(
                2,
                Element::Parenthetical,
                "(quiet) [[hold: 2]] [[color: #8C2F55]]",
            ),
            Paragraph::new(3, Element::Dialogue, "Hello."),
        ]));
        assert_eq!(parenthetical_wins[0].hold_override, Some(2.0));
        assert_eq!(
            parenthetical_wins[0].color_override.as_deref(),
            Some("#8C2F55")
        );
    }

    #[test]
    fn omitted_paragraphs_are_skipped_and_speaker_without_dialogue_is_kept() {
        let mut omitted = Paragraph::new(1, Element::Action, "Do not show this.");
        omitted.omitted = true;
        let cues = map_cues(&document(vec![
            omitted,
            Paragraph::new(2, Element::Character, "MARA (V.O.)"),
            Paragraph::new(3, Element::Parenthetical, "(distant)"),
        ]));
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].kind, CueKind::Character);
        assert_eq!(cues[0].speaker.as_deref(), Some("MARA (V.O.)"));
        assert_eq!(cues[0].parentheticals, ["(distant)"]);
    }

    #[test]
    fn unicode_word_estimates_handle_english_and_cjk() {
        assert_eq!(word_count("I"), 1);
        assert_eq!(word_count("extraordinarily"), 3);
        assert_eq!(word_count("你好世界"), 2);
        assert_eq!(word_count("ภาษาไทย"), 4);
    }

    #[test]
    fn empty_pause_hint_becomes_a_beat_cue() {
        let cues = map_cues(&document(vec![Paragraph::new(
            1,
            Element::Action,
            "[[pause: 2]]",
        )]));
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].kind, CueKind::Pause);
        assert_eq!(cues[0].text, "Beat");
        assert_eq!(cues[0].hold_override, Some(2.0));
    }

    #[test]
    fn included_title_page_becomes_the_first_player_cue() {
        let mut doc = document(vec![Paragraph::new(
            1,
            Element::SceneHeading,
            "INT. ROOM - DAY",
        )]);
        doc.include_title_page = true;
        doc.title_page.title = "THE TEST".into();
        doc.title_page.author = "A. Writer".into();
        let cues = map_cues(&doc);
        assert_eq!(cues[0].kind, CueKind::TitlePage);
        assert_eq!(cues[0].text, "THE TEST\nWritten by A. Writer");
    }

    #[test]
    fn scene_and_transition_lines_stay_whole_and_action_holds_divide_across_chunks() {
        let long_line = (1..=26)
            .map(|number| format!("a{number}"))
            .collect::<Vec<_>>()
            .join(" ");
        let cues = map_cues(&document(vec![
            Paragraph::new(1, Element::SceneHeading, format!("{long_line} [[hold: 4]]")),
            Paragraph::new(2, Element::Action, format!("{long_line} [[hold: 40]]")),
            Paragraph::new(3, Element::Transition, format!("{long_line} [[hold: 4]]")),
        ]));
        assert_eq!(cues[0].kind, CueKind::Scene);
        assert_eq!(cues[0].words, word_count(&long_line));
        assert_eq!(cues[0].hold_override, Some(4.0));
        assert_eq!(cues[1].kind, CueKind::Action);
        assert_eq!(cues[2].kind, CueKind::Action);
        assert!(cues[2].continued);
        assert!(
            (cues[1].hold_override.unwrap_or_default() + cues[2].hold_override.unwrap_or_default()
                - 40.0)
                .abs()
                < 0.01
        );
        assert_eq!(cues[3].kind, CueKind::Transition);
        assert_eq!(cues[3].hold_override, Some(4.0));
    }

    #[test]
    fn export_options_validate_limits_and_supported_document_kind() {
        let mut options = ExportOptions {
            default_wpm: 0,
            ..ExportOptions::default()
        };
        assert!(matches!(
            options.validate(),
            Err(ExportError::InvalidOption(_))
        ));
        options.default_wpm = 150;
        options.base_pause = -1.0;
        assert!(matches!(
            options.validate(),
            Err(ExportError::InvalidOption(_))
        ));
        options.base_pause = f32::NAN;
        assert!(matches!(
            options.validate(),
            Err(ExportError::InvalidOption(_))
        ));
        options.base_pause = 0.8;
        options.character_colors = Some(HashMap::from([("MARA".into(), "yellow".into())]));
        assert!(matches!(
            options.validate(),
            Err(ExportError::InvalidOption(_))
        ));
        options.character_colors = None;
        options.language = Some("en_US".into());
        assert!(matches!(
            options.validate(),
            Err(ExportError::InvalidOption(_))
        ));
        options.language = Some("zh-Hant-TW".into());
        assert!(options.validate().is_ok());
        assert!(matches!(
            export_animated(
                &Document::new_novel(),
                &ExportOptions::default(),
                Path::new("ignored")
            ),
            Err(ExportError::UnsupportedDocument(_))
        ));
    }

    #[test]
    fn language_tags_accept_bcp47_forms_and_reject_malformed_tags() {
        for language in [
            "en",
            "en-US",
            "zh-Hant-TW",
            "de-CH-1901",
            "en-u-ca-gregory",
            "x-script",
        ] {
            assert!(is_bcp47_language_tag(language), "rejected {language}");
        }
        for language in ["", "en_US", "en--US", "a", "en-a", "en-rozaj-rozaj"] {
            assert!(!is_bcp47_language_tag(language), "accepted {language}");
        }
    }

    #[test]
    fn empty_document_returns_a_specific_error_without_creating_output()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut empty = Document::default();
        empty.paragraphs.clear();
        let directory = tempfile::tempdir()?;
        let output = directory.path().join("player");
        assert!(matches!(
            export_animated(&empty, &ExportOptions::default(), &output),
            Err(ExportError::EmptyDocument)
        ));
        assert!(!output.exists());
        Ok(())
    }

    #[test]
    fn export_writes_expected_files_and_grouped_cue_count() -> Result<(), Box<dyn std::error::Error>>
    {
        let directory = tempfile::tempdir()?;
        let output = directory.path().join("player");
        let options = ExportOptions {
            include_srt: true,
            character_colors: Some(HashMap::from([("MARA".into(), "#005A9C".into())])),
            ..ExportOptions::default()
        };
        let warnings = export_animated(&fixture(), &options, &output)?;
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0]
                .to_string()
                .contains("MARA's custom color #005A9C")
        );
        for file in [
            "index.html",
            "style.css",
            "script.js",
            "cues.json",
            "screenplay.srt",
        ] {
            assert!(output.join(file).is_file(), "missing {file}");
        }
        let html = fs::read_to_string(output.join("index.html"))?;
        assert!(html.contains("<html lang=\"en\" data-theme=\"auto\">"));
        let json = fs::read_to_string(output.join("cues.json"))?;
        let cues: Vec<Cue> = serde_json::from_str(&json)?;
        assert_eq!(cues.len(), 7);
        assert_eq!(cues[3].kind, CueKind::Dialogue);
        assert_eq!(cues[3].speaker.as_deref(), Some("MARA"));
        assert_eq!(cues[3].parentheticals, ["(whispering)"]);
        Ok(())
    }

    #[test]
    fn explicit_language_overrides_document_metadata() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let mut doc = fixture();
        doc.language = Some("fr-CA".into());
        let metadata_output = directory.path().join("metadata-player");
        let _warnings = export_animated(&doc, &ExportOptions::default(), &metadata_output)?;
        let metadata_html = fs::read_to_string(metadata_output.join("index.html"))?;
        assert!(metadata_html.contains("<html lang=\"fr-CA\""));

        let explicit_output = directory.path().join("explicit-player");
        let options = ExportOptions {
            language: Some("ja".into()),
            ..ExportOptions::default()
        };
        let _warnings = export_animated(&doc, &options, &explicit_output)?;
        let explicit_html = fs::read_to_string(explicit_output.join("index.html"))?;
        assert!(explicit_html.contains("<html lang=\"ja\""));

        doc.language = Some("en_US".into());
        assert!(matches!(
            export_animated(
                &doc,
                &ExportOptions::default(),
                &directory.path().join("invalid-language-player")
            ),
            Err(ExportError::InvalidOption(_))
        ));
        Ok(())
    }
}
