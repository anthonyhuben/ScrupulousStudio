mod context;

pub use context::{SceneSnapshot, eligible_heading, scene_at_cursor};

use crate::{ScriptApp, View};
use scrupulous_studio_doc::{Element, Id};
use scrupulous_studio_engine::{Command, SceneDraftEdit, scene_draft};

pub const AI_WORKSTATION_NAME: &str = "AI-Assisted Workstation";

impl ScriptApp {
    pub(crate) fn ai_workstation_supported(&self) -> bool {
        self.ai_workstation_available
            && self.has_document()
            && self.session.document.kind.is_screenplay()
            && matches!(self.view, View::Writing | View::Pages)
    }

    pub(crate) fn ai_workstation_input_focused(&self, ctx: &egui::Context) -> bool {
        self.show_ai_workstation
            && self.ai_workstation_supported()
            && !self.focus_mode_active()
            && ctx.memory(|memory| {
                memory.has_focus(self.ai_workstation_instructions_id())
                    || memory.has_focus(self.ai_workstation_result_id())
                    || memory.has_focus(self.ai_workstation_second_result_id())
                    || memory.has_focus(self.ai_workstation_chat_id())
            })
    }

    pub fn ai_workstation_instructions_id(&self) -> egui::Id {
        self.ai_workstation_text_id("instructions")
    }

    pub fn ai_workstation_result_id(&self) -> egui::Id {
        self.ai_workstation_text_id("result")
    }

    pub fn ai_workstation_second_result_id(&self) -> egui::Id {
        self.ai_workstation_text_id("second-result")
    }

    pub fn ai_workstation_chat_id(&self) -> egui::Id {
        self.ai_workstation_text_id("chat")
    }

    fn ai_workstation_text_id(&self, field: &str) -> egui::Id {
        egui::Id::unique((
            "ai-workstation",
            self.workspace_epoch,
            self.active_document,
            field,
        ))
    }

    pub fn writing_workspace_epoch(&self) -> u64 {
        self.workspace_epoch
    }

    pub fn open_document_ids(&self) -> &[Id] {
        &self.open_documents
    }

    pub fn apply_scene_draft(
        &mut self,
        edit: SceneDraftEdit,
        source: String,
    ) -> Result<(), String> {
        if !self.ai_workstation_supported() {
            return Err("Open a screenplay in Writing View or Page View.".into());
        }
        // Whole-scene cleanup can split long action or reinterpret standalone dialogue.
        let source = if matches!(edit, SceneDraftEdit::ReplaceParagraph { .. }) {
            source
        } else {
            scene_draft::format_generated_scene(
                &self.session.document,
                &source,
                matches!(edit, SceneDraftEdit::InsertAfter(_)),
                None,
            )
            .unwrap_or(source)
        };
        self.session
            .execute(Command::ApplySceneDraft { edit, source })
            .map_err(|error| error.to_string())?;
        self.select(self.session.selected);
        self.status = "Applied scene draft".into();
        Ok(())
    }

    pub fn insert_ai_chat_message(&mut self, message: &str) -> Result<(), String> {
        if !self.ai_workstation_supported() {
            return Err("Open a screenplay in Writing View or Page View.".into());
        }
        if message.trim().is_empty() {
            return Err("The chat message is empty.".into());
        }

        let document = &self.session.document;
        let selected = self.session.selected;
        let source = chat_screenplay_source(message);
        let formatted = scene_draft::format_generated_scene(document, source, true, None);
        let source = formatted.as_deref().unwrap_or(source);
        let command = if scene_draft::validate(source, true).is_ok() {
            Command::ApplySceneDraft {
                edit: SceneDraftEdit::InsertAfter(scene_at_cursor(document, selected)),
                source: source.to_owned(),
            }
        } else {
            if !document.paragraph(selected).is_some_and(|p| !p.omitted) {
                return Err("Select a paragraph in the screenplay first.".into());
            }
            // General keeps conversational text editable without inferring screenplay elements.
            Command::Insert {
                after: Some(selected),
                kind: Element::General,
                text: message.trim().to_owned(),
            }
        };
        self.session
            .execute(command)
            .map_err(|error| error.to_string())?;
        self.all_selected = false;
        self.active_selection = None;
        self.multi_selection = None;
        self.select(self.session.selected);
        self.status = "Inserted chat message".into();
        Ok(())
    }
}

pub fn chat_screenplay_source(message: &str) -> &str {
    if scrupulous_switcher::scruple::looks_like(message) {
        return message;
    }
    let message = message.trim();
    let Some((first, rest)) = message.split_once('\n') else {
        return message;
    };
    let Some(language) = first.trim().strip_prefix("```").map(str::trim) else {
        return message;
    };
    let Some((body, last)) = rest.rsplit_once('\n') else {
        return message;
    };
    if (language.is_empty()
        || language.eq_ignore_ascii_case("fountain")
        || language.eq_ignore_ascii_case("scruple")
        || language.eq_ignore_ascii_case("jsonl"))
        && last.trim() == "```"
        && !body
            .lines()
            .any(|line| line.trim_start().starts_with("```"))
    {
        body.trim()
    } else {
        message
    }
}
