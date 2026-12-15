use crate::*;
use scrupulous_studio_doc::{Document, Library, Project, ProjectDocument};

pub fn is_document_empty(doc: &Document, path: Option<&std::path::Path>) -> bool {
    if doc.storyboard.is_some() || doc.pitch_deck.is_some() {
        return false;
    }
    if path.is_some() {
        return false;
    }
    if doc.paragraphs.len() > 1
        || doc
            .paragraphs
            .first()
            .is_some_and(|p| !p.text.trim().is_empty())
    {
        return false;
    }
    doc.paragraphs.iter().all(|p| p.text.trim().is_empty())
        && doc.beats.is_empty()
        && doc.notes.is_empty()
        && doc.storage_bins.is_empty()
        && doc.tags.is_empty()
        && doc.character_genders.is_empty()
        && doc.scene_mappings.is_empty()
        && doc.versions.is_empty()
        && doc.title_page.author.trim().is_empty()
        && doc.title_page.source.trim().is_empty()
        && doc.title_page.contact.trim().is_empty()
        && doc.title_page.draft_date.trim().is_empty()
        && doc.title_page.image.is_none()
        && (doc.title_page.credit.trim().is_empty() || doc.title_page.credit == "Written by")
        && (doc.title_page.title.trim().is_empty()
            || doc
                .title_page
                .title
                .eq_ignore_ascii_case("untitled screenplay")
            || doc
                .title_page
                .title
                .eq_ignore_ascii_case("untitled project"))
}

impl ScriptApp {
    pub fn close_document(&mut self, discard: bool) -> Result<(), String> {
        if !self.has_document() {
            return Ok(());
        }
        let closed_id = self.active_document;
        if discard {
            let mut candidate = self.library.clone();
            let saved = self.session.saved_document().clone();
            let was_saved = self
                .saved_library
                .projects
                .iter()
                .flat_map(|p| &p.documents)
                .any(|d| d.id == self.active_document);
            if let Some(project) = candidate
                .projects
                .iter_mut()
                .find(|p| p.id == self.active_project)
            {
                if self.session.path.is_none() && !was_saved {
                    project.documents.retain(|d| d.id != self.active_document);
                } else if let Some(entry) = project
                    .documents
                    .iter_mut()
                    .find(|d| d.id == self.active_document)
                {
                    entry.title = saved.title_page.title.clone();
                    entry.document = std::sync::Arc::new(saved);
                    entry.path = self.session.path.clone();
                }
            }
            candidate.validate().map_err(|e| e.to_string())?;
            self.library = candidate;
        } else {
            self.sync_current()?;
        }
        self.open_documents.retain(|id| *id != closed_id);
        self.session = Session::blank();
        self.reset_document_caches();
        self.session
            .set_writer_preferences(self.writer_preferences.clone());
        self.active_project = 0;
        self.active_document = 0;
        self.view = View::Home;
        self.split_view = SplitView::None;
        self.find_open = false;
        self.query.clear();
        self.all_selected = false;
        self.active_selection = None;
        self.scroll_to = None;
        self.beat_selected = None;
        self.scene_mapping_drag = None;
        self.card_dragged = None;
        self.new_beat = false;
        self.completion_active = None;
        self.completion_rect = None;
        self.completion_source_rect = None;
        self.elements_editor = None;
        self.smart_types_editor = None;
        self.names_database = None;
        self.dictionary = None;
        self.proofreading = None;
        self.pdf_export = None;
        self.pending_pdf_export = None;
        self.export_options = None;
        self.pending_export_options = None;
        self.appearance_map = None;
        self.rename_character = None;
        self.gender_analysis = None;
        self.typewriter_settings_open = false;
        self.typewriter_cursor = None;
        self.typewriter_sounds.clear();
        self.musical_notes.clear();
        self.production_dialog = None;
        self.title_image_cache = None;
        self.collaboration_open = false;
        self.sprint_open = false;
        self.sprint_started = None;
        self.sprint_notified = false;
        self.error = None;
        self.status = "No document open".into();
        if let Some((project, document)) = self.open_documents.last().and_then(|id| {
            self.library.projects.iter().find_map(|project| {
                project
                    .documents
                    .iter()
                    .any(|document| document.id == *id)
                    .then_some((project.id, *id))
            })
        }) {
            self.open_script(project, document);
        }
        Ok(())
    }
    pub fn is_workspace_empty(&self) -> bool {
        if self.library_path.is_some() || self.session.path.is_some() {
            return false;
        }
        if self.session.dirty() {
            return false;
        }
        if self.has_document()
            && !is_document_empty(&self.session.document, self.session.path.as_deref())
        {
            return false;
        }
        self.library.projects.iter().all(|p| {
            p.documents
                .iter()
                .all(|d| is_document_empty(&d.document, d.path.as_deref()))
        })
    }
    pub fn unsaved(&self) -> bool {
        if self.is_workspace_empty() {
            return false;
        }
        if self.session.dirty() {
            return true;
        }
        if self.library.next_id != self.saved_library.next_id
            || self.library.projects.len() != self.saved_library.projects.len()
        {
            return true;
        }
        for (p1, p2) in self
            .library
            .projects
            .iter()
            .zip(&self.saved_library.projects)
        {
            if p1.id != p2.id
                || p1.name != p2.name
                || p1.category != p2.category
                || p1.archived != p2.archived
                || p1.documents.len() != p2.documents.len()
            {
                return true;
            }
            for (d1, d2) in p1.documents.iter().zip(&p2.documents) {
                if d1.id != d2.id
                    || d1.title != d2.title
                    || d1.path != d2.path
                    || d1.document.paragraphs.len() != d2.document.paragraphs.len()
                    || d1.document.next_id != d2.document.next_id
                {
                    return true;
                }
            }
        }
        self.library != self.saved_library
    }
    pub fn sync_current(&mut self) -> Result<(), String> {
        self.finish_storyboard_drawing();
        let mut candidate = self.library.clone();
        let entry = candidate
            .projects
            .iter_mut()
            .find(|p| p.id == self.active_project)
            .and_then(|p| {
                p.documents
                    .iter_mut()
                    .find(|d| d.id == self.active_document)
            });
        if let Some(entry) = entry {
            entry.document = std::sync::Arc::new(self.session.document_with_cursor_position());
            entry.title = self.session.document.title_page.title.clone();
            entry.path = self.session.path.clone();
        }
        candidate.validate().map_err(|e| e.to_string())?;
        self.library = candidate;
        Ok(())
    }
    pub fn checkpoint_script(&mut self) {
        if self.library_path.is_none() {
            let p = self
                .saved_library
                .projects
                .iter_mut()
                .find(|p| p.id == self.active_project);
            if let Some(entry) = p.and_then(|p| {
                p.documents
                    .iter_mut()
                    .find(|d| d.id == self.active_document)
            }) {
                entry.document = std::sync::Arc::new(self.session.document_with_cursor_position());
                entry.title = self.session.document.title_page.title.clone();
                entry.path = self.session.path.clone();
            }
        }
    }
    pub fn checkpoint_library(&mut self) {
        self.saved_library = self.library.clone();
        self.session.checkpoint();
    }
    pub fn adopt_imported_session(&mut self, session: Session) -> bool {
        match Self::prepare_imported_session_for_adoption(session, self.writer_preferences.clone())
        {
            Ok(session) => self.adopt_prepared_session(session),
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }
    pub fn adopt_session(&mut self, session: Session) -> bool {
        match Self::prepare_session_for_adoption(session, self.writer_preferences.clone()) {
            Ok(session) => self.adopt_prepared_session(session),
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }
    /// Prepares an imported session on a worker before committing it to the workspace.
    pub fn prepare_imported_session_for_adoption(
        mut session: Session,
        preferences: scrupulous_studio_doc::WriterPreferences,
    ) -> Result<Session, String> {
        session
            .normalize_imported_formatting(&preferences)
            .map_err(|error| error.to_string())?;
        if session.document.kind.is_screenplay() {
            Ok(Self::apply_session_preferences(session, preferences))
        } else {
            Self::prepare_session_for_adoption(session, preferences)
        }
    }
    /// Prepares a session with the app's writer preferences, including any required repagination.
    pub fn prepare_session_for_adoption(
        session: Session,
        mut preferences: scrupulous_studio_doc::WriterPreferences,
    ) -> Result<Session, String> {
        // Custom document layouts carry their heading style with them. Global
        // writing preferences still supply the defaults for a standard screenplay.
        if let Some(heading) = session.document.element_definition("Scene Heading")
            && scrupulous_studio_doc::standard_elements()
                .iter()
                .find(|definition| definition.name == "Scene Heading")
                .is_some_and(|standard| !heading.eq_ignoring_outline(standard))
        {
            preferences.bold_scene_headings =
                session.document.writer_preferences.bold_scene_headings;
            preferences.underline_scene_headings =
                session.document.writer_preferences.underline_scene_headings;
            preferences.scene_heading_spacing =
                session.document.writer_preferences.scene_heading_spacing;
        }
        Ok(Self::apply_session_preferences(session, preferences))
    }

    fn apply_session_preferences(
        mut session: Session,
        mut preferences: scrupulous_studio_doc::WriterPreferences,
    ) -> Session {
        session.document.rebuild_script_dictionary();
        let document_words = session
            .document
            .writer_preferences
            .personal_dictionary
            .clone();
        let ignored_words = session.document.writer_preferences.ignored_words.clone();
        preferences.personal_dictionary = document_words;
        preferences.ignored_words = ignored_words;
        session.set_writer_preferences(preferences);
        session
    }
    /// Commits a prepared session without repeating document scans or pagination.
    pub fn adopt_prepared_session(&mut self, session: Session) -> bool {
        if let Err(e) = self.sync_current() {
            self.error = Some(e);
            return false;
        }
        let mut candidate = self.library.clone();
        let Ok(id) = candidate.id() else {
            self.error = Some("Document identifier limit reached".into());
            return false;
        };
        let Some(p) = candidate
            .projects
            .iter_mut()
            .find(|p| p.id == self.project_selected)
        else {
            self.error = Some("Select a project before importing a script".into());
            return false;
        };
        p.documents.push(ProjectDocument {
            id,
            title: session.document.title_page.title.clone(),
            document: std::sync::Arc::new(session.document.clone()),
            path: session.path.clone(),
        });
        if let Err(e) = candidate.validate() {
            self.error = Some(e.to_string());
            return false;
        }
        self.library = candidate;
        self.active_project = self.project_selected;
        self.active_document = id;
        if !self.open_documents.contains(&id) {
            self.open_documents.push(id);
        }
        self.session = session;
        self.load_writer_preferences_from_session();
        self.reset_document_caches();
        self.view = if self
            .session
            .document
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.subtitle_timing.is_some())
        {
            View::SubtitleEditor
        } else {
            View::Pages
        };
        self.scroll_to = Some(self.session.selected);
        true
    }
    pub fn replace_current_session(&mut self, mut session: Session) -> Result<(), String> {
        session.document.rebuild_script_dictionary();
        session.set_writer_preferences(self.writer_preferences.clone());
        let mut candidate = self.library.clone();
        let entry = candidate
            .projects
            .iter_mut()
            .find(|project| project.id == self.active_project)
            .and_then(|project| {
                project
                    .documents
                    .iter_mut()
                    .find(|document| document.id == self.active_document)
            })
            .ok_or_else(|| "The active screenplay is no longer in the workspace".to_string())?;
        entry.document = std::sync::Arc::new(session.document.clone());
        entry.title = session.document.title_page.title.clone();
        entry.path = session.path.clone();
        candidate.validate().map_err(|error| error.to_string())?;
        self.library = candidate;
        self.session = session;
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        self.load_writer_preferences_from_session();
        self.reset_document_caches();
        self.checkpoint_script();
        self.view = View::Pages;
        self.scroll_to = Some(self.session.selected);
        Ok(())
    }
    /// Adds a supporting document to the selected project without changing the active script.
    pub fn add_document_to_project(&mut self, mut document: Document) -> Result<Id, String> {
        document.rebuild_script_dictionary();
        document.validate().map_err(|error| error.to_string())?;
        self.sync_current()?;

        let mut candidate = self.library.clone();
        let id = candidate.id().map_err(|error| error.to_string())?;
        let project = candidate
            .projects
            .iter_mut()
            .find(|project| project.id == self.project_selected)
            .ok_or_else(|| "Select a project before adding a document".to_string())?;
        project.documents.push(ProjectDocument {
            id,
            title: document.title_page.title.clone(),
            document: std::sync::Arc::new(document),
            path: None,
        });
        candidate.validate().map_err(|error| error.to_string())?;
        self.library = candidate;
        if !self.open_documents.contains(&id) {
            self.open_documents.push(id);
        }
        Ok(id)
    }
    pub fn load_library(&mut self, library: Library, path: Option<PathBuf>) -> Result<(), String> {
        let mut library = library;
        for project in &mut library.projects {
            for document in &mut project.documents {
                std::sync::Arc::make_mut(&mut document.document).rebuild_script_dictionary();
            }
        }
        library.validate().map_err(|e| e.to_string())?;
        let active = library
            .projects
            .iter()
            .flat_map(|p| p.documents.iter().map(move |d| (p, d)))
            .find(|(_, d)| !is_document_empty(&d.document, d.path.as_deref()))
            .or_else(|| {
                library
                    .projects
                    .iter()
                    .flat_map(|p| p.documents.iter().map(move |d| (p, d)))
                    .next()
            })
            .map(|(p, d)| (p.id, d.id, d.document.as_ref().clone(), d.path.clone()));
        self.library = library;
        self.library_path = path;
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        if let Some((p, d, doc, path)) = active {
            self.active_project = p;
            self.project_selected = p;
            self.active_document = d;
            self.session = Session::new(doc).map_err(|e| e.to_string())?;
            self.reset_document_caches();
            self.load_writer_preferences_from_session();
            self.session.path = path;
            self.open_documents = vec![d];
        } else {
            self.active_project = 0;
            self.active_document = 0;
            self.project_selected = self.library.projects.first().map_or(0, |p| p.id);
            self.session = Session::blank();
            self.reset_document_caches();
            self.load_writer_preferences_from_session();
            self.open_documents.clear();
        }
        self.checkpoint_library();
        self.view = if self.has_document()
            && self
                .session
                .document
                .paragraphs
                .iter()
                .any(|paragraph| paragraph.subtitle_timing.is_some())
        {
            View::SubtitleEditor
        } else if self.has_document() {
            View::Pages
        } else {
            View::Projects
        };
        Ok(())
    }
    pub fn open_script(&mut self, project: Id, id: Id) {
        if let Err(e) = self.sync_current() {
            self.error = Some(e);
            return;
        }
        let doc = self
            .library
            .projects
            .iter()
            .find(|p| p.id == project)
            .and_then(|p| p.documents.iter().find(|d| d.id == id))
            .map(|d| (d.document.clone(), d.path.clone()));
        if let Some((doc, path)) = doc {
            match Session::new(doc.as_ref().clone()) {
                Ok(mut s) => {
                    s.path = path;
                    self.session = s;
                    self.load_writer_preferences_from_session();
                    self.reset_document_caches();
                    self.active_project = project;
                    self.project_selected = project;
                    self.active_document = id;
                    if !self.open_documents.contains(&id) {
                        self.open_documents.push(id);
                    }
                    self.view = if self
                        .session
                        .document
                        .paragraphs
                        .iter()
                        .any(|paragraph| paragraph.subtitle_timing.is_some())
                    {
                        View::SubtitleEditor
                    } else {
                        View::Pages
                    };
                    self.scroll_to = self.pending_cursor.map(|(paragraph, _)| paragraph);
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
    }
    pub fn create_project(&mut self, name: String) {
        let mut c = self.library.clone();
        if name.trim().is_empty() {
            self.error = Some("Enter a project name".into());
            return;
        }
        let Ok(id) = c.id() else {
            return;
        };
        c.projects.push(Project {
            id,
            name,
            category: "Uncategorized".into(),
            archived: false,
            documents: Vec::new(),
        });
        if let Err(e) = c.validate() {
            self.error = Some(e.to_string());
            return;
        }
        self.library = c;
        self.project_selected = id;
        self.view = View::Projects;
    }
    pub fn create_script(&mut self, name: String) {
        let template = self.new_document_template;
        let mut d = template.document();
        if !name.trim().is_empty() {
            d.title_page.title = name;
        }
        let initial_cursor = match template {
            scrupulous_studio_doc::DocumentTemplate::Screenplay => d
                .paragraphs
                .iter()
                .find(|paragraph| paragraph.kind == scrupulous_studio_doc::Element::Action)
                .map(|paragraph| (paragraph.id, 0)),
            scrupulous_studio_doc::DocumentTemplate::AcademicWriting => {
                d.paragraphs.first().map(|paragraph| (paragraph.id, 0))
            }
            _ => None,
        };
        self.adopt_new_document(d, initial_cursor);
    }
    pub fn create_new_screenplay(&mut self) -> bool {
        let document = scrupulous_studio_doc::DocumentTemplate::Screenplay.document();
        let initial_cursor = document
            .paragraphs
            .iter()
            .find(|paragraph| paragraph.kind == scrupulous_studio_doc::Element::Action)
            .map(|paragraph| (paragraph.id, 0));
        self.adopt_new_document(document, initial_cursor)
    }
    fn adopt_new_document(
        &mut self,
        document: scrupulous_studio_doc::Document,
        initial_cursor: Option<(Id, usize)>,
    ) -> bool {
        let session = match Session::new(document) {
            Ok(session) => session,
            Err(error) => {
                self.error = Some(error.to_string());
                return false;
            }
        };
        if !self.adopt_session(session) {
            return false;
        }
        if let Some((paragraph, offset)) = initial_cursor {
            self.session.select(paragraph);
            self.pending_cursor = Some((paragraph, offset));
            self.scroll_to = Some(paragraph);
        }
        true
    }
    pub(crate) fn projects(&mut self, ui: &mut egui::Ui) {
        if let Err(e) = self.sync_current() {
            self.error = Some(e);
        }
        ui.horizontal(|ui| {
            ui.heading("Projects");
            if ui.button("Save Projects").clicked() {
                self.file_action = Some(FileAction::SaveProject);
            }
            if ui.button("Open Projects").clicked() {
                self.file_action = Some(FileAction::OpenProject);
            }
            ui.checkbox(&mut self.show_archived, "Show archived");
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(245.0);
                ui.label("ALL PROJECTS");
                let projects = self.library.projects.clone();
                for p in projects
                    .iter()
                    .filter(|p| !p.archived || self.show_archived)
                {
                    ui.label(
                        RichText::new(&p.category)
                            .size(10.0)
                            .color(self.palette().muted),
                    );
                    if ui
                        .selectable_label(
                            self.project_selected == p.id,
                            format!("{}{}", p.name, if p.archived { " (archived)" } else { "" }),
                        )
                        .clicked()
                    {
                        self.project_selected = p.id;
                    }
                }
                ui.add_space(24.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.project_name)
                        .hint_text("Project name")
                        .desired_width(225.0),
                );
                if ui.button("New Project").clicked() {
                    let name = std::mem::take(&mut self.project_name);
                    self.create_project(name);
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_min_width((ui.available_width() - 10.0).max(350.0));
                if let Some(p) = self
                    .library
                    .projects
                    .iter()
                    .find(|p| p.id == self.project_selected)
                    .cloned()
                {
                    let mut name = p.name.clone();
                    let mut category = p.category.clone();
                    ui.horizontal(|ui| {
                        ui.label("Project");
                        ui.text_edit_singleline(&mut name);
                        ui.label("Category");
                        ui.text_edit_singleline(&mut category);
                    });
                    if (name != p.name || category != p.category)
                        && !name.trim().is_empty()
                        && let Some(p) = self.library.projects.iter_mut().find(|v| v.id == p.id)
                    {
                        p.name = name;
                        p.category = category;
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(if p.archived {
                                "Restore Project"
                            } else {
                                "Archive Project"
                            })
                            .clicked()
                            && let Some(p) = self.library.projects.iter_mut().find(|v| v.id == p.id)
                        {
                            p.archived = !p.archived;
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.document_name)
                                .hint_text("New script title")
                                .desired_width(220.0),
                        );
                        egui::ComboBox::from_id_salt("new-doc-kind")
                            .selected_text(self.new_document_template.label())
                            .show_ui(ui, |ui| {
                                for template in scrupulous_studio_doc::DocumentTemplate::ALL {
                                    ui.selectable_value(
                                        &mut self.new_document_template,
                                        template,
                                        template.label(),
                                    );
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        if ui.button("New Document").clicked() {
                            let name = std::mem::take(&mut self.document_name);
                            self.create_script(name);
                        }
                        if ui.button("Import Script").clicked() {
                            self.file_action = Some(FileAction::Open);
                        }
                    });
                    ui.add_space(16.0);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        egui::Grid::new("project-documents")
                            .striped(true)
                            .spacing(Vec2::new(25.0, 15.0))
                            .show(ui, |ui| {
                                for label in
                                    ["Title", "Type", "Pages", "Author", "Comments", "Action"]
                                {
                                    ui.label(RichText::new(label).strong());
                                }
                                ui.end_row();
                                for d in &p.documents {
                                    if ui.link(&d.title).clicked() {
                                        self.open_script(p.id, d.id);
                                    }
                                    ui.label(format!("{:?}", d.document.kind));
                                    ui.label(
                                        scrupulous_studio_layout::paginate(&d.document)
                                            .pages
                                            .len()
                                            .to_string(),
                                    );
                                    ui.label(&d.document.title_page.author);
                                    ui.label(
                                        d.document
                                            .notes
                                            .iter()
                                            .filter(|n| !n.resolved)
                                            .count()
                                            .to_string(),
                                    );
                                    if ui.small_button("Duplicate").clicked() {
                                        let mut s = Session::new(d.document.as_ref().clone());
                                        if let Ok(s) = s.as_mut() {
                                            s.document.title_page.title =
                                                format!("{} copy", d.title);
                                        }
                                        if let Ok(s) = s {
                                            self.adopt_session(s);
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                    if p.documents.is_empty() {
                        ui.label("Create or import a script to start this project.");
                    }
                }
            });
        });
    }
}
