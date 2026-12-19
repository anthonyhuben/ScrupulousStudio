//! Prefix lookup over the part of the screenplay before the active paragraph.
use scrupulous_studio_doc::{Document, Element, Paragraph, character_name};
use scrupulous_switcher::text::{completion_fragment, completion_key};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy)]
struct Hit {
    paragraph: usize,
    offset: usize,
}

#[derive(Default)]
pub struct WritingHistory {
    words: BTreeMap<String, Vec<Hit>>,
    lines: BTreeMap<String, Vec<Hit>>,
    speakers: Vec<Option<usize>>,
    cue: Option<usize>,
    scene: usize,
}

fn previous_words(text: &str) -> impl Iterator<Item = &str> {
    text.rsplit(['.', '?', '!', '\n'])
        .next()
        .unwrap_or("")
        .rsplit(|ch: char| !ch.is_alphabetic())
        .filter(|word| !word.is_empty())
        .take(2)
}

fn speaker_match(doc: &Document, left: Option<usize>, right: Option<usize>) -> bool {
    if let (Some(a), Some(b)) = (left, right) {
        return a == b
            || character_name(&doc.paragraphs[a].text) == character_name(&doc.paragraphs[b].text);
    }
    false
}

impl WritingHistory {
    /// The active paragraph is supplied live. Typing into it never requires
    /// rebuilding the index. Moving forward only appends the newly passed lines.
    pub fn advance(&mut self, prior: &[Paragraph]) {
        if prior.len() < self.speakers.len() {
            *self = Self::default();
        }
        for (at, p) in prior.iter().enumerate().skip(self.speakers.len()) {
            if p.kind == Element::SceneHeading {
                self.scene = at;
            }
            self.cue = match p.kind {
                Element::Character if !p.omitted => Some(at),
                Element::Parenthetical | Element::Dialogue => self.cue,
                _ => None,
            };
            self.speakers.push(self.cue);
            if p.omitted
                || !matches!(
                    p.kind,
                    Element::Action
                        | Element::Dialogue
                        | Element::Parenthetical
                        | Element::Shot
                        | Element::Transition
                        | Element::SceneHeading
                )
            {
                continue;
            }
            let source = p.text.as_str();
            for (offset, word) in source.unicode_word_indices() {
                if word.chars().take(4).count() == 4 && word.chars().all(char::is_alphabetic) {
                    self.words
                        .entry(word.to_lowercase())
                        .or_default()
                        .push(Hit {
                            paragraph: at,
                            offset,
                        });
                }
            }
            if matches!(p.kind, Element::Action | Element::Dialogue) {
                for (offset, sentence) in source.split_sentence_bound_indices() {
                    let sentence = sentence.trim_end();
                    if sentence.len() <= 320 && sentence.split_whitespace().nth(1).is_some() {
                        let trimmed = sentence.trim_start_matches(|ch: char| {
                            ch.is_whitespace() || matches!(ch, '“' | '"')
                        });
                        self.lines
                            .entry(completion_key(trimmed))
                            .or_default()
                            .push(Hit {
                                paragraph: at,
                                offset: offset + sentence.len() - trimmed.len(),
                            });
                    }
                }
            } else if matches!(
                p.kind,
                Element::Parenthetical | Element::Shot | Element::Transition
            ) {
                let fragment = completion_fragment(p.kind, source);
                self.lines
                    .entry(completion_key(fragment))
                    .or_default()
                    .push(Hit {
                        paragraph: at,
                        offset: source.find(fragment).unwrap_or(0),
                    });
            }
        }
    }

    pub fn indexed_len(&self) -> usize {
        self.speakers.len()
    }

    /// Prefer the same preceding words, scene, element and speaker. Count repeats
    /// within a tier, then use distance and spelling for stable ties.
    pub fn words(&self, doc: &Document, kind: Element, before: &str, prefix: &str) -> Vec<String> {
        let preceding: Vec<_> = previous_words(before).map(str::to_lowercase).collect();
        let overlap = |source: &str| {
            previous_words(source)
                .zip(&preceding)
                .take_while(|(a, b)| a.to_lowercase() == **b)
                .count()
        };
        let mut matches = Vec::new();
        // The in-progress paragraph can be newer than the document snapshot.
        // Only look behind the current word, so it cannot match itself.
        for (offset, token) in before.unicode_word_indices().rev() {
            let word = token.to_lowercase();
            if word.starts_with(prefix)
                && word.len() > prefix.len()
                && token.chars().all(char::is_alphabetic)
            {
                let score = (
                    overlap(&before[..offset]),
                    true,
                    true,
                    kind == Element::Dialogue,
                    1,
                    self.speakers.len(),
                    offset,
                );
                matches.push((Reverse(score), word));
            }
        }
        for (word, hits) in self
            .words
            .range(prefix.to_owned()..)
            .take_while(|(w, _)| w.starts_with(prefix))
        {
            let best = hits
                .iter()
                .map(|hit| {
                    let p = &doc.paragraphs[hit.paragraph];
                    let same_element = p.kind == kind;
                    let overlap = overlap(&p.text[..hit.offset]);
                    let same_voice = same_element
                        && kind == Element::Dialogue
                        && speaker_match(doc, self.cue, self.speakers[hit.paragraph]);
                    (
                        overlap,
                        hit.paragraph >= self.scene,
                        same_element,
                        same_voice,
                        hit.paragraph,
                    )
                })
                .max();
            if let Some((overlap, local, same, voice, last)) = best
                && (local || same || overlap > 0)
            {
                matches.push((
                    Reverse((overlap, local, same, voice, hits.len().min(8), last, 0)),
                    word.clone(),
                ));
            }
        }
        matches.sort_unstable();
        matches.into_iter().map(|(_, word)| word).collect()
    }

    pub fn sentences(&self, doc: &Document, kind: Element, text: &str) -> Vec<String> {
        let fragment = completion_fragment(kind, text);
        let prefix = completion_key(fragment);
        if prefix.chars().filter(|c| c.is_alphabetic()).take(3).count() < 3 {
            return Vec::new();
        }
        let mut matches = Vec::new();
        for (key, hits) in self
            .lines
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
        {
            if key == &prefix {
                continue;
            }
            let mut count = 0;
            let best = hits
                .iter()
                .filter(|hit| doc.paragraphs[hit.paragraph].kind == kind)
                .map(|hit| {
                    count += 1;
                    let voice = matches!(kind, Element::Dialogue | Element::Parenthetical)
                        && speaker_match(doc, self.cue, self.speakers[hit.paragraph]);
                    (
                        voice,
                        hit.paragraph >= self.scene,
                        hit.paragraph,
                        hit.offset,
                    )
                })
                .max();
            if let Some((voice, local, at, offset)) = best {
                matches.push((Reverse((voice, local, count, at)), key, offset));
            }
        }
        matches.sort_unstable();
        matches
            .into_iter()
            .filter_map(|(Reverse((_, _, _, at)), key, offset)| {
                let source = &doc.paragraphs[at].text[offset..];
                let original = if matches!(kind, Element::Action | Element::Dialogue) {
                    source.split_sentence_bounds().next()?.trim_end()
                } else {
                    source.trim_end_matches(')')
                };
                let compact = original.split_whitespace().collect::<Vec<_>>().join(" ");
                // Unicode case folding can change the number of characters.
                let suffix = if compact.chars().count() == key.chars().count() {
                    compact
                        .chars()
                        .skip(prefix.chars().count())
                        .collect::<String>()
                } else {
                    key.strip_prefix(&prefix)?.to_owned()
                };
                let mut result = if kind == Element::Parenthetical {
                    format!("{}{suffix})", text.trim_end_matches(')'))
                } else {
                    format!("{text}{suffix}")
                };
                if matches!(kind, Element::Transition | Element::Shot) {
                    result = result.to_uppercase();
                }
                (!suffix.is_empty()).then_some(result)
            })
            .take(12)
            .collect()
    }

    /// Reuse nearby props and locations when choosing between pattern endings.
    pub fn scene_terms(&self, doc: &Document, kind: Element, text: &str) -> HashMap<String, usize> {
        let end = self.speakers.len();
        let mut terms = HashMap::new();
        let mut add = |body: &str, weight| {
            for word in body
                .unicode_words()
                .filter(|w| w.chars().take(4).count() == 4)
            {
                *terms.entry(word.to_lowercase()).or_default() += weight;
            }
        };
        for (distance, p) in doc.paragraphs[self.scene..end]
            .iter()
            .rev()
            .take(32)
            .enumerate()
        {
            if !p.omitted
                && matches!(
                    p.kind,
                    Element::Action | Element::Dialogue | Element::Shot | Element::SceneHeading
                )
            {
                add(
                    &p.text,
                    (32 - distance) * if p.kind == kind { 2 } else { 1 },
                );
            }
        }
        let fragment = completion_fragment(kind, text);
        if matches!(kind, Element::Action | Element::Dialogue) {
            add(&text[..text.len() - fragment.len()], 80);
        }
        terms
    }
}
