//! Learn a page's speech column from cue/speech pairs instead of a fixed PDF indent.
use super::super::super::model::{ClassifiedLine, LineFragment};
use super::super::super::screenplay::{
    classify_screenplay_line, is_character_cue_line, is_character_extension_token,
    is_standalone_parenthetical, split_character_extension,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn speaker_names(pages: &[Vec<LineFragment>]) -> BTreeSet<String> {
    let mut names = BTreeMap::<String, usize>::new();
    for page in pages {
        let layout = PageLayout::infer(page);
        for line in page {
            let original = classify_screenplay_line(&line.text, line.min_x);
            let classified = match &layout {
                Some(layout) => layout.classify(line, original, false, false),
                None => original,
            };
            let ClassifiedLine::Character { name, .. } = classified else {
                continue;
            };
            let key = name_key(&name);
            if names.len() < 1024 || names.contains_key(&key) {
                *names.entry(key).or_default() += 1;
            }
        }
    }
    names
        .into_iter()
        .filter_map(|(name, count)| (count >= 2).then_some(name))
        .collect()
}

fn name_key(name: &str) -> String {
    let upper = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase();
    // OCR commonly reads the numeric ordinal in a cast cue as a lowercase i.
    upper
        .strip_prefix("IST ")
        .map_or_else(|| upper.clone(), |tail| format!("1ST {tail}"))
}

fn known_cue(text: &str, names: &BTreeSet<String>) -> bool {
    let (name, _) = split_character_extension(text);
    if name.len() > 38 || name.ends_with(['!', '?', ',', ':']) {
        return false;
    }
    if names.contains(&name_key(&name)) {
        return true;
    }
    // A cue can have a stray trailing period. Recover it only when the entire
    // preceding name is already established and the row has speech geometry.
    if let Some(name) = name.strip_suffix('.') {
        return names.contains(&name_key(name));
    }
    let words = name.split_whitespace().collect::<Vec<_>>();
    for split in 1..words.len() {
        let before = words[..split].join(" ");
        let after = words[split..].join(" ");
        if (before.chars().filter(|c| c.is_alphanumeric()).count() <= 2
            && names.contains(&name_key(&after)))
            || (after.chars().filter(|c| c.is_alphanumeric()).count() <= 2
                && names.contains(&name_key(&before)))
        {
            return true;
        }
    }
    false
}

fn is_title_case_cue(text: &str) -> bool {
    let (name, _) = split_character_extension(text);
    let mut words = name.split_whitespace();
    name.len() <= 38
        && name.chars().any(char::is_lowercase)
        && words.clone().count() <= 5
        && words.all(|word| {
            word.starts_with(char::is_uppercase)
                && word
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-'))
                || word.len() <= 4 && word.ends_with('.') && word.starts_with(char::is_uppercase)
        })
}

pub(super) struct PageLayout {
    dialogue_left: f32,
    action_left: Option<f32>,
    cue_left: f32,
    speech_gap: f32,
}

impl PageLayout {
    pub(super) fn dialogue_left(&self) -> f32 {
        self.dialogue_left
    }

    pub(super) fn infer(lines: &[LineFragment]) -> Option<Self> {
        Self::infer_with_names(lines, None)
    }

    // A sparse page can use one cue/speech pair only when other pages have already
    // established that speaker. Its own coordinates still determine the columns.
    pub(super) fn infer_with_speakers(
        lines: &[LineFragment],
        names: &BTreeSet<String>,
    ) -> Option<Self> {
        Self::infer(lines).or_else(|| Self::infer_with_names(lines, Some(names)))
    }

    fn infer_with_names(lines: &[LineFragment], names: Option<&BTreeSet<String>>) -> Option<Self> {
        let mut speech = Vec::new();
        let mut cues = Vec::new();
        for (index, cue) in lines.iter().enumerate() {
            if !(180.0..=400.0).contains(&cue.min_x)
                || !is_character_cue_line(&cue.text)
                || names.is_some_and(|names| !known_cue(&cue.text, names))
            {
                continue;
            }
            let mut depth = 0_usize;
            let mut previous_y = cue.y;
            for line in lines.iter().skip(index + 1).take(8) {
                if !(0.0..=30.0).contains(&(line.y - previous_y)) || line.y <= previous_y {
                    break;
                }
                previous_y = line.y;
                if is_standalone_parenthetical(&line.text) || depth > 0 {
                    for c in line.text.chars() {
                        match c {
                            '(' => depth += 1,
                            ')' => depth = depth.saturating_sub(1),
                            _ => {}
                        }
                    }
                    continue;
                }
                if is_character_extension_token(&line.text) {
                    continue;
                }
                if (35.0..=130.0).contains(&(cue.min_x - line.min_x))
                    && matches!(
                        classify_screenplay_line(&line.text, line.min_x),
                        ClassifiedLine::Action(_)
                            | ClassifiedLine::Dialogue(_)
                            | ClassifiedLine::Character { .. }
                    )
                {
                    speech.push(line.min_x);
                    cues.push((line.min_x, cue.min_x));
                }
                break;
            }
        }
        let minimum = if names.is_some() { 1 } else { 2 };
        let dialogue_left = column(&mut speech, minimum, true)?;
        let mut cues = cues
            .into_iter()
            .filter_map(|(speech, cue)| ((speech - dialogue_left).abs() <= 16.0).then_some(cue))
            .collect::<Vec<_>>();
        let cue_left = column(&mut cues, minimum, true)?;
        // Double-spaced sitcom speech needs evidence from aligned speech rows,
        // rather than a large blank gap before one cue or action paragraph.
        let mut gaps = lines
            .windows(2)
            .filter(|pair| {
                pair.iter().all(|line| {
                    (line.min_x - dialogue_left).abs() <= 16.0
                        && matches!(
                            classify_screenplay_line(&line.text, line.min_x),
                            ClassifiedLine::Action(_) | ClassifiedLine::Dialogue(_)
                        )
                })
            })
            .map(|pair| pair[1].y - pair[0].y)
            .filter(|gap| (8.0..=30.0).contains(gap))
            .collect::<Vec<_>>();
        let speech_gap =
            spacing(&mut gaps, minimum).map_or(18.5, |gap| (gap + 4.0).clamp(18.5, 30.0));
        let mut action = lines
            .iter()
            .filter(|line| {
                (40.0..=dialogue_left - 35.0).contains(&line.min_x)
                    && line.text.chars().filter(|c| c.is_alphabetic()).count() >= 3
                    && matches!(
                        classify_screenplay_line(&line.text, line.min_x),
                        ClassifiedLine::Action(_) | ClassifiedLine::Dialogue(_)
                    )
            })
            .map(|line| line.min_x)
            .collect::<Vec<_>>();
        Some(Self {
            dialogue_left,
            action_left: column(&mut action, 3, false),
            cue_left,
            speech_gap,
        })
    }

    pub(super) fn recover_context<'a>(
        &self,
        line: &LineFragment,
        original: ClassifiedLine,
        following: impl Iterator<Item = &'a LineFragment>,
        names: &BTreeSet<String>,
        in_speech: bool,
        single_spaced: bool,
    ) -> ClassifiedLine {
        if !matches!(
            original,
            ClassifiedLine::Action(_) | ClassifiedLine::Dialogue(_)
        ) {
            return original;
        }
        let cue = (self.dialogue_left + 24.0..=self.cue_left + 20.0).contains(&line.min_x)
            && (!in_speech || !single_spaced || (line.min_x - self.cue_left).abs() <= 16.0)
            && (known_cue(&line.text, names)
                || (!in_speech || !single_spaced)
                    && (line.min_x - self.cue_left).abs() <= 12.0
                    && is_title_case_cue(&line.text));
        let direction = in_speech
            && single_spaced
            && (self.dialogue_left + 24.0..=self.cue_left - 12.0).contains(&line.min_x)
            && !line.text.contains('(')
            && line.text.ends_with(')')
            && line.text.chars().any(char::is_alphabetic);
        if (cue || direction) && self.followed_by_speech(line.y, following) {
            if cue {
                let (name, extension) = split_character_extension(&line.text);
                return ClassifiedLine::Character { name, extension };
            }
            return ClassifiedLine::Parenthetical(format!("({}", line.text));
        }
        original
    }

    fn followed_by_speech<'a>(
        &self,
        mut y: f32,
        following: impl Iterator<Item = &'a LineFragment>,
    ) -> bool {
        let mut depth = 0_usize;
        for line in following.take(8) {
            if !(0.0..=self.speech_gap.max(18.5)).contains(&(line.y - y)) || line.y <= y {
                return false;
            }
            y = line.y;
            if is_standalone_parenthetical(&line.text) || depth > 0 {
                for c in line.text.chars() {
                    match c {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                }
                continue;
            }
            return (line.min_x - self.dialogue_left).abs() <= 18.0
                && matches!(
                    classify_screenplay_line(&line.text, line.min_x),
                    ClassifiedLine::Action(_)
                        | ClassifiedLine::Dialogue(_)
                        | ClassifiedLine::Character { .. }
                );
        }
        false
    }

    pub(super) fn classify(
        &self,
        line: &LineFragment,
        original: ClassifiedLine,
        in_speech: bool,
        single_spaced: bool,
    ) -> ClassifiedLine {
        if !matches!(
            original,
            ClassifiedLine::Action(_)
                | ClassifiedLine::Dialogue(_)
                | ClassifiedLine::Character { .. }
        ) {
            return original;
        }
        // Keep the original coordinates for wrapping, parentheticals and dual dialogue.
        // Only the ordinary cue/dialogue/action classifier sees a canonical speech indent.
        let adjusted =
            classify_screenplay_line(&line.text, line.min_x + 205.0 - self.dialogue_left);
        match adjusted {
            ClassifiedLine::Dialogue(text) => {
                let near_speech = (line.min_x - self.dialogue_left).abs() <= 18.0;
                let at_action = self
                    .action_left
                    .is_some_and(|left| line.min_x < (left + self.dialogue_left) * 0.5);
                if at_action {
                    return ClassifiedLine::Action(text);
                }
                match original {
                    ClassifiedLine::Action(_) if !in_speech || (!near_speech && !single_spaced) => {
                        original
                    }
                    ClassifiedLine::Character { .. }
                        if !in_speech || !near_speech || !single_spaced =>
                    {
                        original
                    }
                    ClassifiedLine::Dialogue(_) if !near_speech && !in_speech => {
                        ClassifiedLine::Action(text)
                    }
                    _ => ClassifiedLine::Dialogue(text),
                }
            }
            ClassifiedLine::Character { .. } => adjusted,
            ClassifiedLine::Action(_) => match original {
                ClassifiedLine::Character { .. } => original,
                _ => adjusted,
            },
            _ => original,
        }
    }

    pub(super) fn speech_continuation(&self, line: &LineFragment, dy: f32) -> bool {
        dy > 0.0 && dy <= self.speech_gap && (line.min_x - self.dialogue_left).abs() <= 18.0
    }
}

/// Recover the action margin on a page with scene headings but too few cues
/// to learn speech columns. A fixed 140pt cutoff splits wide-margin narration.
pub(super) fn action_margin_without_speech(lines: &[LineFragment]) -> Option<f32> {
    if !lines
        .iter()
        .any(|line| super::super::super::screenplay::is_scene_heading(&line.text))
    {
        return None;
    }
    let mut margins = lines
        .iter()
        .filter(|line| {
            (65.0..=190.0).contains(&line.min_x)
                && line.text.chars().filter(|c| c.is_lowercase()).count() >= 8
                && matches!(
                    classify_screenplay_line(&line.text, line.min_x),
                    ClassifiedLine::Action(_) | ClassifiedLine::Dialogue(_)
                )
        })
        .map(|line| line.min_x)
        .collect::<Vec<_>>();
    column(&mut margins, 3, true)
}

fn spacing(gaps: &mut [f32], minimum: usize) -> Option<f32> {
    if gaps.len() < minimum {
        return None;
    }
    gaps.sort_by(f32::total_cmp);
    let median = gaps[gaps.len() / 2];
    (gaps
        .iter()
        .filter(|gap| (**gap - median).abs() <= 3.0)
        .count()
        * 5
        >= gaps.len() * 3)
        .then_some(median)
}

/// A compact, dominant cluster must support speech learning; ambiguous layouts retain
/// the existing rules. Sorting keeps inference bounded even on pages with many lines.
fn column(values: &mut [f32], minimum: usize, dominant: bool) -> Option<f32> {
    if values.len() < minimum || values.iter().any(|x| !x.is_finite()) {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let (mut left, mut best) = (0, (0, 0));
    for right in 0..values.len() {
        while values[right] - values[left] > 16.0 {
            left += 1;
        }
        if right + 1 - left > best.1 - best.0 {
            best = (left, right + 1);
        }
    }
    let count = best.1 - best.0;
    if count < minimum || (dominant && count * 5 < values.len() * 3) {
        return None;
    }
    Some(values[best.0 + count / 2])
}
/// Page breaks can split an action or speech sentence. Match the printed column
/// and require a lowercase continuation to avoid merging a new block.
pub(super) fn wraps_page(previous: &LineFragment, next: &LineFragment) -> bool {
    let ending = previous.text.trim_end_matches(['"', '”', ')']);
    let open_sentence = !ending.ends_with(['.', '?', '!', ':']) || ending.ends_with("...");
    (0.0..=132.0).contains(&next.y)
        && (next.min_x - previous.min_x).abs() <= 12.0
        && open_sentence
        && next
            .text
            .trim_start_matches(['"', '“', '‘'])
            .starts_with(char::is_lowercase)
}
