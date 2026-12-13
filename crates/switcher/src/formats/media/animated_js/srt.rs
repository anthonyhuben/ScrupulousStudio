use super::{Cue, CueKind, ExportOptions, timeline};
use unicode_linebreak::linebreaks;
use unicode_width::UnicodeWidthStr;

pub(crate) fn format_timestamp(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

fn hard_break_index(text: &str, max_columns: usize) -> usize {
    let mut width = 0;
    let mut end = 0;
    for (start, grapheme) in unicode_segmentation::UnicodeSegmentation::grapheme_indices(text, true)
    {
        let grapheme_width = UnicodeWidthStr::width(grapheme);
        if end > 0 && width + grapheme_width > max_columns {
            break;
        }
        width += grapheme_width;
        end = start + grapheme.len();
        if width >= max_columns {
            break;
        }
    }
    end
}

fn wrap_text(text: &str, first_prefix: &str, max_columns: usize) -> Vec<String> {
    let full_text = match (first_prefix.is_empty(), text.is_empty()) {
        (true, _) => text.to_owned(),
        (false, true) => first_prefix.to_owned(),
        (false, false) => format!("{first_prefix} {text}"),
    };
    let has_wide_grapheme =
        unicode_segmentation::UnicodeSegmentation::graphemes(full_text.as_str(), true)
            .any(|grapheme| UnicodeWidthStr::width(grapheme) > 1);
    let limit = if has_wide_grapheme {
        max_columns.min(32)
    } else {
        max_columns
    };
    if full_text.is_empty() {
        return vec![String::new()];
    }
    let breaks = linebreaks(&full_text)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let mut lines = Vec::new();
    let mut start = 0;
    while start < full_text.len() {
        let mut last_fit = None;
        for end in breaks.iter().copied().filter(|end| *end > start) {
            if UnicodeWidthStr::width(full_text[start..end].trim_end()) <= limit {
                last_fit = Some(end);
            } else {
                break;
            }
        }
        if let Some(end) = last_fit {
            let line = full_text[start..end].trim();
            if !line.is_empty() {
                lines.push(line.to_owned());
            }
            start = end;
            while start < full_text.len() {
                let Some(character) = full_text[start..].chars().next() else {
                    break;
                };
                if !character.is_whitespace() {
                    break;
                }
                start += character.len_utf8();
            }
        } else {
            let tail = &full_text[start..];
            let end = hard_break_index(tail, limit);
            if end == 0 {
                break;
            }
            lines.push(tail[..end].trim().to_owned());
            start += end;
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn cue_text(cue: &Cue) -> Vec<String> {
    let mut parts = cue.parentheticals.clone();
    if cue.kind != CueKind::Character || cue.speaker.is_none() {
        parts.push(cue.text.clone());
    }
    let body = parts.join(" ");
    let prefix = cue.speaker.as_ref().map(|speaker| {
        if cue.continued
            && !speaker
                .replace('’', "'")
                .to_uppercase()
                .contains("(CONT'D)")
        {
            format!("{speaker} (CONT'D):")
        } else {
            format!("{speaker}:")
        }
    });
    wrap_text(&body, prefix.as_deref().unwrap_or(""), 42)
}

pub(crate) fn write_srt(
    cues: &[Cue],
    options: &ExportOptions,
    rules: &timeline::TimelineRules,
) -> String {
    let mut output = String::new();
    let mut cursor_ms = 0_u64;
    for (index, cue) in cues.iter().enumerate() {
        let start_ms = cursor_ms;
        let duration_ms = (timeline::duration_seconds(cue, options, rules) * 1_000.0)
            .round()
            .max(1.0) as u64;
        let end_ms = start_ms.saturating_add(duration_ms);
        output.push_str(&(index + 1).to_string());
        output.push('\n');
        output.push_str(&format_timestamp(start_ms));
        output.push_str(" --> ");
        output.push_str(&format_timestamp(end_ms));
        output.push('\n');
        output.push_str(&cue_text(cue).join("\n"));
        output.push_str("\n\n");
        let gap = if index + 1 < cues.len() {
            rules.cue_gap
        } else {
            0.0
        };
        cursor_ms = end_ms.saturating_add(
            ((timeline::pause_after(cue, rules) + gap) * 1_000.0)
                .round()
                .max(0.0) as u64,
        );
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animated_js::CueKind;
    use unicode_width::UnicodeWidthStr;

    fn cue(kind: CueKind, text: &str, words: usize) -> Cue {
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
    fn timestamp_has_srt_shape_and_hours_can_exceed_two_digits() {
        assert_eq!(format_timestamp(3_723_004), "01:02:03,004");
        assert_eq!(format_timestamp(360_000_000), "100:00:00,000");
    }

    #[test]
    fn cues_do_not_overlap_and_scene_pauses_are_kept() {
        let cues = [
            Cue {
                words: 4,
                ..cue(CueKind::Scene, "INT. ROOM - DAY", 4)
            },
            cue(CueKind::Action, "A light flickers.", 3),
        ];
        let rules = timeline::TimelineRules::default();
        let srt = write_srt(&cues, &ExportOptions::default(), &rules);
        assert!(srt.contains("00:00:00,000 --> 00:00:02,500"));
        assert!(srt.contains("00:00:03,080 --> 00:00:05,480"));
    }

    #[test]
    fn dialogue_is_wrapped_and_speaker_is_prefixed() {
        let mut dialogue = cue(
            CueKind::Dialogue,
            "A long sentence with enough words to wrap across several lines while keeping the character label visible at the start.",
            22,
        );
        dialogue.speaker = Some("MARA".into());
        let text = cue_text(&dialogue);
        assert!(text[0].starts_with("MARA:"));
        assert!(
            text.iter()
                .all(|line| UnicodeWidthStr::width(line.as_str()) <= 42)
        );
    }

    #[test]
    fn long_words_empty_text_and_long_speaker_prefixes_wrap_without_losing_text() {
        let word = "A".repeat(55);
        let lines = wrap_text(&word, "", 42);
        assert_eq!(lines.concat(), word);
        assert!(
            lines
                .iter()
                .all(|line| UnicodeWidthStr::width(line.as_str()) <= 42)
        );
        assert_eq!(wrap_text("", "", 42), [""]);

        let prefix = "M".repeat(55);
        let lines = wrap_text("body", &prefix, 42);
        assert!(
            lines
                .iter()
                .all(|line| UnicodeWidthStr::width(line.as_str()) <= 42)
        );
        assert_eq!(
            lines.concat().replace(' ', ""),
            format!("{prefix} body").replace(' ', "")
        );
    }

    #[test]
    fn orphan_character_and_curly_continued_speaker_are_rendered_once() {
        let mut orphan = cue(CueKind::Character, "MARA", 1);
        orphan.speaker = Some("MARA".into());
        assert_eq!(cue_text(&orphan), ["MARA:"]);

        let mut continued = cue(CueKind::Dialogue, "Wait.", 1);
        continued.speaker = Some("MARA (CONT’D)".into());
        continued.continued = true;
        let lines = cue_text(&continued);
        assert!(lines[0].starts_with("MARA (CONT’D):"));
        assert!(!lines[0].contains("(CONT'D)"));
    }

    #[test]
    fn cjk_wrap_uses_display_columns_and_keeps_punctuation_with_text() {
        let source = "（日本語の台詞です。句読点を次の行の先頭に残さず、全角文字を十六文字程度で折り返します！）".repeat(3);
        let lines = wrap_text(&source, "", 42);
        assert!(lines.len() > 1);
        assert!(
            lines
                .iter()
                .all(|line| UnicodeWidthStr::width(line.as_str()) <= 32)
        );
        assert_eq!(lines.concat(), source);
        assert!(lines.iter().skip(1).all(|line| {
            !line.chars().next().is_some_and(|character| {
                matches!(
                    character,
                    '。' | '，' | '；' | '：' | '！' | '？' | '、' | '）' | '」' | '』'
                )
            })
        }));
    }

    #[test]
    fn short_subtitles_get_a_one_second_floor_and_an_eighty_millisecond_gap() {
        let cues = [
            cue(CueKind::Parenthetical, "(beat)", 0),
            cue(CueKind::Action, "Go.", 1),
        ];
        let rules = timeline::TimelineRules::default();
        let srt = write_srt(&cues, &ExportOptions::default(), &rules);
        assert!(srt.contains("00:00:00,000 --> 00:00:01,000"));
        assert!(srt.contains("00:00:01,080 -->"));
    }

    #[test]
    fn cjk_timeline_splits_round_trip_without_reordering_text() {
        let source = "日本語の長い台詞を適切な表示単位に分割して元の句読点と文章の順序を保つための確認です。".repeat(3);
        let chunks = timeline::split_long_line(&source);
        assert!(chunks.len() > 1);
        assert_eq!(chunks.concat(), source);
    }
}
