mod explore;
mod facts;
mod reference;
mod sounds;
pub(crate) use facts::QuickQueryFacts;
pub use facts::QuickQueryProvider;

use crate::ScriptApp;
use scrupulous_studio_doc::{Id, Paragraph, emphasis};
use scrupulous_studio_engine::Command;
use scrupulous_suggest::{CharacterNameInfo, WordNet, dict, thesaurus};
use std::{collections::HashSet, ops::Range};

const MAX_CHOICES: usize = 30;
const MAX_TERM_CHARS: usize = 120;
const HELP: &str = "Start a line with / and press Return. /clear removes answers.
Overview · /all quiet · /compare drift · /sources
Explore · /explore quiet · /sources quiet · /evidence quiet · /relate quiet | silent · /concept 1 · /concepts quiet
Meanings · /define bank · /senses bank · /sense 2 bank · /verb drift · /examples drift · /forms swim
Word choice · /consensus quiet · /thesaurus quiet · /synonym quiet · /antonym sparse · /related raven · /hypernyms raven
Sounds · /sound night · /pronounce epitome · /syllables a quiet night · /rhyme design · /rhyme 2 design · /near-rhyme cat · /homophones lead · /alliterate knight
Discovery · /browse moon · /words moon · /spell beleive · /name Akala · /names Aka
Questions · /what rhymes with design? · /what is another word for quiet?";
const FACT_HELP: &str = "\nLocal facts · /fact Who invented the telephone? · /fact settings";
const SOURCES: &str = "Choose a source by putting a word after its command.
Inspect coverage with /sources quiet or /explore quiet. Compare two words with /relate quiet | silent.
Inspect source agreement with /evidence quiet. Browse Roget concepts with /concepts quiet or /concept 1.
WordNet · /wordnet drift for numbered senses, examples and word relations. Filter with /noun, /verb, /adjective or /adverb.
Wiktionary · /wiktionary swim for meanings, pronunciation, forms and related words.
Historical dictionaries · /webster1828 apple · /webster1913 apple
Historical thesauruses · /fallows quiet (1898) · /roget quiet (1911) · /ordway quiet (1913)
Sound · /sound night combines CMUdict and Wiktionary.
Word lists · /words moon (Moby) · /names Aka (character names) · /browse moon across sources
Use /all quiet for a summary or /compare quiet for definitions side by side.";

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
        let normalized = request.split_whitespace().collect::<Vec<_>>().join(" ");
        if model_available && normalized.eq_ignore_ascii_case("fact settings") {
            return Some(Self::Settings(line));
        }
        let (keyword, tail) = request
            .split_once(char::is_whitespace)
            .unwrap_or((request, ""));
        let question = tail.trim();
        let explicit = keyword.eq_ignore_ascii_case("fact");
        let (command, term) = parse(normalized.trim_end_matches(['?', '!', '.']).trim());
        let (mut answer, source) = if explicit {
            (
                "Enter /fact followed by a short factual question.".into(),
                None,
            )
        } else if normalized.chars().count() > MAX_TERM_CHARS {
            (
                "Try a word or a short phrase. Enter /help for examples.".into(),
                None,
            )
        } else {
            answer_command(command, term)
        };
        // Only unclassified questions and generic “what is …?” lookups
        // can fall through to the model. An explicit dictionary miss stays local.
        let implicit =
            model_ready && command == "lookup" && source.is_none() && looks_like_fact(&normalized);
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
        if model_available && command == "help" {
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
    let Some((first, _)) = request.split_once(char::is_whitespace) else {
        return false;
    };
    if request.starts_with("what if ") {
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
    // Mark each line separately so clearing and editing remain reliable.
    let lines = answer
        .lines()
        .map(|line| {
            line.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace("%%", "% %")
                .chars()
                .flat_map(|c| {
                    let escape = matches!(c, '\\' | '*' | '_' | '~' | '+');
                    escape.then_some('\\').into_iter().chain(std::iter::once(c))
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    let credit = source.map_or_else(String::new, |name| format!(" — {name}"));
    let last = lines.len().saturating_sub(1);
    lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let credit = if index == last { credit.as_str() } else { "" };
            format!("%%{line}{credit}%%")
        })
        .collect::<Vec<_>>()
        .join("\n")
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
                    if paragraph.id != id
                        && matches!(removals.as_slice(), [range] if *range == (0..text.len()))
                    {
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
    let mut block_start = None;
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
            let first = *block_start.get_or_insert(start);
            if end == text.len() {
                // With no following line break, remove the one before the
                // entire block, leaving any earlier blank lines untouched.
                let first = if line.ends_with('\n') {
                    first
                } else {
                    first.saturating_sub(1)
                };
                removals.push(first..end);
            }
        } else {
            if let Some(first) = block_start.take() {
                removals.push(first..start);
            }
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

fn parse(request: &str) -> (&'static str, &str) {
    let normalized = request.to_ascii_lowercase();
    if normalized.starts_with("what does ")
        && normalized.ends_with(" mean")
        && let Some(term) = request.get(10..request.len() - 5)
    {
        return ("define", term);
    }
    for (prefix, command) in [
        ("what rhymes with ", "rhyme"),
        ("rhymes with ", "rhyme"),
        ("what near-rhymes with ", "near-rhyme"),
        ("what slant-rhymes with ", "near-rhyme"),
        ("what sounds like ", "homophones"),
        ("what alliterates with ", "alliterate"),
        ("how many syllables in ", "syllables"),
        ("how many syllables are in ", "syllables"),
        ("number of syllables in ", "syllables"),
        ("what is another word for ", "synonym"),
        ("another word for ", "synonym"),
        ("what is a synonym for ", "synonym"),
        ("what are synonyms for ", "synonym"),
        ("synonyms for ", "synonym"),
        ("synonym for ", "synonym"),
        ("what is the opposite of ", "antonym"),
        ("opposite of ", "antonym"),
        ("what is an antonym for ", "antonym"),
        ("what are antonyms for ", "antonym"),
        ("antonyms for ", "antonym"),
        ("antonym for ", "antonym"),
        ("synonyms and antonyms for ", "thesaurus"),
        ("thesaurus for ", "thesaurus"),
        ("how do you pronounce ", "pronounce"),
        ("how to pronounce ", "pronounce"),
        ("how do you spell ", "spell"),
        ("words starting with ", "browse"),
        ("words beginning with ", "browse"),
        ("names starting with ", "names"),
        ("words related to ", "related"),
        ("examples of ", "example"),
        ("forms of ", "forms"),
        ("which sources cover ", "sources"),
        ("which dictionaries contain ", "sources"),
        ("where is the word ", "sources"),
        ("explore the word ", "explore"),
        ("what concepts include ", "concepts"),
        ("what is the meaning of ", "define"),
        ("what is the definition of ", "define"),
        ("definition of ", "define"),
        ("meaning of ", "define"),
        ("what is ", "lookup"),
        ("what are ", "lookup"),
    ] {
        if normalized.starts_with(prefix) {
            return (command, &request[prefix.len()..]);
        }
        if normalized == prefix.trim_end() {
            return (command, "");
        }
    }
    let (keyword, term) = request.split_once(' ').unwrap_or((request, ""));
    let command = match keyword.to_ascii_lowercase().as_str() {
        "" | "help" | "commands" => "help",
        "sources" => "sources",
        "explore" | "profile" => "explore",
        "evidence" => "evidence",
        "relate" | "connection" | "connections" => "relate",
        "concept" => "concept",
        "concepts" => "concepts",
        "all" | "overview" => "all",
        "compare" | "definitions" => "compare",
        "quick" | "define" | "definition" | "meaning" => "define",
        "sense" => "sense",
        "senses" | "meanings" | "wordnet" => "wordnet",
        "noun" => "noun",
        "verb" => "verb",
        "adj" | "adjective" => "adjective",
        "adv" | "adverb" => "adverb",
        "synonym" | "synonyms" | "similar" => "synonym",
        "antonym" | "antonyms" | "opposite" => "antonym",
        "thesaurus" => "thesaurus",
        "consensus" => "consensus",
        "sound" | "sounds" | "wordplay" => "sound",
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
        "related" => "related",
        "hypernym" | "hypernyms" | "categories" => "hypernyms",
        "name" | "origin" => "name",
        "names" => "names",
        "words" | "prefix" | "moby" => "words",
        "browse" => "browse",
        "spell" | "spelling" => "spell",
        "wiktionary" => "wiktionary",
        "webster" | "webster1913" | "webster-1913" => "webster",
        "webster1828" | "webster-1828" => "webster1828",
        "fallows" | "fallows1898" => "fallows",
        "ordway" | "ordway1913" => "ordway",
        "roget" | "roget1911" => "roget",
        "clear" => "clear",
        _ => return ("lookup", request),
    };
    (command, term)
}

fn answer_command(command: &str, term: &str) -> Answer {
    let term = term.trim_matches(['"', '\'', '“', '”', '‘', '’']).trim();
    match command {
        "help" => return (HELP.into(), None),
        "sources" if term.is_empty() => return (SOURCES.into(), None),
        "clear" => {
            return (
                "Enter /clear by itself to remove earlier answers.".into(),
                None,
            );
        }
        _ if term.is_empty() => {
            return (
                format!("Add a word or phrase after /{command}. Enter /help for examples."),
                None,
            );
        }
        _ => {}
    }
    let result = match command {
        "sources" | "explore" | "evidence" | "relate" | "concept" | "concepts" => {
            explore::answer(command, term)
        }
        "synonym" | "antonym" | "thesaurus" => WordNet::get()
            .lookup(term)
            .and_then(|result| thesaurus_answer(command, &result)),
        "name" => WordNet::get().lookup_name(term).map(name_answer),
        "names" => choices(WordNet::get().suggest_names(term, MAX_CHOICES), "Names"),
        "words" => choices(dict::moby_suggest(term, MAX_CHOICES), "Moby word list"),
        "browse" => reference::browse(term),
        "spell" => reference::spell(term),
        "sound" | "rhyme" | "near-rhyme" | "homophones" | "alliterate" | "syllables"
        | "pronounce" => sounds::answer(command, term),
        _ => reference::answer(command, term),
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
            "thesaurus" => "thesaurus entries",
            "consensus" => "relations shared by multiple sources",
            "example" => "examples",
            "forms" => "word forms",
            "related" => "related words",
            "hypernyms" => "categories",
            "pronounce" => "pronunciation",
            "name" => "name profile",
            "names" => "matching names",
            "spell" => "spelling suggestions",
            "noun" | "verb" | "adjective" | "adverb" => "senses for that part of speech",
            _ => "matching entry",
        };
        let hint =
            if matches!(command, "lookup" | "define") && term.chars().all(char::is_alphabetic) {
                format!("Try /spell {term} or /browse with the first few letters.")
            } else {
                "Enter /help for other ways to ask.".to_owned()
            };
        (format!("No {missing} found for “{term}”. {hint}"), None)
    })
}

fn thesaurus_answer(command: &str, result: &scrupulous_suggest::LookupResult) -> Option<Answer> {
    let thesaurus = thesaurus::Thesaurus::from_lookup(result, command != "antonym");
    let mut lines = Vec::new();
    let both: HashSet<_> = if command == "thesaurus" {
        let synonyms: HashSet<_> = thesaurus
            .synonyms
            .terms
            .iter()
            .map(|s| thesaurus::term_key(s))
            .collect();
        thesaurus
            .antonyms
            .terms
            .iter()
            .map(|s| thesaurus::term_key(s))
            .filter(|key| synonyms.contains(key))
            .collect()
    } else {
        HashSet::new()
    };
    if command != "antonym" {
        let terms: Vec<_> = thesaurus
            .synonyms
            .terms
            .iter()
            .filter(|s| !both.contains(&thesaurus::term_key(s)))
            .map(String::as_str)
            .collect();
        add_thesaurus_section(&mut lines, "Synonyms", &terms, &thesaurus.synonyms.sources);
    }
    if command != "synonym" {
        let terms: Vec<_> = thesaurus
            .antonyms
            .terms
            .iter()
            .filter(|s| !both.contains(&thesaurus::term_key(s)))
            .map(String::as_str)
            .collect();
        add_thesaurus_section(&mut lines, "Antonyms", &terms, &thesaurus.antonyms.sources);
    }
    if !both.is_empty() {
        let terms: Vec<_> = thesaurus
            .synonyms
            .terms
            .iter()
            .filter(|s| both.contains(&thesaurus::term_key(s)))
            .map(String::as_str)
            .collect();
        add_thesaurus_section(
            &mut lines,
            "Synonyms and antonyms in different senses",
            &terms,
            &[],
        );
    }
    if command != "antonym" {
        let terms: Vec<_> = thesaurus.related.terms.iter().map(String::as_str).collect();
        add_thesaurus_section(
            &mut lines,
            "Broader related terms",
            &terms,
            &thesaurus.related.sources,
        );
    }
    (!lines.is_empty()).then(|| (lines.join("\n"), Some("Thesaurus")))
}

fn add_thesaurus_section(lines: &mut Vec<String>, label: &str, terms: &[&str], sources: &[&str]) {
    if terms.is_empty() {
        return;
    }
    let credit = if sources.is_empty() {
        String::new()
    } else {
        format!(" · {}", sources.join(", "))
    };
    lines.push(format!("{label} ({}){credit}", terms.len()));
    lines.extend(terms.chunks(24).map(|chunk| chunk.join(" · ")));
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

#[cfg(test)]
mod tests;
