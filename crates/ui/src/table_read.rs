//! Local screenplay read-aloud controls and speech-line preparation.
use crate::*;
use egui::{Color32, RichText};
use scrupulous_studio_doc::{Document, Element, Id, character_name};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::Instant};

const MIN_RATE: u16 = 90;
const MAX_RATE: u16 = 320;

/// User preferences for the local Table Read feature. These are app settings,
/// not screenplay content, so they do not change a document's save state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TableReadSettings {
    pub words_per_minute: u16,
    pub read_scene_headings: bool,
    pub read_action: bool,
    pub read_parentheticals: bool,
    pub read_transitions: bool,
    pub announce_characters: bool,
    pub narrator_voice: Option<String>,
    pub character_voices: BTreeMap<String, String>,
}

impl Default for TableReadSettings {
    fn default() -> Self {
        Self {
            words_per_minute: 175,
            read_scene_headings: true,
            read_action: true,
            read_parentheticals: false,
            read_transitions: false,
            announce_characters: true,
            narrator_voice: None,
            character_voices: BTreeMap::new(),
        }
    }
}

impl TableReadSettings {
    pub fn valid(&self) -> bool {
        (MIN_RATE..=MAX_RATE).contains(&self.words_per_minute)
            && self
                .narrator_voice
                .as_ref()
                .is_none_or(|v| valid_voice_id(v))
            && self.character_voices.len() <= 1000
            && self.character_voices.iter().all(|(name, voice)| {
                !name.trim().is_empty() && name.len() <= 512 && valid_voice_id(voice)
            })
    }
}

fn valid_voice_id(id: &str) -> bool {
    id.len() <= 256 && !id.chars().any(char::is_control)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechVoice {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechRequest {
    pub generation: u64,
    pub text: String,
    pub voice: Option<String>,
    pub words_per_minute: u16,
}

#[derive(Clone, Debug)]
struct ReadLine {
    paragraph: Id,
    kind: Element,
    speaker: Option<String>,
    text: String,
    spoken: String,
    words: Vec<(usize, usize)>,
}

#[derive(Default)]
pub(crate) struct TableReadState {
    pub settings: TableReadSettings,
    pub(crate) speech_supported: bool,
    pub(crate) open: bool,
    lines: Vec<ReadLine>,
    current: usize,
    playing: bool,
    paused: bool,
    started: Option<Instant>,
    next_line_at: Option<Instant>,
    generation: u64,
    request: Option<SpeechRequest>,
    stop_requested: bool,
    voices: Vec<SpeechVoice>,
    cast_search: String,
    backend_error: Option<String>,
}

impl ScriptApp {
    pub fn set_table_read_supported(&mut self, supported: bool) {
        self.table_read.speech_supported = supported;
    }

    pub fn open_table_read(&mut self) {
        self.table_read.open = true;
        self.table_read.backend_error = None;
        self.rebuild_read_lines();
        if let Some(index) = self
            .table_read
            .lines
            .iter()
            .position(|line| line.paragraph == self.session.selected)
        {
            self.table_read.current = index;
        }
    }

    pub fn table_read_settings(&self) -> &TableReadSettings {
        &self.table_read.settings
    }

    pub fn set_table_read_settings(&mut self, settings: TableReadSettings) {
        if settings.valid() && settings != self.table_read.settings {
            self.table_read.settings = settings;
            self.rebuild_read_lines();
        }
    }

    pub fn take_speech_request(&mut self) -> Option<SpeechRequest> {
        self.table_read.request.take()
    }

    pub fn take_speech_stop(&mut self) -> bool {
        std::mem::take(&mut self.table_read.stop_requested)
    }

    pub fn set_speech_voices(&mut self, voices: Vec<SpeechVoice>, error: Option<String>) {
        self.table_read.voices = voices;
        self.table_read.backend_error = error;
    }

    pub fn speech_finished(&mut self, generation: u64, error: Option<String>) {
        if generation != self.table_read.generation || !self.table_read.playing {
            return;
        }
        self.table_read.started = None;
        if let Some(error) = error {
            self.table_read.playing = false;
            self.table_read.paused = false;
            self.table_read.next_line_at = None;
            self.table_read.backend_error = Some(error.clone());
            self.status = format!("Table Read stopped: {error}");
            return;
        }
        self.table_read.current += 1;
        if self.table_read.current >= self.table_read.lines.len() {
            self.table_read.playing = false;
            self.table_read.paused = false;
            self.table_read.next_line_at = None;
            self.status = "Table Read finished".into();
        } else {
            self.table_read.next_line_at = Some(Instant::now() + std::time::Duration::from_secs(1));
        }
    }

    pub(crate) fn table_read_highlight(&self) -> Option<(Id, usize, usize)> {
        let state = &self.table_read;
        if !state.playing {
            return None;
        }
        let line = state.lines.get(state.current)?;
        let started = state.started?;
        if line.words.is_empty() {
            return Some((line.paragraph, 0, line.text.chars().count()));
        }
        let elapsed = started.elapsed().as_secs_f64();
        let word_duration = 60.0 / f64::from(state.settings.words_per_minute);
        let word_index = (elapsed / word_duration).floor() as usize;
        let index = word_index.min(line.words.len().saturating_sub(1));
        let (start, end) = line.words[index];
        Some((line.paragraph, start, end))
    }

    fn rebuild_read_lines(&mut self) {
        let previous = self.table_read.current;
        self.table_read.lines = make_read_lines(&self.session.document, &self.table_read.settings);
        self.table_read.current = previous.min(self.table_read.lines.len().saturating_sub(1));
    }

    fn queue_current_speech(&mut self) {
        self.table_read.next_line_at = None;
        let Some((paragraph, speaker, text)) = self
            .table_read
            .lines
            .get(self.table_read.current)
            .map(|line| (line.paragraph, line.speaker.clone(), line.spoken.clone()))
        else {
            self.table_read.playing = false;
            self.table_read.started = None;
            return;
        };
        self.table_read.generation = self.table_read.generation.wrapping_add(1);
        let voice = speaker
            .as_ref()
            .and_then(|speaker| self.table_read.settings.character_voices.get(speaker))
            .filter(|voice| !voice.is_empty())
            .cloned()
            .or_else(|| self.table_read.settings.narrator_voice.clone());
        self.table_read.request = Some(SpeechRequest {
            generation: self.table_read.generation,
            text,
            voice,
            words_per_minute: self.table_read.settings.words_per_minute,
        });
        self.table_read.started = Some(Instant::now());
        self.select(paragraph);
        self.show_script_view();
    }

    pub(crate) fn table_read_window(&mut self, ctx: &egui::Context) {
        if !self.table_read.open {
            return;
        }
        if self.table_read.playing {
            if self
                .table_read
                .next_line_at
                .is_some_and(|ready_at| ready_at <= Instant::now())
            {
                self.table_read.next_line_at = None;
                self.queue_current_speech();
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        } else if self.table_read.voices.is_empty()
            && self.table_read.backend_error.is_none()
            && self.table_read.speech_supported
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        let mut open = true;
        let palette = self.palette();
        let dark = self.dark;
        let mut start = false;
        let mut pause = false;
        let mut stop = false;
        let mut next = false;
        let mut previous = false;
        let mut changed_settings = false;
        let modal = egui::Modal::new(egui::Id::unique("table-read-modal")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 48.0).clamp(420.0, 680.0));
            ui.heading("Table Read");
            ui.label("Hear the screenplay aloud and follow the active line in the script.");
            if !self.table_read.speech_supported {
                ui.label("Local speech playback is unavailable in this build.");
            }
            ui.separator();

            let line_count = self.table_read.lines.len();
            if line_count == 0 {
                ui.label("No readable screenplay lines. Check the reading options or open a script with text.");
            } else {
                let current = self.table_read.current.min(line_count - 1);
                let line = self.table_read.lines[current].clone();
                let speaker = line.speaker.as_deref().unwrap_or("Narrator");
                ui.horizontal(|ui| {
                    let previous_line = ui.add(egui::Button::new(
                        RichText::new("⏮").color(Color32::TRANSPARENT),
                    )).on_hover_text("Previous line");
                    icons::draw_symbol(
                        ui.painter(),
                        egui::Rect::from_center_size(previous_line.rect.center(), egui::Vec2::splat(14.0)),
                        icons::Symbol::ArrowLeft,
                        ui.style().interact(&previous_line).fg_stroke.color,
                    );
                    if previous_line.clicked() {
                        previous = true;
                    }
                    if self.table_read.playing {
                        if ui.button("Pause").clicked() {
                            pause = true;
                        }
                    } else if ui.add_enabled(self.table_read.speech_supported, egui::Button::new(if self.table_read.paused { "Resume" } else { "Play" })).clicked() {
                        start = true;
                    }
                    if ui.button("Stop").clicked() {
                        stop = true;
                    }
                    let next_line = ui.add(egui::Button::new(
                        RichText::new("⏭").color(Color32::TRANSPARENT),
                    )).on_hover_text("Next line");
                    icons::draw_symbol(
                        ui.painter(),
                        egui::Rect::from_center_size(next_line.rect.center(), egui::Vec2::splat(14.0)),
                        icons::Symbol::ArrowRight,
                        ui.style().interact(&next_line).fg_stroke.color,
                    );
                    if next_line.clicked() {
                        next = true;
                    }
                    ui.separator();
                    ui.label(format!("{} of {}", current + 1, line_count));
                });
                ui.add_space(4.0);
                let accent = if dark {
                    Color32::from_rgb(110, 190, 180)
                } else {
                    Color32::from_rgb(24, 116, 108)
                };
                ui.label(
                    RichText::new(format!("{} · {speaker}", line.kind.label()))
                        .strong()
                        .color(accent),
                );
                ui.label(RichText::new(&line.text).size(16.0));
                if self.table_read.playing {
                    let elapsed = self.table_read.started.map_or(0.0, |started| started.elapsed().as_secs_f64());
                    let fraction = (elapsed * f64::from(self.table_read.settings.words_per_minute)
                        / (60.0 * line.words.len().max(1) as f64))
                        .clamp(0.0, 1.0) as f32;
                    ui.add(egui::ProgressBar::new(fraction).desired_width(ui.available_width()));
                }
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for (index, nearby) in self.table_read.lines.iter().enumerate().skip(current.saturating_sub(2)).take(5) {
                        let label = if let Some(speaker) = &nearby.speaker {
                            format!("{speaker}: {}", nearby.text)
                        } else {
                            nearby.text.clone()
                        };
                        let color = if index == current { accent } else { palette.muted };
                        let text = RichText::new(label).color(color);
                        ui.label(if index == current { text.strong() } else { text });
                    }
                });
            }

            ui.separator();
            ui.collapsing("Reading and voices", |ui| {
                let settings = &mut self.table_read.settings;
                let mut rate = f32::from(settings.words_per_minute);
                if ui.add(egui::Slider::new(&mut rate, f32::from(MIN_RATE)..=f32::from(MAX_RATE)).text("Words per minute").suffix(" wpm").max_decimals(0)).changed() {
                    settings.words_per_minute = rate.round() as u16;
                    changed_settings = true;
                }
                for (label, value) in [
                    ("Read scene headings", &mut settings.read_scene_headings),
                    ("Read action", &mut settings.read_action),
                    ("Read parentheticals", &mut settings.read_parentheticals),
                    ("Read transitions", &mut settings.read_transitions),
                    ("Announce character cues", &mut settings.announce_characters),
                ] {
                    if ui.checkbox(value, label).changed() {
                        changed_settings = true;
                    }
                }
                ui.separator();
                voice_picker(ui, "Narrator", &self.table_read.voices, &mut settings.narrator_voice, &mut changed_settings);
                let speakers: Vec<String> = self.table_read.lines.iter().filter_map(|line| line.speaker.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
                if !speakers.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label("Character voices");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.table_read.cast_search)
                                .id(egui::Id::unique("table-read-cast-search"))
                                .hint_text("Search cast…")
                                .desired_width(220.0),
                        );
                    });
                    let query = self.table_read.cast_search.trim().to_lowercase();
                    let visible_speakers: Vec<_> = speakers
                        .into_iter()
                        .filter(|speaker| speaker.to_lowercase().contains(&query))
                        .collect();
                    if visible_speakers.is_empty() {
                        ui.label("No cast members match this search.");
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("table-read-character-voices")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                for speaker in visible_speakers {
                                let mut selected = settings
                                    .character_voices
                                    .get(&speaker)
                                    .filter(|voice| !voice.is_empty())
                                    .cloned();
                                let mut speaker_changed = false;
                                voice_picker(
                                    ui,
                                    &speaker,
                                    &self.table_read.voices,
                                    &mut selected,
                                    &mut speaker_changed,
                                );
                                if speaker_changed {
                                    if let Some(voice) = selected.filter(|voice| !voice.is_empty()) {
                                        settings.character_voices.insert(speaker, voice);
                                    } else {
                                        settings.character_voices.remove(&speaker);
                                    }
                                    changed_settings = true;
                                }
                                }
                            });
                    }
                }
                if let Some(error) = &self.table_read.backend_error {
                    ui.colored_label(Color32::from_rgb(190, 70, 62), error);
                } else if self.table_read.voices.is_empty() {
                    ui.label(RichText::new("Finding local system voices…").small().color(palette.muted));
                }
            });
            ui.separator();
            ui.label(RichText::new("A one-second pause separates each screenplay section. Voice playback stays on this device. Word highlighting follows the selected speech rate; timing depends on the installed system voice.").small().color(palette.muted));
            ui.horizontal(|ui| {
                if ui.button("Done").clicked() {
                    open = false;
                }
            });
        });
        self.control_rects
            .insert("Table Read Window".into(), modal.response.rect);
        if start {
            if !self.table_read.paused {
                self.rebuild_read_lines();
                if let Some(index) = self
                    .table_read
                    .lines
                    .iter()
                    .position(|line| line.paragraph == self.session.selected)
                {
                    self.table_read.current = index;
                }
            }
            self.table_read.paused = false;
            self.table_read.playing = !self.table_read.lines.is_empty();
            self.queue_current_speech();
        }
        if pause {
            self.table_read.playing = false;
            self.table_read.paused = true;
            self.table_read.started = None;
            self.table_read.next_line_at = None;
            self.table_read.stop_requested = true;
        }
        if stop {
            self.table_read.playing = false;
            self.table_read.paused = false;
            self.table_read.started = None;
            self.table_read.next_line_at = None;
            self.table_read.stop_requested = true;
        }
        if previous || next {
            self.table_read.stop_requested = true;
            self.table_read.next_line_at = None;
            if previous {
                self.table_read.current = self.table_read.current.saturating_sub(1);
            } else {
                self.table_read.current = (self.table_read.current + 1)
                    .min(self.table_read.lines.len().saturating_sub(1));
            }
            if self.table_read.playing {
                self.queue_current_speech();
            }
        }
        if changed_settings {
            self.table_read.stop_requested = self.table_read.playing;
            self.table_read.playing = false;
            self.table_read.paused = false;
            self.table_read.started = None;
            self.table_read.next_line_at = None;
            self.rebuild_read_lines();
        }
        self.table_read.open = open && !modal.should_close();
        if !self.table_read.open && self.table_read.playing {
            self.table_read.playing = false;
            self.table_read.started = None;
            self.table_read.next_line_at = None;
            self.table_read.stop_requested = true;
        }
    }
}

fn voice_picker(
    ui: &mut egui::Ui,
    label: &str,
    voices: &[SpeechVoice],
    selected: &mut Option<String>,
    changed: &mut bool,
) {
    let current = selected.clone().unwrap_or_default();
    egui::ComboBox::from_id_salt(("table-read-voice", label))
        .width(220.0)
        .selected_text(if current.is_empty() {
            "System default"
        } else {
            &current
        })
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_empty(), "System default")
                .clicked()
                && !current.is_empty()
            {
                *selected = None;
                *changed = true;
            }
            for voice in voices {
                if ui
                    .selectable_label(current == voice.id, &voice.label)
                    .clicked()
                    && current != voice.id
                {
                    *selected = Some(voice.id.clone());
                    *changed = true;
                }
            }
        });
}

fn make_read_lines(document: &Document, settings: &TableReadSettings) -> Vec<ReadLine> {
    let mut lines = Vec::new();
    let mut speaker: Option<String> = None;
    for paragraph in &document.paragraphs {
        if paragraph.omitted || paragraph.text.trim().is_empty() {
            if matches!(paragraph.kind, Element::SceneHeading | Element::Character) {
                speaker = None;
            }
            continue;
        }
        let text = paragraph.text.clone();
        let clean_text = text.trim();
        if paragraph.kind == Element::SceneHeading {
            speaker = None;
        }
        let line = match paragraph.kind {
            Element::SceneHeading if settings.read_scene_headings => {
                Some((None, speakable(clean_text, paragraph.kind)))
            }
            Element::Character => {
                speaker = Some(character_name(clean_text));
                if settings.announce_characters {
                    Some((None, title_case(&character_name(clean_text))))
                } else {
                    None
                }
            }
            Element::Dialogue => Some((speaker.clone(), speakable(clean_text, paragraph.kind))),
            Element::Lyrics => Some((speaker.clone(), speakable(clean_text, paragraph.kind))),
            Element::Action if settings.read_action => {
                Some((None, speakable(clean_text, paragraph.kind)))
            }
            Element::Parenthetical if settings.read_parentheticals => {
                Some((None, speakable(clean_text, paragraph.kind)))
            }
            Element::Transition if settings.read_transitions => {
                Some((None, speakable(clean_text, paragraph.kind)))
            }
            Element::Shot if settings.read_action => {
                Some((None, speakable(clean_text, paragraph.kind)))
            }
            Element::General if settings.read_action => {
                Some((None, speakable(clean_text, paragraph.kind)))
            }
            _ => None,
        };
        if let Some((line_speaker, spoken)) = line {
            let words = word_ranges(&text);
            if !spoken.is_empty() {
                lines.push(ReadLine {
                    paragraph: paragraph.id,
                    kind: paragraph.kind,
                    speaker: line_speaker,
                    text,
                    spoken,
                    words,
                });
            }
        }
    }
    lines
}

fn word_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = None;
    for (index, ch) in text.chars().enumerate() {
        if ch.is_alphanumeric() || ch == '\'' || ch == '’' {
            start.get_or_insert(index);
        } else if let Some(begin) = start.take() {
            ranges.push((begin, index));
        }
    }
    if let Some(begin) = start {
        ranges.push((begin, text.chars().count()));
    }
    ranges
}

fn title_case(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut result = first.to_uppercase().collect::<String>();
    result.extend(chars.flat_map(char::to_lowercase));
    result
}

fn speakable(text: &str, kind: Element) -> String {
    let mut spoken = text.to_string();
    if kind == Element::SceneHeading {
        let prefixes = [
            ("INT./EXT.", "Interior and exterior."),
            ("INT/EXT.", "Interior and exterior."),
            ("EXT./INT.", "Exterior and interior."),
            ("EXT/INT.", "Exterior and interior."),
            ("INT.", "Interior."),
            ("EXT.", "Exterior."),
            ("EST.", "Establishing."),
        ];
        let upper = spoken.to_uppercase();
        for (prefix, expanded) in prefixes {
            if upper.starts_with(prefix) {
                spoken.replace_range(..prefix.len(), expanded);
                break;
            }
        }
        spoken = spoken.replace(" - ", ", ");
    }
    let mut output = String::new();
    let mut token = String::new();
    for ch in spoken.chars().chain(std::iter::once(' ')) {
        if ch.is_alphabetic() || ch == '\'' || ch == '’' {
            token.push(ch);
        } else {
            if !token.is_empty() {
                let letters: String = token.chars().filter(|ch| ch.is_alphabetic()).collect();
                let is_acronym = matches!(
                    letters.as_str(),
                    "FBI"
                        | "CIA"
                        | "USA"
                        | "UK"
                        | "EU"
                        | "UN"
                        | "OK"
                        | "ID"
                        | "ER"
                        | "ICU"
                        | "CEO"
                        | "DNA"
                        | "GPS"
                        | "POV"
                        | "VO"
                        | "OS"
                        | "AI"
                        | "HQ"
                        | "LA"
                        | "NYC"
                        | "ATM"
                        | "NASA"
                        | "NATO"
                        | "UFO"
                        | "USB"
                        | "VIP"
                        | "AM"
                        | "PM"
                        | "CPR"
                        | "MRI"
                );
                if token.chars().count() > 1 && token.chars().all(char::is_uppercase) && !is_acronym
                {
                    output.push_str(&title_case(&token));
                } else {
                    output.push_str(&token);
                }
                token.clear();
            }
            output.push(ch);
        }
    }
    output.trim().to_string()
}
