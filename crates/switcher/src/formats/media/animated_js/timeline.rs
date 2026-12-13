use super::{Cue, CueKind, ExportOptions};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub(crate) struct TimelineRules {
    pub reference_wpm: f64,
    pub hold_min: f64,
    pub hold_max: f64,
    pub cue_min_duration: f64,
    pub cue_gap: f64,
    pub scene_hold: f64,
    pub scene_min: f64,
    pub scene_pause: f64,
    pub action_multiplier: f64,
    pub transition_hold: f64,
    pub transition_pause: f64,
    pub parenthetical_min: f64,
    pub chunk_limit: usize,
    pub split_threshold: usize,
    pub chars_per_word: usize,
    pub cjk_chars_per_word: usize,
}

impl Default for TimelineRules {
    fn default() -> Self {
        Self {
            reference_wpm: 150.0,
            hold_min: 0.2,
            hold_max: 120.0,
            cue_min_duration: 1.0,
            cue_gap: 0.08,
            scene_hold: 2.5,
            scene_min: 1.5,
            scene_pause: 0.5,
            action_multiplier: 1.2,
            transition_hold: 1.5,
            transition_pause: 0.5,
            parenthetical_min: 0.5,
            chunk_limit: 20,
            split_threshold: 25,
            chars_per_word: 5,
            cjk_chars_per_word: 2,
        }
    }
}

pub(crate) fn clamp_hold(seconds: f32) -> f32 {
    seconds.clamp(
        TimelineRules::default().hold_min as f32,
        TimelineRules::default().hold_max as f32,
    )
}

#[derive(Clone)]
struct Phrase {
    text: String,
    separator_before: String,
}

#[derive(Clone)]
struct Unit {
    text: String,
    separator_before: String,
    weight: usize,
    phrase_end: bool,
}

fn is_cjk(character: char) -> bool {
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

fn is_cjk_punctuation(character: char) -> bool {
    matches!(character, '。' | '！' | '？' | '、' | '，' | '；' | '：')
}

fn is_split_punctuation(character: char) -> bool {
    matches!(character, '.' | '!' | '?' | ',' | ';' | ':' | '—') || is_cjk_punctuation(character)
}

fn is_abbreviation_period(text: &str, offset: usize) -> bool {
    let preceding = text[..offset].trim_end();
    let token = preceding
        .split_whitespace()
        .last()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        token.as_str(),
        "mr" | "mrs"
            | "ms"
            | "mx"
            | "dr"
            | "st"
            | "prof"
            | "sr"
            | "jr"
            | "vs"
            | "etc"
            | "e"
            | "e.g"
            | "i"
            | "i.e"
            | "u.s"
            | "sen"
            | "rep"
            | "gov"
    )
}

fn split_phrases(text: &str) -> Vec<Phrase> {
    let mut phrases = Vec::new();
    let mut start = 0;
    let mut separator_before = String::new();
    for (offset, character) in text.char_indices() {
        if !is_split_punctuation(character) {
            continue;
        }
        if character == '.' && is_abbreviation_period(text, offset) {
            continue;
        }
        if character == '.'
            && text[..offset]
                .chars()
                .next_back()
                .is_some_and(char::is_numeric)
            && text[offset + 1..]
                .chars()
                .next()
                .is_some_and(char::is_numeric)
        {
            continue;
        }
        let mut end = offset + character.len_utf8();
        if !is_cjk_punctuation(character) && character != '—' {
            while text[end..]
                .chars()
                .next()
                .is_some_and(|next| matches!(next, '"' | '\'' | ')' | ']' | '}'))
            {
                let next = text[end..].chars().next().unwrap_or(' ');
                end += next.len_utf8();
            }
            if text[end..]
                .chars()
                .next()
                .is_some_and(|next| !next.is_whitespace())
            {
                continue;
            }
        }
        let phrase = text[start..end].trim();
        if !phrase.is_empty() {
            phrases.push(Phrase {
                text: phrase.to_owned(),
                separator_before: std::mem::take(&mut separator_before),
            });
        }
        let next = &text[end..];
        let whitespace_len = next.len() - next.trim_start().len();
        start = end + whitespace_len;
        separator_before = if whitespace_len > 0 {
            " ".into()
        } else {
            String::new()
        };
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        phrases.push(Phrase {
            text: tail.to_owned(),
            separator_before,
        });
    }
    if phrases.is_empty() {
        phrases.push(Phrase {
            text: text.into(),
            separator_before: String::new(),
        });
    }
    phrases
}

fn token_weight(_: &str) -> usize {
    2
}

fn units_for_phrase(phrase: &Phrase) -> Vec<Unit> {
    let separator = phrase.separator_before.clone();
    let tokens = phrase.text.split_whitespace().collect::<Vec<_>>();
    if tokens.len() > 1 {
        let mut units = Vec::<Unit>::new();
        for (token_index, token) in tokens.iter().enumerate() {
            if token.chars().any(is_cjk) {
                let graphemes = unicode_segmentation::UnicodeSegmentation::graphemes(*token, true)
                    .collect::<Vec<_>>();
                for (index, grapheme) in graphemes.iter().enumerate() {
                    units.push(Unit {
                        text: (*grapheme).into(),
                        separator_before: if index == 0 && token_index == 0 {
                            separator.clone()
                        } else if index == 0 {
                            " ".into()
                        } else {
                            String::new()
                        },
                        weight: if grapheme.chars().any(is_cjk) { 1 } else { 2 },
                        phrase_end: false,
                    });
                }
            } else {
                units.push(Unit {
                    text: (*token).into(),
                    separator_before: if token_index == 0 {
                        separator.clone()
                    } else {
                        " ".into()
                    },
                    weight: token_weight(token),
                    phrase_end: false,
                });
            }
        }
        if let Some(last) = units.last_mut() {
            last.phrase_end = true;
        }
        return units;
    }

    let token = tokens.first().copied().unwrap_or(phrase.text.as_str());
    if token.chars().any(is_cjk) {
        let mut units = Vec::<Unit>::new();
        for grapheme in unicode_segmentation::UnicodeSegmentation::graphemes(token, true) {
            if grapheme.chars().all(is_cjk_punctuation) {
                if let Some(last) = units.last_mut() {
                    last.text.push_str(grapheme);
                } else {
                    units.push(Unit {
                        text: grapheme.into(),
                        separator_before: separator.clone(),
                        weight: 0,
                        phrase_end: false,
                    });
                }
            } else {
                units.push(Unit {
                    text: grapheme.into(),
                    separator_before: if units.is_empty() {
                        separator.clone()
                    } else {
                        String::new()
                    },
                    weight: if grapheme.chars().any(is_cjk) { 1 } else { 2 },
                    phrase_end: false,
                });
            }
        }
        if let Some(last) = units.last_mut() {
            last.phrase_end = true;
        }
        return units;
    }

    vec![Unit {
        text: token.into(),
        separator_before: separator,
        weight: token_weight(token),
        phrase_end: true,
    }]
}

pub(crate) fn split_long_line(text: &str) -> Vec<String> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if super::word_count(&normalized) <= TimelineRules::default().split_threshold {
        return vec![normalized];
    }

    let phrases = split_phrases(&normalized);
    let mut units = Vec::new();
    for phrase in &phrases {
        units.extend(units_for_phrase(phrase));
    }
    if units.len() <= 1 {
        return vec![normalized];
    }
    let rules = TimelineRules::default();
    let total_weight = units.iter().map(|unit| unit.weight).sum::<usize>();
    let capacity = rules.chunk_limit * 2;
    let chunk_count = total_weight.div_ceil(capacity).max(2);
    let mut chunks = Vec::with_capacity(chunk_count);
    let mut start = 0;
    let mut remaining_weight = total_weight;

    for chunk_number in 0..chunk_count {
        let chunks_remaining = chunk_count - chunk_number;
        let target_weight = remaining_weight.div_ceil(chunks_remaining);
        let mut end = start;
        let mut chunk_weight = 0;
        while end < units.len() {
            let next_weight = units[end].weight;
            if end > start && chunk_weight + next_weight > target_weight {
                break;
            }
            chunk_weight += next_weight;
            end += 1;
            if chunk_weight >= target_weight {
                break;
            }
        }
        if chunk_number + 1 < chunk_count && end < units.len() {
            let mut best_boundary = None;
            let mut cumulative = 0;
            for index in start..units.len() - 1 {
                cumulative += units[index].weight;
                if units[index].phrase_end
                    && cumulative.abs_diff(target_weight) <= 4
                    && best_boundary
                        .is_none_or(|(distance, _)| cumulative.abs_diff(target_weight) < distance)
                {
                    best_boundary = Some((cumulative.abs_diff(target_weight), index + 1));
                }
            }
            if let Some((_, boundary)) = best_boundary {
                end = boundary;
                chunk_weight = units[start..end].iter().map(|unit| unit.weight).sum();
            }
        }
        if end <= start {
            end = (start + 1).min(units.len());
            chunk_weight = units[start..end].iter().map(|unit| unit.weight).sum();
        }
        let mut chunk = String::new();
        for (index, unit) in units[start..end].iter().enumerate() {
            if index > 0 || start > 0 {
                chunk.push_str(&unit.separator_before);
            }
            chunk.push_str(&unit.text);
        }
        chunks.push(chunk.trim().to_owned());
        start = end;
        remaining_weight = remaining_weight.saturating_sub(chunk_weight);
    }
    if start < units.len() {
        let mut tail = String::new();
        for unit in &units[start..] {
            tail.push_str(&unit.separator_before);
            tail.push_str(&unit.text);
        }
        if !tail.trim().is_empty() {
            chunks.push(tail.trim().into());
        }
    }
    chunks
        .into_iter()
        .filter(|chunk| !chunk.is_empty())
        .collect()
}

pub(crate) fn duration_seconds(cue: &Cue, options: &ExportOptions, rules: &TimelineRules) -> f64 {
    if let Some(override_seconds) = cue.hold_override {
        return f64::from(clamp_hold(override_seconds)).max(rules.cue_min_duration);
    }
    let scale = rules.reference_wpm / f64::from(options.default_wpm);
    let formula = f64::from(options.base_pause) * scale
        + (cue.words as f64 / f64::from(options.default_wpm)) * 60.0;
    let duration = match cue.kind {
        CueKind::Scene => (rules.scene_hold * scale).max(rules.scene_min),
        CueKind::Parenthetical => formula.max(rules.parenthetical_min),
        CueKind::Action => formula * rules.action_multiplier,
        CueKind::Transition => rules.transition_hold * scale,
        CueKind::Character
        | CueKind::Dialogue
        | CueKind::Lyrics
        | CueKind::Centered
        | CueKind::ActBreak
        | CueKind::TitlePage
        | CueKind::Pause => formula,
    };
    duration.max(rules.cue_min_duration)
}

pub(crate) fn pause_after(cue: &Cue, rules: &TimelineRules) -> f64 {
    match cue.kind {
        CueKind::Scene => rules.scene_pause,
        CueKind::Transition => rules.transition_pause,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animated_js::{CueKind, Style};

    fn make_cue(kind: CueKind, text: &str, words: usize) -> Cue {
        Cue {
            kind,
            text: text.into(),
            speaker: None,
            words,
            hold_override: None,
            color_override: None,
            parentheticals: Vec::new(),
            speaker_key: None,
            continued: false,
        }
    }

    #[test]
    fn duration_uses_word_count_kind_rules_and_speed_scaling() {
        let options = ExportOptions::default();
        let rules = TimelineRules::default();
        let two_words = make_cue(CueKind::Dialogue, "one two", 2);
        assert!((duration_seconds(&two_words, &options, &rules) - 1.6).abs() < 0.001);
        let action = make_cue(CueKind::Action, "one two", 2);
        assert!((duration_seconds(&action, &options, &rules) - 1.92).abs() < 0.001);
        assert_eq!(
            duration_seconds(&make_cue(CueKind::Scene, "Scene", 1), &options, &rules),
            2.5
        );
        assert_eq!(
            duration_seconds(
                &make_cue(CueKind::Transition, "CUT TO:", 2),
                &options,
                &rules
            ),
            1.5
        );
        let fast = ExportOptions {
            default_wpm: 220,
            ..options.clone()
        };
        assert!(duration_seconds(&make_cue(CueKind::Scene, "Scene", 1), &fast, &rules) < 2.5);
        let held = Cue {
            hold_override: Some(3.0),
            ..two_words
        };
        assert_eq!(duration_seconds(&held, &fast, &rules), 3.0);
        let no_pause = ExportOptions {
            base_pause: 0.0,
            ..options
        };
        assert_eq!(
            duration_seconds(
                &make_cue(CueKind::Parenthetical, "(yes)", 0),
                &no_pause,
                &rules
            ),
            1.0
        );
        assert_eq!(clamp_hold(1.0e30), 120.0);
    }

    #[test]
    fn shared_timeline_fixtures_match_rust_calculations() -> Result<(), serde_json::Error> {
        #[derive(serde::Deserialize)]
        struct DurationFixture {
            kind: String,
            words: usize,
            wpm: u32,
            base_pause: f32,
            hold_override: Option<f32>,
            expected: f64,
        }

        #[derive(serde::Deserialize)]
        struct FixtureFile {
            durations: Vec<DurationFixture>,
        }

        let fixtures: FixtureFile = serde_json::from_str(include_str!(
            "../../../../../../../ScrupulousSandbox/fixtures/animated_timeline_fixtures.json"
        ))?;
        for fixture in fixtures.durations {
            let kind = match fixture.kind.as_str() {
                "scene" => CueKind::Scene,
                "transition" => CueKind::Transition,
                "action" => CueKind::Action,
                "dialogue" => CueKind::Dialogue,
                "parenthetical" => CueKind::Parenthetical,
                _ => continue,
            };
            let cue = Cue {
                kind,
                text: String::new(),
                speaker: None,
                words: fixture.words,
                hold_override: fixture.hold_override,
                color_override: None,
                parentheticals: Vec::new(),
                speaker_key: None,
                continued: false,
            };
            let options = ExportOptions {
                default_wpm: fixture.wpm,
                base_pause: fixture.base_pause,
                ..ExportOptions::default()
            };
            let actual = duration_seconds(&cue, &options, &TimelineRules::default());
            assert!((actual - fixture.expected).abs() < 1e-6);
        }
        Ok(())
    }

    #[test]
    fn long_lines_split_at_boundaries_into_balanced_chunks() {
        let source = (1..=26)
            .map(|number| format!("w{number}"))
            .collect::<Vec<_>>()
            .join(" ");
        let chunks = split_long_line(&source);
        assert_eq!(
            chunks
                .iter()
                .map(|chunk| super::super::word_count(chunk))
                .collect::<Vec<_>>(),
            [13, 13]
        );

        let sentence = "Mr. Smith found a clue. Then he wrote a very long note and left it by the door, where his neighbor found it, read it, and called the police before sunset.";
        let chunks = split_long_line(sentence);
        assert!(
            chunks
                .iter()
                .all(|chunk| super::super::word_count(chunk) <= 20)
        );
        assert!(chunks.iter().any(|chunk| chunk.contains("Mr. Smith")));

        let cjk = "日本語の文章を読む速度を適切に測り長い文章を複数の表示単位に分割するためのテスト文章です。さらに続きを追加して二十文字を大きく超える文章にしています。";
        let cjk_chunks = split_long_line(cjk);
        assert!(cjk_chunks.len() > 1);
        assert!(
            cjk_chunks
                .iter()
                .all(|chunk| super::super::word_count(chunk) <= 20)
        );
    }

    #[test]
    fn style_precedence_keeps_the_first_present_value() {
        let dialogue = Style {
            hold: Some(4.0),
            color: None,
        };
        let parenthetical = Style {
            hold: Some(2.0),
            color: Some("#123456".into()),
        };
        let character = Style {
            hold: Some(1.0),
            color: Some("#654321".into()),
        };
        let combined = dialogue.or(parenthetical).or(character);
        assert_eq!(combined.hold, Some(4.0));
        assert_eq!(combined.color.as_deref(), Some("#123456"));
    }
}
