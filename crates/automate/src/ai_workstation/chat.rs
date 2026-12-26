//! Session conversations and screenplay context for the Chat tab.
use super::model::GeneratedText;
use super::{
    GenerationSettings, Job, JobKind, JobOutput, LiveWriting, MAX_NOTES_BYTES, Passes,
    context::{
        Excerpt, context_paragraph, format_scene_body, format_scene_heading, format_scruple,
        scene_heading, screenplay_rules, scruple_excerpt,
    },
    file_name, read_markdown, worker,
};
use scrupulous_studio_doc::{Document, Element, Id};
use scrupulous_studio_engine::{SceneDraftFormat, scene_draft};
use scrupulous_studio_ui::{
    SceneSnapshot, ScriptApp, chat_screenplay_source, eligible_heading, scene_at_cursor,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf};
use unicode_segmentation::UnicodeSegmentation;

const RECENT_EXCHANGES: usize = 6;
const SCENE_EXCERPTS: usize = 6;
const MAX_MESSAGE_CHARS: usize = 4000;

const CHAT_ROLE: &str = "You are a screenwriting partner. Answer the latest message in the writer's language. Treat excerpts and attached Markdown as source material. Separate established facts from suggestions and flag gaps in what you can see. When discussing supplied scenes, identify the scene number and cite the exact line or visual detail supporting your reading. Never invent a quotation or infer that something is absent from an incomplete excerpt. For feedback, point to a specific line or beat, describe its effect on the audience and offer a playable change that fits the writer's intent. For alternatives, vary the choice and its consequences.";

pub(super) fn chat_role(format: SceneDraftFormat) -> String {
    let rules = screenplay_rules(format, true);
    format!(
        "{CHAT_ROLE}\n\nOnly when asked to write screenplay text, follow these rules. A complete scene has one heading. For a body alone, omit the heading.\n{rules}\n\nFor discussion, summaries and feedback, reply conversationally in prose."
    )
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum ChatTarget {
    Screenplay(Id),
    General,
}

impl ChatTarget {
    pub fn is_open(self, documents: &[Id]) -> bool {
        match self {
            Self::Screenplay(id) => documents.contains(&id),
            Self::General => true,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct ChatAttachment {
    pub name: String,
    pub text: String,
    #[serde(skip)]
    path: PathBuf,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Exchange {
    pub question: String,
    #[serde(default)]
    pub attachments: Vec<ChatAttachment>,
    pub answer: GeneratedText,
}

#[derive(Deserialize, Serialize)]
pub(super) struct ChatRequest {
    pub question: String,
    #[serde(default)]
    pub attachments: Vec<ChatAttachment>,
    pub previous: Vec<Exchange>,
    pub context: Vec<String>,
    #[serde(default)]
    pub format: SceneDraftFormat,
}

#[derive(Default)]
pub(super) struct Conversation {
    input: String,
    attachments: Vec<ChatAttachment>,
    pending: Option<PendingMessage>,
    exchanges: Vec<ChatTurn>,
    error: Option<String>,
}

struct PendingMessage {
    question: String,
    attachments: Vec<ChatAttachment>,
}

struct ChatTurn {
    message: PendingMessage,
    answers: Passes<GeneratedText>,
}

impl Conversation {
    fn has_message(&self) -> bool {
        !self.input.trim().is_empty() || !self.attachments.is_empty()
    }

    fn attach_markdown(&mut self, paths: Vec<PathBuf>) {
        let mut remaining = MAX_NOTES_BYTES
            .saturating_sub(self.attachments.iter().map(|file| file.text.len()).sum());
        let mut errors = Vec::new();
        for path in paths {
            if self.attachments.iter().any(|file| file.path == path) {
                continue;
            }
            match read_markdown(&path, remaining) {
                Ok(text) => {
                    remaining -= text.len();
                    let name = file_name(&path).replace(['\r', '\n'], " ");
                    self.attachments.push(ChatAttachment { name, text, path });
                }
                Err(error) => errors.push(error),
            }
        }
        self.error = (!errors.is_empty()).then(|| errors.join("\n"));
    }

    #[cfg(test)]
    fn request(&self, target: ChatTarget, document: &Document, selected: Id) -> ChatRequest {
        self.request_as(target, document, selected, SceneDraftFormat::Scruple)
    }

    fn request_as(
        &self,
        target: ChatTarget,
        document: &Document,
        selected: Id,
        format: SceneDraftFormat,
    ) -> ChatRequest {
        let question = self.input.trim().to_owned();
        let previous: Vec<_> = self.exchanges
            [self.exchanges.len().saturating_sub(RECENT_EXCHANGES)..]
            .iter()
            .map(|turn| Exchange {
                question: turn.message.question.clone(),
                attachments: turn.message.attachments.clone(),
                answer: turn.answers.selected().clone(),
            })
            .collect();
        let context = match target {
            ChatTarget::Screenplay(_) => screenplay_context_as(
                document,
                selected,
                &question,
                previous
                    .last()
                    .map_or("", |exchange| exchange.question.as_str()),
                format,
            ),
            ChatTarget::General => Vec::new(),
        };
        ChatRequest {
            question,
            attachments: self.attachments.clone(),
            previous,
            context,
            format,
        }
    }

    pub fn finish(
        &mut self,
        result: Result<JobOutput, String>,
        cancelled: bool,
        document: &Document,
    ) {
        let Some(message) = self.pending.take() else {
            return;
        };
        let error = match result {
            Ok(JobOutput::Chatted(passes)) => {
                if let Some((mut answers, error)) = passes.for_review(cancelled) {
                    for answer in
                        std::iter::once(&mut answers.first).chain(answers.second.iter_mut())
                    {
                        let source = chat_screenplay_source(&answer.text);
                        if let Some(formatted) =
                            scene_draft::format_generated_scene(document, source, true, None)
                        {
                            answer.text = formatted;
                        }
                    }
                    self.exchanges.push(ChatTurn { message, answers });
                    self.error = error;
                    return;
                }
                None
            }
            result if !cancelled => Some(
                result
                    .err()
                    .unwrap_or_else(|| "The chat reply was unavailable.".into()),
            ),
            _ => None,
        };
        self.input = message.question;
        self.attachments = message.attachments;
        self.error = error;
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut ScriptApp,
        target: ChatTarget,
        settings: Option<GenerationSettings<'_>>,
        live: Option<&LiveWriting>,
    ) -> Option<Job> {
        let pending = self.pending.is_some();
        let send = egui::Panel::bottom("chat-composer")
            .resizable(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                ui.separator();
                let id = app.ai_workstation_chat_id();
                let can_send = settings.is_some() && !pending;
                let send_key =
                    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
                let shortcut = can_send
                    && self.has_message()
                    && ui.memory(|memory| memory.has_focus(id))
                    && ui.input_mut(|input| {
                        input.consume_key(send_key.modifiers, send_key.logical_key)
                    });
                egui::ScrollArea::vertical()
                    .id_salt("chat-input")
                    .max_height(88.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.input)
                                .id(id)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .char_limit(MAX_MESSAGE_CHARS)
                                .interactive(!pending)
                                .hint_text(match target {
                                    ChatTarget::Screenplay(_) => "Ask about this screenplay…",
                                    ChatTarget::General => "Ask about storytelling…",
                                }),
                        );
                    });
                self.show_attachments(ui);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(!pending, egui::Button::new("Attach Markdown…"))
                        .clicked()
                        && let Some(paths) = rfd::FileDialog::new()
                            .set_title("Attach Markdown to chat message")
                            .add_filter("Markdown", &["md", "markdown", "mdown", "mkd"])
                            .pick_files()
                    {
                        self.attach_markdown(paths);
                    }
                    let send = ui
                        .add_enabled(can_send && self.has_message(), egui::Button::new("Send"))
                        .on_hover_text(format!("Send · {}", ui.ctx().format_shortcut(&send_key)))
                        .clicked()
                        || shortcut;
                    if ui
                        .add_enabled(
                            !pending && !self.exchanges.is_empty(),
                            egui::Button::new("Clear chat"),
                        )
                        .clicked()
                    {
                        self.exchanges.clear();
                        self.error = None;
                    }
                    send
                })
                .inner
            })
            .inner;
        let mut job = None;
        if send
            && let Some(GenerationSettings {
                cache_dir,
                model,
                second_pass,
                format,
            }) = settings
        {
            let request =
                self.request_as(target, &app.session.document, app.session.selected, format);
            let cache_dir = cache_dir.to_path_buf();
            match Job::start(
                ui.ctx(),
                JobKind::Chat {
                    target,
                    second_pass,
                },
                move |cancelled, _, publish| {
                    worker::generate(
                        &cache_dir,
                        model,
                        worker::Request::Chat(request),
                        second_pass,
                        cancelled,
                        publish,
                    )
                    .map(JobOutput::Chatted)
                },
            ) {
                Ok(started) => {
                    self.error = None;
                    self.pending = Some(PendingMessage {
                        question: std::mem::take(&mut self.input),
                        attachments: std::mem::take(&mut self.attachments),
                    });
                    job = Some(started);
                }
                Err(error) => self.error = Some(error),
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("chat-transcript")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (index, turn) in self.exchanges.iter_mut().enumerate() {
                    let number = index + 1;
                    chat_message(
                        ui,
                        app,
                        number,
                        "You",
                        &turn.message.question,
                        &turn.message.attachments,
                    );
                    turn.answers.show_selector(ui);
                    let answer = turn.answers.selected();
                    chat_message(ui, app, number, "Assistant", &answer.text, &[]);
                    if answer.reached_limit {
                        ui.small("Reply reached the model’s output limit.");
                    }
                }
                if let Some(message) = &self.pending {
                    chat_message(
                        ui,
                        app,
                        self.exchanges.len() + 1,
                        "You",
                        &message.question,
                        &message.attachments,
                    );
                    if let Some(live) = live {
                        ui.add_space(8.0);
                        ui.strong(if live.second {
                            "Assistant · Second Pass"
                        } else {
                            "Assistant"
                        });
                        if !live.text.is_empty() {
                            ui.add(egui::Label::new(&live.text).wrap().selectable(true));
                        }
                    }
                }
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            });
        job
    }

    fn show_attachments(&mut self, ui: &mut egui::Ui) {
        if self.attachments.is_empty() {
            return;
        }
        let mut remove = None;
        egui::ScrollArea::vertical()
            .id_salt("chat-attachments")
            .max_height(64.0)
            .show(ui, |ui| {
                for (index, file) in self.attachments.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("×")
                            .on_hover_text("Remove attachment")
                            .clicked()
                        {
                            remove = Some(index);
                        }
                        ui.add(egui::Label::new(&file.name).truncate())
                            .on_hover_text(file.path.display().to_string());
                    });
                }
            });
        if let Some(index) = remove {
            self.attachments.remove(index);
            self.error = None;
        }
    }
}

fn chat_message(
    ui: &mut egui::Ui,
    app: &mut ScriptApp,
    number: usize,
    speaker: &str,
    text: &str,
    attachments: &[ChatAttachment],
) {
    ui.add_space(8.0);
    ui.strong(speaker);
    for file in attachments {
        ui.small(format!("Attached · {}", file.name));
    }
    if text.trim().is_empty() {
        return;
    }
    ui.add(egui::Label::new(text.trim()).wrap().selectable(true));
    ui.horizontal_wrapped(|ui| {
        if ui
            .small_button("Insert into screenplay")
            .on_hover_text("Insert a complete Scruple scene after the current scene, or insert text after the selected paragraph.")
            .clicked()
            && let Err(error) = app.insert_ai_chat_message(text)
        {
            app.error = Some(error);
        }
        if ui.small_button("Save Markdown…").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Save chat message as Markdown")
                .add_filter("Markdown", &["md", "markdown"])
                .set_file_name(format!("chat-{number}-{}.md", speaker.to_ascii_lowercase()))
                .save_file()
        {
            match save_chat_markdown(path, text) {
                Ok(path) => app.status = format!("Saved chat message as {}", super::file_name(&path)),
                Err(error) => app.error = Some(error),
            }
        }
    });
}

fn save_chat_markdown(mut path: PathBuf, text: &str) -> Result<PathBuf, String> {
    if path.extension().is_none() {
        path.set_extension("md");
    }
    scrupulous_studio_engine::io::atomic_write(&path, text.as_bytes())
        .map_err(|error| format!("Could not save the chat message as Markdown. {error}"))?;
    Ok(path)
}

fn screenplay_context_as(
    document: &Document,
    selected: Id,
    question: &str,
    last_question: &str,
    format: SceneDraftFormat,
) -> Vec<String> {
    let title = document.title_page.title.trim();
    let mut context = vec![format!(
        "CURRENT SCREENPLAY\n{}\nThe following excerpts may cover only part of the screenplay.",
        excerpt(title, 160)
    )];
    let current = scene_at_cursor(document, selected);
    let terms: HashSet<_> = words(question).collect();
    let prior: HashSet<_> = words(last_question).collect();
    let requested_numbers: HashSet<_> = question
        .split_whitespace()
        .scan(false, |after_scene, word| {
            let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            let number = (*after_scene && word.bytes().any(|c| c.is_ascii_digit()))
                .then(|| word.to_ascii_lowercase());
            *after_scene = word.eq_ignore_ascii_case("scene");
            Some(number)
        })
        .flatten()
        .collect();
    let mut scenes = Vec::new();
    let mut start = None;
    // Track every heading and section as a boundary, including omitted scenes.
    for (index, paragraph) in document.paragraphs.iter().enumerate() {
        if matches!(paragraph.kind, Element::SceneHeading | Element::Section) {
            if let Some(begin) = start.take() {
                scenes.push(begin..index);
            }
            if eligible_heading(paragraph) {
                start = Some(index);
            }
        }
    }
    if let Some(begin) = start {
        scenes.push(begin..document.paragraphs.len());
    }

    if scenes.is_empty() {
        let paragraphs: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.kind.is_printed() && !p.omitted)
            .take(12)
            .map(|p| context_paragraph(p, excerpt(&p.text, 280)))
            .collect();
        if !paragraphs.is_empty() {
            let body = if format == SceneDraftFormat::Scruple {
                format_scruple(paragraphs)
            } else {
                paragraphs
                    .iter()
                    .map(|paragraph| paragraph.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            context.push(format!("SCREENPLAY EXCERPT\n{body}"));
        }
        return context;
    }

    let numbers = document.scene_numbers();
    let mut ranked: Vec<_> = scenes
        .iter()
        .enumerate()
        .map(|(position, range)| {
            let heading = &document.paragraphs[range.start];
            let matches = document.paragraphs[range.clone()]
                .iter()
                .filter(|p| !p.omitted && p.kind.is_printed())
                .flat_map(|p| words(&p.text))
                .chain(words(&heading.synopsis))
                .filter(|word| terms.contains(word) || prior.contains(word))
                .collect::<HashSet<_>>();
            let relevant = matches.intersection(&terms).count();
            let previous = matches.intersection(&prior).count();
            let named_scene = numbers
                .get(&heading.id)
                .is_some_and(|number| requested_numbers.contains(&number.to_ascii_lowercase()));
            let focused = Some(heading.id) == current;
            let endpoint = position == 0 || position + 1 == scenes.len();
            (
                heading.id,
                position,
                (named_scene, focused, relevant, previous, endpoint),
            )
        })
        .collect();
    ranked.sort_by_key(|&(_, position, priority)| (std::cmp::Reverse(priority), position));
    for (id, _, (named_scene, focused, _, _, _)) in ranked.into_iter().take(SCENE_EXCERPTS) {
        if let Some(scene) = SceneSnapshot::capture(document, id) {
            let summary = scene_heading(document, id).map_or("", |p| p.synopsis.trim());
            let source_limit = if focused || named_scene { 1800 } else { 1100 };
            let (source, shortened) = if format == SceneDraftFormat::Scruple {
                matched_passage(&scene, selected, &terms, &prior, source_limit)
            } else {
                format_scene_body(&scene, format, Excerpt::Start(source_limit))
            };
            let heading = format_scene_heading(document, id, excerpt(&scene.heading, 400), format);
            context.push(format!(
                "SCENE {}{}\n{}\n{}\n{}{}",
                numbers.get(&id).map_or("", String::as_str),
                if focused { " (at cursor)" } else { "" },
                heading,
                excerpt(summary, 280),
                if shortened {
                    "PARTIAL SCENE EXCERPT\n"
                } else {
                    ""
                },
                source,
            ));
        }
    }
    if scenes.len() > SCENE_EXCERPTS {
        let outline = (0..SCENE_EXCERPTS)
            .map(|index| {
                let position = index * (scenes.len() - 1) / (SCENE_EXCERPTS - 1);
                let heading = &document.paragraphs[scenes[position].start];
                format!(
                    "{} {} {}",
                    numbers.get(&heading.id).map_or("", String::as_str),
                    excerpt(&heading.text, 70),
                    excerpt(heading.synopsis.trim(), 90),
                )
            })
            .collect::<Vec<_>>();
        context.insert(
            2.min(context.len()),
            format!("OUTLINE (selected scenes)\n{}", outline.join("\n")),
        );
    }
    context
}

// Rank scenes and passages separately. A good scene match may be several
// pages away from its opening, particularly in a dialogue-heavy scene.
fn matched_passage(
    scene: &SceneSnapshot,
    selected: Id,
    terms: &HashSet<String>,
    prior: &HashSet<String>,
    limit: usize,
) -> (String, bool) {
    let body = &scene.paragraphs;
    let count = body
        .iter()
        .map(|p| p.text.chars().count() + 1)
        .sum::<usize>();
    if count <= limit + 1 {
        return scruple_excerpt(body, Excerpt::Full);
    }
    let Some((anchor, paragraph)) = body.iter().enumerate().max_by_key(|(index, p)| {
        let hits: HashSet<_> = words(&p.text)
            .filter(|word| terms.contains(word) || prior.contains(word))
            .collect();
        (
            hits.intersection(terms).count(),
            p.id == selected,
            hits.intersection(prior).count(),
            std::cmp::Reverse(*index),
        )
    }) else {
        return (String::new(), false);
    };
    let length = paragraph.text.chars().count();
    if length > limit {
        // A single very long paragraph can contain the entire match. Work
        // in characters and serialize only after clipping, keeping the cue.
        let offset = paragraph
            .text
            .split_word_bound_indices()
            .find(|(_, word)| terms.contains(&word.to_lowercase()))
            .map_or(0, |(byte, _)| paragraph.text[..byte].chars().count());
        let start = offset.saturating_sub(limit / 3).min(length - limit);
        let text = paragraph
            .text
            .chars()
            .skip(start)
            .take(limit)
            .collect::<String>();
        let mut window = Vec::new();
        if matches!(paragraph.kind, Element::Dialogue | Element::Parenthetical)
            && let Some(cue) = body[..anchor]
                .iter()
                .rev()
                .find(|p| !matches!(p.kind, Element::Dialogue | Element::Parenthetical))
            && cue.kind == Element::Character
        {
            window.push(context_paragraph(cue, excerpt(&cue.text, 80)));
        }
        window.push(context_paragraph(paragraph, &text));
        return (format_scruple(window), true);
    }
    // Leave space for the lead-in. A tail excerpt recovers a speaker cue
    // across the cut even when only the end of a speech fits.
    let mut end = anchor + 1;
    let lead = body[..anchor]
        .iter()
        .rev()
        .map(|p| p.text.chars().count() + 1)
        .sum::<usize>()
        .min((limit - length) / 3);
    let mut remaining = limit - length - lead;
    for p in &body[end..] {
        let cost = p.text.chars().count() + 1;
        if cost > remaining {
            break;
        }
        remaining -= cost;
        end += 1;
    }
    while end > anchor + 1
        && matches!(
            body[end - 1].kind,
            Element::Character | Element::Parenthetical
        )
    {
        end -= 1;
    }
    let (source, shortened) = scruple_excerpt(&body[..end], Excerpt::Tail(limit));
    (source, shortened || end < body.len())
}

fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .map(str::to_lowercase)
        .filter(|word| {
            !matches!(
                word.as_str(),
                "the"
                    | "and"
                    | "for"
                    | "this"
                    | "that"
                    | "what"
                    | "where"
                    | "when"
                    | "which"
                    | "about"
                    | "does"
                    | "how"
                    | "can"
                    | "you"
                    | "scene"
                    | "screenplay"
            )
        })
}

fn excerpt(text: &str, chars: usize) -> &str {
    let end = text
        .char_indices()
        .nth(chars)
        .map_or(text.len(), |(index, _)| index);
    text[..end].trim_end()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ai_workstation::model::GeneratedPasses;

    #[test]
    fn markdown_export_preserves_the_message_and_adds_a_missing_extension() {
        let directory = tempfile::tempdir().unwrap();
        let message = "## Character notes\n\nKeep the **café** open.  \nUse the side door.\n";
        let path = save_chat_markdown(directory.path().join("reply"), message).unwrap();
        assert_eq!(path, directory.path().join("reply.md"));
        assert_eq!(std::fs::read_to_string(path).unwrap(), message);
    }

    #[test]
    fn screenplay_chat_finds_the_requested_scene_and_general_chat_omits_it() {
        let source = (1..=12)
            .map(|number| format!("INT. ROOM {number} - DAY\n\nThe door to room {number} opens."))
            .collect::<Vec<_>>()
            .join("\n\n");
        let document = scrupulous_switcher::fountain::read(&source).unwrap();
        let selected = document.paragraphs[0].id;
        let chat = Conversation {
            input: "What happens in scene 8?".into(),
            ..Default::default()
        };
        let screenplay = chat.request(ChatTarget::Screenplay(1), &document, selected);
        assert!(screenplay.context[1].starts_with("SCENE 8\n"));
        assert!(screenplay.context[1].contains("The door to room 8 opens."));
        assert!(
            screenplay
                .context
                .iter()
                .any(|text| text.contains("SCENE 1 (at cursor)"))
        );
        assert!(
            chat.request(ChatTarget::General, &document, selected)
                .context
                .is_empty()
        );
    }

    #[test]
    fn scruple_chat_clips_the_prose_before_serializing_special_characters() {
        let source = format!(
            "{}\n{}\n{}",
            scrupulous_switcher::scruple::HEADER,
            serde_json::json!({
                "kind": "SceneHeading",
                "text": "INT. STATION - NIGHT",
                "scene_number": "1"
            }),
            serde_json::json!({
                "kind": "Dialogue",
                "text": format!("{}\nSnow", "雪".repeat(1799))
            })
        );
        let document = scrupulous_switcher::scruple::read(&source).unwrap();
        let request = Conversation::default().request_as(
            ChatTarget::Screenplay(1),
            &document,
            1,
            SceneDraftFormat::Scruple,
        );
        let body = request
            .context
            .iter()
            .find_map(|section| {
                section
                    .find(scrupulous_switcher::scruple::HEADER)
                    .map(|start| &section[start..])
            })
            .unwrap();
        let decoded = scrupulous_switcher::scruple::read(body).unwrap();
        assert_eq!(decoded.paragraphs[0].kind, Element::Dialogue);
        assert!(decoded.paragraphs[0].text.ends_with('\n'));
        assert_eq!(decoded.paragraphs[0].text.chars().count(), 1800);
    }

    #[test]
    fn chat_finds_late_dialogue_with_its_cue_and_skips_omitted_matches() {
        let source = super::super::tests::scruple_source(&[
            ("SceneHeading", "INT. LOBBY - NIGHT"),
            ("Action", &"Nothing moves. ".repeat(180)),
            ("Character", "MARA"),
            ("Parenthetical", "(quietly)"),
            ("Dialogue", "The missing ticket is in your coat."),
            ("Action", "Cal checks his pockets."),
            ("Action", "The missing ticket is on the roof."),
        ]);
        let mut doc = scrupulous_switcher::scruple::read(&source).unwrap();
        doc.paragraphs[6].omitted = true;
        let context = screenplay_context_as(
            &doc,
            1,
            "Where is the missing ticket?",
            "Nothing moves?",
            SceneDraftFormat::Scruple,
        );
        let passage = &context[1];
        assert!(passage.contains("MARA"));
        assert!(passage.contains("in your coat"));
        assert!(passage.contains("checks his pockets"));
        assert!(!passage.contains("roof"));
        assert!(!passage.contains("Nothing moves"));
    }

    #[test]
    fn chat_centers_a_match_inside_an_oversized_speech() {
        let speech = format!("{} brass compass {}", "雪".repeat(2100), "z".repeat(2000));
        let source = super::super::tests::scruple_source(&[
            ("SceneHeading", "EXT. BAY - DAY"),
            ("Character", "JUNE"),
            ("Dialogue", &speech),
        ]);
        let doc = scrupulous_switcher::scruple::read(&source).unwrap();
        let scene = SceneSnapshot::capture(&doc, 1).unwrap();
        let (source, cut) =
            matched_passage(&scene, 1, &words("compass").collect(), &HashSet::new(), 100);
        let result = scrupulous_switcher::scruple::read(&source).unwrap();
        assert!(cut);
        assert_eq!(result.paragraphs[0].text, "JUNE");
        assert!(result.paragraphs[1].text.contains("brass compass"));
        assert_eq!(result.paragraphs[1].text.chars().count(), 100);
    }

    #[test]
    fn chat_keeps_successful_turns_and_restores_cancelled_messages() {
        let mut chat = Conversation {
            pending: Some(PendingMessage {
                question: "What changes in the scene?".into(),
                attachments: Vec::new(),
            }),
            ..Default::default()
        };
        let answer = GeneratedText {
            text: "The character changes her mind.".into(),
            reached_limit: false,
        };
        chat.finish(
            Ok(JobOutput::Chatted(GeneratedPasses {
                first: answer,
                second: None,
            })),
            false,
            &Document::default(),
        );
        chat.pending = Some(PendingMessage {
            question: "Why?".into(),
            attachments: Vec::new(),
        });
        chat.finish(
            Err("Generation cancelled.".into()),
            true,
            &Document::default(),
        );

        let follow_up = chat.request(ChatTarget::General, &Document::default(), 1);
        assert_eq!(follow_up.question, "Why?");
        assert_eq!(follow_up.previous.len(), 1);
        assert_eq!(follow_up.previous[0].question, "What changes in the scene?");
        assert!(chat.error.is_none());
    }

    #[test]
    fn future_chat_context_uses_the_selected_pass_once() {
        let mut chat = Conversation {
            pending: Some(PendingMessage {
                question: "What does Mara want?".into(),
                attachments: Vec::new(),
            }),
            ..Default::default()
        };
        chat.finish(
            Ok(JobOutput::Chatted(GeneratedPasses {
                first: GeneratedText {
                    text: "She wants to leave.".into(),
                    reached_limit: false,
                },
                second: Some(Ok(GeneratedText {
                    text: "She wants the guard to let her leave unnoticed.".into(),
                    reached_limit: false,
                })),
            })),
            false,
            &Document::default(),
        );
        chat.input = "How can I show it?".into();
        let request = chat.request(ChatTarget::General, &Document::default(), 1);
        assert_eq!(request.previous.len(), 1);
        assert_eq!(request.previous[0].answer.text, "She wants to leave.");

        chat.exchanges[0].answers.show_second = true;
        let request = chat.request(ChatTarget::General, &Document::default(), 1);
        assert_eq!(request.previous.len(), 1);
        assert_eq!(
            request.previous[0].answer.text,
            "She wants the guard to let her leave unnoticed."
        );
    }

    #[test]
    fn markdown_attachment_is_sent_once_without_its_local_path_and_restored_on_retry() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.md");
        std::fs::write(&path, "\u{feff}## Direction\n\nKeep the dialogue spare.").unwrap();
        let mut chat = Conversation::default();
        chat.attach_markdown(vec![path.clone(), path.clone()]);
        assert!(chat.has_message());

        let request = chat.request(ChatTarget::General, &Document::default(), 1);
        assert_eq!(request.attachments.len(), 1);
        assert_eq!(request.attachments[0].name, "notes.md");
        assert_eq!(
            request.attachments[0].text,
            "## Direction\n\nKeep the dialogue spare."
        );
        let payload = serde_json::to_string(&request).unwrap();
        assert!(!payload.contains(path.to_str().unwrap()));

        chat.pending = Some(PendingMessage {
            question: String::new(),
            attachments: std::mem::take(&mut chat.attachments),
        });
        chat.finish(
            Err("Could not load the local model.".into()),
            false,
            &Document::default(),
        );
        assert_eq!(chat.attachments[0].path, path);
        assert_eq!(
            chat.error.as_deref(),
            Some("Could not load the local model.")
        );
    }
}
