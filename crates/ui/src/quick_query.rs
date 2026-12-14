use crate::{ScriptApp, dictionary};
use egui::{Color32, Frame, Label, Layout, RichText, Stroke};
use scrupulous_suggest::{LookupResult, WordNet};

const MAX_QUICK_QUERY_CARDS: usize = 64;
const MAX_QUICK_QUERY_CHOICES: usize = 24;

pub(crate) struct QuickQueryCard {
    id: u64,
    pub(crate) document: scrupulous_studio_doc::Id,
    pub(crate) paragraph: scrupulous_studio_doc::Id,
    command: String,
    answer: String,
    source: String,
}

impl ScriptApp {
    pub(crate) fn run_quick_query_command(
        &mut self,
        paragraph: scrupulous_studio_doc::Id,
        input: &str,
    ) -> bool {
        let Some((command, query)) = parse_command(input) else {
            return false;
        };
        let command_name = command.to_ascii_lowercase();
        if command_name == "clear" {
            self.quick_query_cards.clear();
            self.status = "Quick Query answers cleared".into();
            return true;
        }

        let (answer, source) = match command_name.as_str() {
            "help" | "?" => (
                "Type /quick <word> for a short definition. Use /synonyms <word>, /antonyms <word>, /name <person>, or /words <prefix> for other built-in sources. Enter /clear to remove all answers.".to_string(),
                "Commands".to_string(),
            ),
            "quick" | "define" => quick_definition(query),
            "synonyms" | "similar" => related_words(query, false),
            "antonyms" => related_words(query, true),
            "name" => name_profile(query),
            "words" => moby_words(query),
            _ => return false,
        };
        self.status = "Quick Query ready".into();
        let id = self.next_quick_query_id;
        self.next_quick_query_id = self.next_quick_query_id.wrapping_add(1);
        self.quick_query_cards.push(QuickQueryCard {
            id,
            document: self.active_document,
            paragraph,
            command: input.trim().chars().take(72).collect(),
            answer,
            source,
        });
        if self.quick_query_cards.len() > MAX_QUICK_QUERY_CARDS {
            self.quick_query_cards.remove(0);
        }
        true
    }

    pub(crate) fn render_quick_query_cards(
        &mut self,
        ui: &mut egui::Ui,
        paragraph: scrupulous_studio_doc::Id,
    ) {
        let mut close = Vec::new();
        let active_document = self.active_document;
        for card in self
            .quick_query_cards
            .iter()
            .filter(|card| card.document == active_document && card.paragraph == paragraph)
        {
            let gold = if ui.visuals().dark_mode {
                Color32::from_rgb(244, 199, 100)
            } else {
                Color32::from_rgb(139, 91, 0)
            };
            let fill = if ui.visuals().dark_mode {
                Color32::from_rgba_unmultiplied(244, 199, 100, 22)
            } else {
                Color32::from_rgba_unmultiplied(190, 137, 24, 18)
            };
            let response = Frame::group(ui.style())
                .fill(fill)
                .stroke(Stroke::new(1.0, gold.gamma_multiply(0.55)))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    let width = ui.available_width();
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Quick Query · {}", card.command))
                                .small()
                                .strong()
                                .color(gold),
                        );
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            let close_button =
                                ui.small_button("×").on_hover_text("Close this answer");
                            self.control_rects.insert(
                                format!("Quick Query Close {}", card.id),
                                close_button.rect,
                            );
                            if close_button.clicked() {
                                close.push(card.id);
                            }
                            if ui.small_button("Copy").clicked() {
                                ui.ctx().copy_text(card.answer.clone());
                            }
                        });
                    });
                    ui.add(Label::new(RichText::new(&card.answer).color(gold)).wrap());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&card.source).small().weak());
                    });
                });
            self.control_rects.insert(
                format!("Quick Query Card {}", card.id),
                response.response.rect,
            );
        }
        if !close.is_empty() {
            self.quick_query_cards
                .retain(|card| !close.contains(&card.id));
        }
    }
}

fn parse_command(input: &str) -> Option<(&str, &str)> {
    let input = input.trim();
    if input.contains('\n') {
        return None;
    }
    let body = input.strip_prefix('/')?;
    let command_end = body.find(char::is_whitespace).unwrap_or(body.len());
    let command = body.get(..command_end)?;
    if command.is_empty() {
        return None;
    }
    let query = body.get(command_end..).unwrap_or_default().trim();
    Some((command, query))
}

fn quick_definition(query: &str) -> (String, String) {
    if query.is_empty() {
        return (
            "Add a word or phrase after /quick. Enter /help for more commands.".into(),
            "Quick Query".into(),
        );
    }
    let Some(result) = WordNet::get().lookup(query) else {
        return no_match(query);
    };
    if let Some(sense) = result
        .senses
        .iter()
        .find(|sense| !sense.definition.trim().is_empty())
    {
        return (concise(&sense.definition, 360), "WordNet".into());
    }
    if let Some(definition) = result
        .wiktionary
        .as_ref()
        .and_then(|entry| entry.definitions.first())
    {
        return (concise(definition, 360), "Wiktionary".into());
    }
    if let Some(definition) = result
        .webster
        .as_ref()
        .and_then(|entry| entry.entries.first())
        .and_then(|entry| dictionary::webster_quick_definition(entry))
    {
        return (concise(definition, 360), "Webster’s 1913".into());
    }
    if let Some(profile) = result.name_info {
        return (
            format!(
                "{} is listed as a {} name. Cultural origins: {}.",
                profile.name,
                profile.gender.to_lowercase(),
                profile.cultures.join(", ")
            ),
            "Names".into(),
        );
    }
    no_match(query)
}

fn related_words(query: &str, antonyms: bool) -> (String, String) {
    if query.is_empty() {
        return (
            "Add a word after the command. Enter /help for more commands.".into(),
            "Quick Query".into(),
        );
    }
    let Some(result) = WordNet::get().lookup(query) else {
        return no_match(query);
    };
    let words = if antonyms {
        result.all_antonyms()
    } else {
        result.all_synonyms()
    };
    if words.is_empty() {
        return (
            format!(
                "No {} found for {}.",
                if antonyms { "antonyms" } else { "synonyms" },
                query
            ),
            sources(&result),
        );
    }
    (
        words
            .iter()
            .take(MAX_QUICK_QUERY_CHOICES)
            .cloned()
            .collect::<Vec<_>>()
            .join(" · "),
        sources(&result),
    )
}

fn name_profile(query: &str) -> (String, String) {
    if query.is_empty() {
        return (
            "Add a person’s name after /name. Enter /help for more commands.".into(),
            "Quick Query".into(),
        );
    }
    let Some(profile) = WordNet::get()
        .lookup(query)
        .and_then(|result| result.name_info)
    else {
        return (
            format!("No name profile found for {query}."),
            "Names".into(),
        );
    };
    let origins = if profile.cultures.is_empty() {
        "not listed".to_string()
    } else {
        profile.cultures.join(", ")
    };
    (
        format!(
            "{} · {} name · Cultural origins: {origins}",
            profile.name, profile.gender
        ),
        "Names".into(),
    )
}

fn moby_words(prefix: &str) -> (String, String) {
    if prefix.is_empty() {
        return (
            "Add a prefix after /words to see matching words.".into(),
            "Moby word list".into(),
        );
    }
    let words = scrupulous_suggest::dict::moby_suggest(prefix, MAX_QUICK_QUERY_CHOICES);
    if words.is_empty() {
        return no_match(prefix);
    }
    (words.join(" · "), "Moby word list".into())
}

fn no_match(query: &str) -> (String, String) {
    (
        format!("No matching entry found for {query}. Try /words with a shorter prefix."),
        "Built-in sources".into(),
    )
}

fn sources(result: &LookupResult) -> String {
    let mut values = Vec::new();
    if !result.senses.is_empty() {
        values.push("WordNet");
    }
    if result
        .wiktionary
        .as_ref()
        .is_some_and(|entry| !entry.definitions.is_empty() || !entry.synonyms.is_empty())
    {
        values.push("Wiktionary");
    }
    if result
        .webster
        .as_ref()
        .is_some_and(|entry| !entry.entries.is_empty())
    {
        values.push("Webster’s 1913");
    }
    if result.name_info.is_some() {
        values.push("Names");
    }
    if values.is_empty() {
        "Built-in sources".into()
    } else {
        values.join(" · ")
    }
}

fn concise(text: &str, max_chars: usize) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut sentences = 0;
    let mut boundary = None;
    for (index, character) in normalized.char_indices() {
        if matches!(character, '.' | '!' | '?')
            && normalized
                .get(index + character.len_utf8()..)
                .is_none_or(|tail| tail.starts_with(char::is_whitespace))
        {
            sentences += 1;
            if sentences == 2 {
                boundary = Some(index + character.len_utf8());
                break;
            }
        }
    }
    let text = boundary
        .and_then(|end| normalized.get(..end))
        .unwrap_or(&normalized)
        .trim();
    let mut output = text.chars().take(max_chars).collect::<String>();
    if text.chars().count() > max_chars {
        output.pop();
        output.push('…');
    }
    output
}
