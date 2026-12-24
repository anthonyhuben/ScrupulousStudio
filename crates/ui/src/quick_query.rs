mod facts;
pub(crate) use facts::QuickQueryFacts;
pub use facts::QuickQueryProvider;

use crate::{ScriptApp, dictionary};
use scrupulous_studio_doc::{Id, Paragraph, emphasis};
use scrupulous_studio_engine::Command;
use scrupulous_suggest::{
    CharacterNameInfo, WordNet, cmudict, dict, fallows, ordway, webster, webster1828, wiktionary,
};
use std::{collections::HashSet, ops::Range};

const MAX_CHOICES: usize = 30;
const MAX_TERM_CHARS: usize = 120;
const HELP: &str = "Start a line with / and press Return. Try /define serendipity, /synonym quiet, /antonym sparse, /rhyme design, /near-rhyme cat, /homophones lead, /alliterate moon, /syllables beautiful, /pronounce epitome, /example drift, /forms swim, /related raven, /name Akala, or /words moon. Also try /what rhymes with design or /how many syllables in orange. Use /wordnet, /wiktionary, /webster, /webster1828, /fallows, /ordway, or /roget with a word to choose a dictionary. /clear removes earlier answers.";
const FACT_HELP: &str = " Try /fact Who invented the telephone? for a factual question, or /fact settings to manage the desktop model.";

pub(crate) enum QuickQueryMutation {
    Clear(Range<usize>),
    Settings(Range<usize>),
    Fact {
        line: Range<usize>,
        question: String,
    },
    Answer {
        line: Range<usize>,
        answer: String,
    },
}

impl QuickQueryMutation {
    pub(crate) fn prepare(
        text: &str,
        cursor: usize,
        model_available: bool,
        model_ready: bool,
    ) -> Option<Self> {
        let end = text
            .char_indices()
            .nth(cursor)
            .map_or(text.len(), |(i, _)| i);
        if end < text.len() && !text[end..].starts_with('\n') {
            return None;
        }
        let start = text[..end].rfind('\n').map_or(0, |newline| newline + 1);
        let request = request_body(&text[start..end])?;
        let line = start..end;
        if request.eq_ignore_ascii_case("clear") {
            return Some(Self::Clear(line));
        }
        if model_available && request.eq_ignore_ascii_case("fact settings") {
            return Some(Self::Settings(line));
        }
        let (keyword, tail) = request
            .split_once(char::is_whitespace)
            .unwrap_or((request, ""));
        let question = tail.trim();
        let explicit = keyword.eq_ignore_ascii_case("fact");
        let (mut answer, source) = if explicit {
            (
                "Enter /fact followed by a short factual question.".into(),
                None,
            )
        } else {
            answer(request)
        };
        let implicit = model_ready && source.is_none() && looks_like_fact(request);
        if explicit && !question.is_empty() || implicit {
            let question = if explicit { question } else { request };
            if question.chars().count() <= MAX_TERM_CHARS {
                return Some(Self::Fact {
                    line,
                    question: question.into(),
                });
            }
            answer = "Enter a factual question of 120 characters or fewer.".into();
        }
        if model_available && answer == HELP {
            answer.push_str(FACT_HELP);
        }
        Some(Self::Answer {
            line,
            answer: marked_answer(&answer, source),
        })
    }
}

fn looks_like_fact(request: &str) -> bool {
    let request = request.to_ascii_lowercase();
    let Some((first, rest)) = request.split_once(char::is_whitespace) else {
        return false;
    };
    if request.starts_with("what if ")
        || request.starts_with("what rhymes ")
        || request.starts_with("what sounds like ")
        || request.starts_with("what alliterates with ")
        || request.starts_with("what near-rhymes with ")
        || request.starts_with("what slant-rhymes with ")
        || request.starts_with("what is the meaning of ")
        || request.starts_with("how many syllables ")
        || (first == "what" && rest.trim_end_matches('?').ends_with(" mean"))
        || request.starts_with("how do you pronounce ")
        || request.starts_with("how to pronounce ")
    {
        return false;
    }
    matches!(first, "who" | "when" | "where" | "why" | "what" | "which")
        || [
            "how many ",
            "how much ",
            "how old ",
            "how far ",
            "how long ",
            "how does ",
            "how did ",
            "how is ",
            "how are ",
        ]
        .iter()
        .any(|prefix| request.starts_with(prefix))
        || request.ends_with('?') && matches!(first, "is" | "are" | "was" | "were" | "did")
}

fn marked_answer(answer: &str, source: Option<&str>) -> String {
    // Protect the enclosing answer markup and keep it on a single logical line.
    let answer = answer
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("%%", "% %");
    let answer = answer
        .chars()
        .flat_map(|c| {
            let escape = matches!(c, '\\' | '*' | '_' | '~' | '+');
            escape.then_some('\\').into_iter().chain(std::iter::once(c))
        })
        .collect::<String>();
    let credit = source.map_or_else(String::new, |name| format!(" — {name}"));
    format!("%%{answer}{credit}%%")
}

impl ScriptApp {
    pub(crate) fn apply_quick_query_mutation(
        &mut self,
        paragraph: &Paragraph,
        mutation: QuickQueryMutation,
    ) -> Option<(Id, usize)> {
        let id = paragraph.id;
        let (commands, status, focus) = match mutation {
            QuickQueryMutation::Fact { .. } => return None,
            QuickQueryMutation::Settings(line) => {
                self.quick_query_facts.settings_open = true;
                let mut text = paragraph.text.clone();
                let offset = text[..line.start].chars().count();
                text.replace_range(line, "");
                (
                    vec![Command::SetText { id, text }],
                    "Quick Query settings",
                    Some((id, offset)),
                )
            }
            QuickQueryMutation::Clear(line) => {
                self.quick_query_facts.cancel_answer();
                let mut cursor = 0;
                let mut commands = Vec::new();
                for paragraph in &self.session.document.paragraphs {
                    let mut removals = answer_removals(&paragraph.text);
                    if removals.is_empty() && paragraph.id != id {
                        continue;
                    }
                    let mut text = paragraph.text.clone();
                    if paragraph.id == id {
                        cursor = text[..line.start].chars().count();
                        for removal in &removals {
                            if removal.start >= line.start {
                                break;
                            }
                            cursor -= text[removal.start..removal.end.min(line.start)]
                                .chars()
                                .count();
                        }
                        removals.push(line.clone());
                    }
                    let removals = merge_ranges(removals);
                    if paragraph.id != id && removals.as_slice() == [0..text.len()] {
                        commands.push(Command::Delete { id: paragraph.id });
                        continue;
                    }
                    // Apply each deletion locally so retained prose keeps its character ranges.
                    for removal in removals.into_iter().rev() {
                        text.replace_range(removal, "");
                        commands.push(Command::SetText {
                            id: paragraph.id,
                            text: text.clone(),
                        });
                    }
                }
                (commands, "Quick Query answers cleared", Some((id, cursor)))
            }
            QuickQueryMutation::Answer { line, answer } => {
                let mut text = paragraph.text.clone();
                let last_line = line.end == text.len();
                let end = text[..line.start].chars().count() + answer.chars().count();
                text.replace_range(line, &answer);
                let mut commands = vec![Command::SetText { id, text }];
                let focus = if last_line {
                    commands.push(Command::Split { id, offset: end });
                    None
                } else {
                    Some((id, end + 1))
                };
                (commands, "Quick Query ready", focus)
            }
        };
        self.session.end_typing_group();
        if let Err(error) = self.session.execute_batch(commands) {
            self.error = Some(error.to_string());
            return None;
        }
        let (id, cursor) = focus.unwrap_or((self.session.selected, 0));
        self.status = status.into();
        Some((id, cursor))
    }

    pub(crate) fn finish_quick_query_focus(
        &mut self,
        ctx: &egui::Context,
        paragraph: Id,
        target: Id,
        offset: usize,
    ) {
        self.active_selection = None;
        self.completion_active = None;
        self.completion_rect = None;
        self.completion_source_rect = None;
        self.last_space_press = None;
        if target != paragraph {
            self.select(target);
        } else {
            self.session.select(target);
        }
        self.pending_cursor = Some((target, offset));
        let editor_id = egui::Id::unique(("paragraph", target));
        ctx.memory_mut(|memory| {
            memory.request_focus(editor_id);
            memory.move_focus(egui::FocusDirection::None);
        });
        ctx.request_repaint();
    }
}

/// Identify slash lines without taking over URL-like text or absolute paths.
fn request_body(line: &str) -> Option<&str> {
    let body = line.trim().strip_prefix('/')?.trim_start();
    let first = body.split_whitespace().next().unwrap_or_default();
    (!first.contains('/')).then_some(body)
}

pub(crate) fn editing_request(text: &str, cursor: usize) -> bool {
    let offset = text
        .char_indices()
        .nth(cursor)
        .map_or(text.len(), |(i, _)| i);
    let start = text[..offset].rfind('\n').map_or(0, |newline| newline + 1);
    let end = text[offset..]
        .find('\n')
        .map_or(text.len(), |newline| offset + newline);
    request_body(&text[start..end]).is_some()
}

pub(crate) fn request_spans(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    text.split_inclusive('\n')
        .filter_map(|line| {
            let offset = start;
            start += line.len();
            request_body(line).map(|_| {
                let slash = line.len() - line.trim_start().len();
                offset + slash..offset + line.trim_end_matches('\n').len()
            })
        })
        .collect()
}

fn answer_removals(text: &str) -> Vec<Range<usize>> {
    if !text.contains("%%") {
        return Vec::new();
    }
    let mut removals = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let pairs = emphasis::pairs(line)
            .into_iter()
            .filter(|pair| pair.marker(line) == "%%")
            .map(|pair| pair.open.start..pair.close.end)
            .collect();
        let ranges = merge_ranges(pairs);
        let mut cursor = 0;
        if !ranges.is_empty()
            && ranges.iter().all(|range| {
                let blank = line[cursor..range.start].trim().is_empty();
                cursor = range.end;
                blank
            })
            && line[cursor..].trim().is_empty()
        {
            let start = if end == text.len() && !line.ends_with('\n') {
                start.saturating_sub(1)
            } else {
                start
            };
            removals.push(start..end);
        } else {
            removals.extend(
                ranges
                    .into_iter()
                    .map(|range| start + range.start..start + range.end),
            );
        }
        start = end;
    }
    merge_ranges(removals)
}

fn merge_ranges(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_unstable_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        if let Some(previous) = merged.last_mut()
            && range.start <= previous.end
        {
            previous.end = previous.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

type Answer = (String, Option<&'static str>);

fn answer(request: &str) -> Answer {
    let request = request.trim_end_matches(['?', '!', '.']).trim();
    if request.is_empty() || matches!(request.to_ascii_lowercase().as_str(), "help" | "commands") {
        return (HELP.into(), None);
    }

    let normalized = request.to_lowercase();
    if request.chars().count() > MAX_TERM_CHARS {
        return (
            "Try a word or a short phrase. Enter /help for examples.".into(),
            None,
        );
    }

    for (prefix, command) in [
        ("what rhymes with ", "rhyme"),
        ("what near-rhymes with ", "near-rhyme"),
        ("what slant-rhymes with ", "near-rhyme"),
        ("what sounds like ", "homophones"),
        ("what alliterates with ", "alliterate"),
        ("how many syllables in ", "syllables"),
        ("number of syllables in ", "syllables"),
        ("another word for ", "synonym"),
        ("opposite of ", "antonym"),
        ("how do you pronounce ", "pronounce"),
        ("how to pronounce ", "pronounce"),
        ("what is the meaning of ", "define"),
        ("definition of ", "define"),
        ("meaning of ", "define"),
        ("what is ", "define"),
        ("what are ", "define"),
    ] {
        if normalized.starts_with(prefix) {
            return answer_command(command, &request[prefix.len()..]);
        }
    }
    if normalized.starts_with("what does ")
        && normalized.ends_with(" mean")
        && let Some(term) = request.get(10..request.len() - 5)
    {
        return answer_command("define", term);
    }

    let end = request.find(char::is_whitespace).unwrap_or(request.len());
    let (keyword, term) = request.split_at(end);
    let command = match keyword.to_ascii_lowercase().as_str() {
        "quick" | "define" | "definition" => "define",
        "synonym" | "synonyms" | "similar" => "synonym",
        "antonym" | "antonyms" | "opposite" => "antonym",
        "rhyme" | "rhymes" => "rhyme",
        "near-rhyme" | "near-rhymes" | "nearrhyme" | "nearrhymes" | "slant-rhyme" | "slant" => {
            "near-rhyme"
        }
        "homophone" | "homophones" | "soundalike" | "soundalikes" => "homophones",
        "alliterate" | "alliteration" => "alliterate",
        "syllable" | "syllables" => "syllables",
        "pronounce" | "pronunciation" | "ipa" => "pronounce",
        "example" | "examples" | "usage" => "example",
        "forms" | "inflections" => "forms",
        "related" | "hypernyms" => "related",
        "name" | "origin" => "name",
        "words" | "prefix" => "words",
        "wordnet" => "wordnet",
        "wiktionary" => "wiktionary",
        "webster" => "webster",
        "webster1828" | "webster-1828" => "webster1828",
        "fallows" => "fallows",
        "ordway" => "ordway",
        "roget" => "roget",
        "clear" => {
            return (
                "Enter /clear by itself to remove earlier answers.".into(),
                None,
            );
        }
        _ => return answer_command("define", request),
    };
    answer_command(command, term.trim())
}

fn answer_command(command: &str, term: &str) -> Answer {
    let term = term.trim_matches(['"', '\'', '“', '”', '‘', '’']).trim();
    if term.is_empty() {
        return (
            format!("Add a word or phrase after /{command}. Enter /help for examples."),
            None,
        );
    }

    let definition = |text: &str, source| (concise(text, 320), Some(source));
    let result = match command {
        "name" => WordNet::get().lookup_name(term).map(name_answer),
        "words" => choices(dict::moby_suggest(term, MAX_CHOICES), "Moby word list"),
        "rhyme" => {
            let (words, source) = cmudict::rhymes(term, MAX_CHOICES);
            choices(words, source)
        }
        "near-rhyme" => choices(cmudict::near_rhymes(term, MAX_CHOICES), "CMUdict"),
        "homophones" => choices(cmudict::homophones(term, MAX_CHOICES), "CMUdict"),
        "alliterate" => choices(cmudict::alliterative(term, MAX_CHOICES), "CMUdict"),
        "syllables" => cmudict::syllable_counts(term).and_then(|counts| {
            let minimum = *counts.first()?;
            let maximum = counts.last().copied().unwrap_or(minimum);
            let answer = if minimum == maximum {
                format!("{term} · {minimum} {}", syllable_word(minimum))
            } else {
                format!("{term} · {minimum}–{maximum} syllables (varies by pronunciation)")
            };
            Some((answer, Some("CMUdict")))
        }),
        "wiktionary" | "pronounce" | "forms" => {
            wiktionary::lookup(term).and_then(|entry| match command {
                "pronounce" => entry
                    .pronunciation
                    .map(|ipa| (format!("{} · {ipa}", entry.word), Some("Wiktionary"))),
                "forms" => choices(entry.forms, "Wiktionary"),
                _ => entry
                    .definitions
                    .first()
                    .map(|text| definition(text, "Wiktionary")),
            })
        }
        "fallows" | "ordway" => (|| {
            let (synonyms, antonyms, refs, source) = if command == "fallows" {
                let entry = fallows::lookup(term)?;
                (
                    entry.synonyms(),
                    entry.antonyms(),
                    entry
                        .senses
                        .into_iter()
                        .flat_map(|sense| sense.references)
                        .collect::<Vec<_>>(),
                    "Samuel Fallows (1898)",
                )
            } else {
                let entry = ordway::lookup(term)?;
                (
                    entry.synonyms(),
                    entry.antonyms(),
                    entry
                        .senses
                        .into_iter()
                        .flat_map(|sense| sense.references)
                        .collect::<Vec<_>>(),
                    "Edith B. Ordway (1913)",
                )
            };
            let mut lines = Vec::new();
            if !synonyms.is_empty() {
                lines.push(format!(
                    "Synonyms · {}",
                    synonyms
                        .iter()
                        .take(10)
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if !antonyms.is_empty() {
                lines.push(format!(
                    "Antonyms · {}",
                    antonyms
                        .iter()
                        .take(10)
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if lines.is_empty() {
                if !refs.is_empty() {
                    lines.push(format!(
                        "See · {}",
                        refs.iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
            (!lines.is_empty()).then(|| (lines.join(" · "), Some(source)))
        })(),
        "roget" => {
            let concepts = scrupulous_suggest::roget::lookup(term, 3);
            let lines: Vec<_> = concepts
                .iter()
                .map(|concept| {
                    format!(
                        "{}. {} · {}",
                        concept.number,
                        concept.title,
                        concept.related_terms(term, 8).join(", ")
                    )
                })
                .collect();
            (!lines.is_empty()).then(|| (lines.join("\n"), Some("Roget’s Thesaurus (1911)")))
        }
        "webster1828" => webster1828::lookup(term).and_then(|entry| {
            entry
                .entries
                .first()
                .map(|text| definition(text, "Webster’s 1828"))
        }),
        "webster" => webster::lookup(term).and_then(|entry| {
            entry
                .entries
                .iter()
                .find_map(|entry| dictionary::webster_quick_definition(entry))
                .map(|text| definition(text, "Webster’s 1913"))
        }),
        _ => WordNet::get()
            .lookup(term)
            .and_then(|result| match command {
                "synonym" | "antonym" => {
                    let mut seen =
                        HashSet::from([result.query.to_lowercase(), result.lemma.to_lowercase()]);
                    let wordnet = result
                        .senses
                        .iter()
                        .flat_map(|sense| {
                            if command == "synonym" {
                                sense.words.iter().chain(&sense.similar)
                            } else {
                                sense.antonyms.iter().chain(&[])
                            }
                        })
                        .filter(|word| seen.insert(word.to_lowercase()))
                        .take(MAX_CHOICES)
                        .collect::<Vec<_>>();
                    let wiki = result
                        .wiktionary
                        .iter()
                        .flat_map(|entry| {
                            if command == "synonym" {
                                &entry.synonyms
                            } else {
                                &entry.antonyms
                            }
                        })
                        .filter(|word| seen.insert(word.to_lowercase()))
                        .take(MAX_CHOICES - wordnet.len())
                        .collect::<Vec<_>>();
                    let fallows = result
                        .fallows
                        .as_ref()
                        .map_or_else(Vec::new, |entry| {
                            if command == "synonym" {
                                entry.synonyms()
                            } else {
                                entry.antonyms()
                            }
                        })
                        .into_iter()
                        .filter(|word| seen.insert(word.to_lowercase()))
                        .take(MAX_CHOICES - wordnet.len() - wiki.len())
                        .collect::<Vec<_>>();
                    let ordway = result
                        .ordway
                        .as_ref()
                        .map_or_else(Vec::new, |entry| {
                            if command == "synonym" {
                                entry.synonyms()
                            } else {
                                entry.antonyms()
                            }
                        })
                        .into_iter()
                        .filter(|word| seen.insert(word.to_lowercase()))
                        .take(MAX_CHOICES - wordnet.len() - wiki.len() - fallows.len())
                        .collect::<Vec<_>>();
                    let source = if !ordway.is_empty() {
                        match (wordnet.is_empty(), wiki.is_empty(), fallows.is_empty()) {
                            (false, false, false) => "WordNet · Wiktionary · Fallows · Ordway",
                            (false, false, true) => "WordNet · Wiktionary · Ordway",
                            (false, true, false) => "WordNet · Fallows · Ordway",
                            (true, false, false) => "Wiktionary · Fallows · Ordway",
                            (false, true, true) => "WordNet · Ordway",
                            (true, false, true) => "Wiktionary · Ordway",
                            (true, true, false) => "Fallows · Ordway",
                            _ => "Ordway",
                        }
                    } else {
                        match (wordnet.is_empty(), wiki.is_empty(), fallows.is_empty()) {
                            (false, false, false) => "WordNet · Wiktionary · Fallows",
                            (false, false, true) => "WordNet · Wiktionary",
                            (false, true, false) => "WordNet · Fallows",
                            (true, false, false) => "Wiktionary · Fallows",
                            (true, true, false) => "Fallows",
                            (true, false, true) => "Wiktionary",
                            _ => "WordNet",
                        }
                    };
                    choices(
                        wordnet
                            .into_iter()
                            .chain(wiki)
                            .chain(fallows.iter())
                            .chain(ordway.iter()),
                        source,
                    )
                }
                "related" => choices(
                    result.senses.iter().flat_map(|sense| &sense.hypernyms),
                    "WordNet",
                ),
                "example" => result
                    .senses
                    .iter()
                    .flat_map(|sense| &sense.examples)
                    .find(|example| !example.trim().is_empty())
                    .map(|text| definition(text, "WordNet")),
                _ => {
                    let sense = result
                        .senses
                        .iter()
                        .find(|sense| !sense.definition.trim().is_empty());
                    if let Some(sense) = sense {
                        return Some((
                            format!(
                                "{} · {}",
                                sense.pos.as_str(),
                                concise(&sense.definition, 320)
                            ),
                            Some("WordNet"),
                        ));
                    }
                    if command == "wordnet" {
                        return None;
                    }
                    if let Some(text) = result
                        .wiktionary
                        .as_ref()
                        .and_then(|entry| entry.definitions.first())
                    {
                        return Some(definition(text, "Wiktionary"));
                    }
                    if let Some(text) = result.webster.as_ref().and_then(|entry| {
                        entry
                            .entries
                            .iter()
                            .find_map(|entry| dictionary::webster_quick_definition(entry))
                    }) {
                        return Some(definition(text, "Webster’s 1913"));
                    }
                    if let Some(text) = result
                        .webster1828
                        .as_ref()
                        .and_then(|entry| entry.entries.first())
                    {
                        return Some(definition(text, "Webster’s 1828"));
                    }
                    result.name_info.map(name_answer)
                }
            }),
    };
    result.unwrap_or_else(|| {
        let missing = match command {
            "rhyme" => "rhymes",
            "near-rhyme" => "near-rhymes",
            "homophones" => "homophones",
            "alliterate" => "alliterative words",
            "syllables" => "syllable count",
            "synonym" => "synonyms",
            "antonym" => "antonyms",
            "example" => "examples",
            "forms" => "word forms",
            "related" => "related words",
            "pronounce" => "pronunciation",
            "name" => "name profile",
            _ => "matching entry",
        };
        (
            format!("No {missing} found for “{term}”. Enter /help for other ways to ask."),
            None,
        )
    })
}

fn syllable_word(count: u8) -> &'static str {
    if count == 1 { "syllable" } else { "syllables" }
}

fn name_answer(profile: CharacterNameInfo) -> Answer {
    let title = format!("{} · {} name", profile.name, profile.gender);
    let answer = if profile.cultures.is_empty() {
        title
    } else {
        format!("{title} · {}", profile.cultures.join(", "))
    };
    (concise(&answer, 320), Some("Names"))
}

fn choices(
    words: impl IntoIterator<Item = impl AsRef<str>>,
    source: &'static str,
) -> Option<Answer> {
    let mut seen = HashSet::new();
    let mut used = 0;
    let words = words
        .into_iter()
        .filter_map(|word| {
            let word = word.as_ref().trim();
            (!word.is_empty() && seen.insert(word.to_lowercase())).then(|| word.to_owned())
        })
        .take(MAX_CHOICES)
        .take_while(|word| {
            used += word.chars().count() + 3;
            used <= 600
        })
        .collect::<Vec<_>>();
    (!words.is_empty()).then(|| (words.join(" · "), Some(source)))
}

fn concise(text: &str, max_chars: usize) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = normalized
        .char_indices()
        .filter(|&(i, character)| {
            matches!(character, '.' | '!' | '?')
                && normalized[i + 1..].starts_with(char::is_whitespace)
        })
        .nth(1)
        .map_or(normalized.len(), |(i, _)| i + 1);
    let mut chars = normalized[..end].chars();
    let mut output: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        output.pop();
        output.push('…');
    }
    output
}
