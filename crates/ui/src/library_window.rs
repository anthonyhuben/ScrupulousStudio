//! Bundled documents available from the Library window.
use crate::ScriptApp;
use scrupulous_studio_engine::Session;
use std::path::Path;

struct LibraryEntry {
    title: &'static str,
    author: &'static str,
    year: &'static str,
    form: &'static str,
    description: &'static str,
    credit: &'static str,
    filename: &'static str,
    bytes: &'static [u8],
}

// Keep the catalog independent of the filesystem at runtime, including on the web.
const ENTRIES: &[LibraryEntry] = &[
    LibraryEntry {
        title: "His Girl Friday",
        author: "Charles Lederer",
        year: "1939",
        form: "Screenplay",
        description: "A newspaper editor tries to keep his star reporter from leaving the newsroom.",
        credit: "Shooting draft based on The Front Page by Ben Hecht and Charles MacArthur. Source contains a missing-page marker.",
        filename: "his-girl-friday.scrupulous",
        bytes: include_bytes!("../../../library/screenplays/his-girl-friday.scrupulous"),
    },
    LibraryEntry {
        title: "Meet John Doe",
        author: "Robert Riskin",
        year: "1941",
        form: "Screenplay",
        description: "A fabricated letter creates a national sensation and draws a reporter into a growing movement.",
        credit: "Based on a story by Richard Connell and Robert Presnell. Source from IMSDb.",
        filename: "meet-john-doe.scrupulous",
        bytes: include_bytes!("../../../library/screenplays/meet-john-doe.scrupulous"),
    },
    LibraryEntry {
        title: "The Stranger",
        author: "Anthony Veiller",
        year: "1946",
        form: "Screenplay",
        description: "An investigator follows a fugitive to a small Connecticut town.",
        credit: "Adapted by Victor Trivas and Decla Dunning from a story by Trivas. The shooting script retains alternate pages and setup numbers.",
        filename: "the-stranger.scrupulous",
        bytes: include_bytes!("../../../library/screenplays/the-stranger.scrupulous"),
    },
    LibraryEntry {
        title: "Alice’s Adventures in Wonderland",
        author: "Lewis Carroll",
        year: "1865",
        form: "Novel",
        description: "Alice follows a White Rabbit into a world of curious creatures and impossible events.",
        credit: "Text from Project Gutenberg. Chapter headings, verse, and italic emphasis are retained. Illustrations are omitted.",
        filename: "alices-adventures-in-wonderland.scrupulous",
        bytes: include_bytes!("../../../library/novels/alices-adventures-in-wonderland.scrupulous"),
    },
    LibraryEntry {
        title: "Moby-Dick, or The Whale",
        author: "Herman Melville",
        year: "1851",
        form: "Novel",
        description: "Ishmael recounts the voyage of the Pequod and Captain Ahab’s pursuit of the white whale.",
        credit: "Text from Project Gutenberg. Includes the etymology, extracts, 135 chapters, and epilogue.",
        filename: "moby-dick-or-the-whale.scrupulous",
        bytes: include_bytes!("../../../library/novels/moby-dick-or-the-whale.scrupulous"),
    },
    LibraryEntry {
        title: "The Wonderful Wizard of Oz",
        author: "L. Frank Baum",
        year: "1900",
        form: "Novel",
        description: "Dorothy and her friends travel through Oz in search of the great Wizard.",
        credit: "Text from Project Gutenberg. Includes the dedication, introduction, and 24 chapters. Illustrations are omitted.",
        filename: "the-wonderful-wizard-of-oz.scrupulous",
        bytes: include_bytes!("../../../library/novels/the-wonderful-wizard-of-oz.scrupulous"),
    },
    LibraryEntry {
        title: "Little Women; Or, Meg, Jo, Beth, and Amy",
        author: "Louisa May Alcott",
        year: "1868–1869",
        form: "Novel",
        description: "The four March sisters grow up together, facing the joys and hardships of family life.",
        credit: "Text from Project Gutenberg. Includes both parts, all 47 chapters, and embedded verse and letters. Illustrations are omitted.",
        filename: "little-women.scrupulous",
        bytes: include_bytes!("../../../library/novels/little-women.scrupulous"),
    },
    LibraryEntry {
        title: "The Count of Monte Cristo",
        author: "Alexandre Dumas and Auguste Maquet",
        year: "1844–1846",
        form: "Novel",
        description: "Edmond Dantès escapes imprisonment and returns under a new identity to pursue those who betrayed him.",
        credit: "Text from Project Gutenberg. Includes five volumes, 117 chapters, and footnotes. Illustrations are omitted.",
        filename: "the-count-of-monte-cristo.scrupulous",
        bytes: include_bytes!("../../../library/novels/the-count-of-monte-cristo.scrupulous"),
    },
];

#[derive(Default)]
pub(crate) struct LibraryWindow {
    query: String,
    form: String,
    selected: usize,
}

impl LibraryEntry {
    fn matches(&self, query: &str, form: &str) -> bool {
        (form.is_empty() || self.form == form)
            && (query.is_empty()
                || [self.title, self.author, self.year, self.form]
                    .iter()
                    .any(|field| field.to_lowercase().contains(query)))
    }

    fn session(&self) -> Result<Session, String> {
        let document = scrupulous_switcher::decode(Path::new(self.filename), self.bytes)
            .map_err(|error| error.to_string())?;
        Session::new(document).map_err(|error| error.to_string())
    }
}

impl ScriptApp {
    fn open_library_entry(&mut self, index: usize) -> bool {
        let Some(entry) = ENTRIES.get(index) else {
            return false;
        };
        let session = match entry.session() {
            Ok(session) => session,
            Err(error) => {
                self.error = Some(format!("Could not open {} — {error}", entry.title));
                return false;
            }
        };
        if !self
            .library
            .projects
            .iter()
            .any(|project| project.id == self.project_selected)
        {
            if let Some(project) = self
                .library
                .projects
                .iter()
                .find(|project| !project.archived)
            {
                self.project_selected = project.id;
            } else {
                self.create_project("Library".into());
            }
        }
        // The session has no file path, so saving cannot overwrite the bundled original.
        if self.adopt_session(session) {
            self.status = format!("Opened {} from Library", entry.title);
            true
        } else {
            false
        }
    }

    pub(crate) fn library_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.library_window.take() else {
            return;
        };
        let palette = self.palette();
        let mut open = true;
        let mut open_entry = None;
        egui::Window::new("Library")
            .open(&mut open)
            .default_size([720.0, 460.0])
            .min_size([320.0, 260.0])
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Public domain collection").strong());
                ui.label(
                    egui::RichText::new(
                        "Open a copy in your workspace. Rights may vary by jurisdiction.",
                    )
                    .color(palette.muted),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.query)
                        .hint_text("Search titles, authors, or years")
                        .desired_width(f32::INFINITY),
                );
                let mut forms: Vec<_> = ENTRIES.iter().map(|entry| entry.form).collect();
                forms.sort_unstable();
                forms.dedup();
                ui.horizontal(|ui| {
                    ui.label("Form");
                    egui::ComboBox::from_id_salt("library-form")
                        .selected_text(if state.form.is_empty() {
                            "All forms"
                        } else {
                            &state.form
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.form, String::new(), "All forms");
                            for form in forms {
                                ui.selectable_value(&mut state.form, form.into(), form);
                            }
                        });
                });
                let query = state.query.trim().to_lowercase();
                let visible: Vec<_> = ENTRIES
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.matches(&query, &state.form))
                    .map(|(index, _)| index)
                    .collect();
                if !visible.contains(&state.selected) {
                    if let Some(&first) = visible.first() {
                        state.selected = first;
                    }
                }
                ui.separator();
                if visible.is_empty() {
                    ui.label("No documents match your search.");
                    if ui.button("Clear search and filters").clicked() {
                        state.query.clear();
                        state.form.clear();
                    }
                    return;
                }
                let wide = ui.available_width() >= 560.0;
                // In narrow windows the details appear beneath the list.
                if wide {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(225.0);
                            egui::ScrollArea::vertical()
                                .id_salt("library-list-wide")
                                .max_height(300.0)
                                .show(ui, |ui| {
                                    library_list(ui, &visible, &mut state, &mut open_entry)
                                });
                        });
                        ui.separator();
                        ui.vertical(|ui| library_details(ui, state.selected, &mut open_entry));
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("library-list-narrow")
                        .max_height(130.0)
                        .show(ui, |ui| {
                            library_list(ui, &visible, &mut state, &mut open_entry)
                        });
                    ui.separator();
                    library_details(ui, state.selected, &mut open_entry);
                }
            });
        if let Some(index) = open_entry
            && self.open_library_entry(index)
        {
            return;
        }
        if open {
            self.library_window = Some(state);
        }
    }
}

fn library_list(
    ui: &mut egui::Ui,
    visible: &[usize],
    state: &mut LibraryWindow,
    open: &mut Option<usize>,
) {
    for &index in visible {
        let entry = &ENTRIES[index];
        let response = ui.selectable_label(
            state.selected == index,
            format!("{}\n{} · {}", entry.title, entry.author, entry.year),
        );
        if response.clicked() {
            state.selected = index;
        }
        if response.double_clicked() {
            *open = Some(index);
        }
    }
}

fn library_details(ui: &mut egui::Ui, index: usize, open: &mut Option<usize>) {
    let entry = &ENTRIES[index];
    ui.heading(entry.title);
    ui.label(format!(
        "{} · {} · {}",
        entry.author, entry.year, entry.form
    ));
    ui.add_space(6.0);
    ui.label(entry.description);
    ui.add_space(6.0);
    ui.label(entry.credit);
    ui.add_space(10.0);
    if ui.button("Open document").clicked() {
        *open = Some(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_entries_open_as_unsaved_documents() {
        for entry in ENTRIES {
            let session = entry.session().unwrap();
            assert_eq!(session.document.title_page.title, entry.title);
            match entry.form {
                "Screenplay" => assert!(session.document.kind.is_screenplay()),
                "Novel" => assert!(session.document.kind.is_novel()),
                _ => panic!("Unexpected library form"),
            }
            assert!(!session.document.paragraphs.is_empty());
            assert!(session.path.is_none());
        }
    }

    #[test]
    fn alice_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "Lewis Carroll")
            .unwrap()
            .session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "Lewis Carroll");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                .count(),
            12
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn moby_dick_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "Herman Melville")
            .unwrap()
            .session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "Herman Melville");
        let chapters: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(chapters.len(), 138);
        assert!(chapters[0].starts_with("ETYMOLOGY."));
        assert!(chapters[137].eq_ignore_ascii_case("Epilogue"));
        for (number, chapter) in chapters[2..137].iter().enumerate() {
            assert!(chapter.starts_with(&format!("CHAPTER {}.", number + 1)));
        }
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
    }

    #[test]
    fn wizard_of_oz_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "L. Frank Baum")
            .unwrap()
            .session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "L. Frank Baum");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Subtitle"))
                .count(),
            24
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Dedication"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
    }

    #[test]
    fn little_women_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.author == "Louisa May Alcott")
            .unwrap()
            .session()
            .unwrap()
            .document;
        assert_eq!(document.title_page.author, "Louisa May Alcott");
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                .count(),
            47
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Part Heading"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.definition.as_deref() == Some("Poetry / Verse"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn monte_cristo_retains_novel_structure() {
        let document = ENTRIES
            .iter()
            .find(|entry| entry.title == "The Count of Monte Cristo")
            .unwrap()
            .session()
            .unwrap()
            .document;
        assert_eq!(
            document.title_page.author,
            "Alexandre Dumas and Auguste Maquet"
        );
        assert_eq!(
            document
                .paragraphs
                .iter()
                .filter(|p| p.definition.as_deref() == Some("Chapter Title"))
                .count(),
            117
        );
        assert!(document.paragraphs.iter().any(|p| p.text == "FOOTNOTES:"));
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| p.text.starts_with("[30]"))
        );
        assert!(
            document
                .paragraphs
                .iter()
                .any(|p| !p.style_ranges.is_empty())
        );
    }

    #[test]
    fn catalog_search_filters_by_form_and_author() {
        assert!(ENTRIES[0].matches("lederer", "Screenplay"));
        assert!(!ENTRIES[0].matches("lederer", "Novel"));
        assert!(!ENTRIES[0].matches("riskin", ""));
    }

    #[test]
    fn opening_a_library_copy_preserves_the_existing_document() {
        let mut app = ScriptApp::without_document();
        let ctx = egui::Context::default();
        assert!(
            app.menu_action_state(crate::MenuAction::Library, &ctx)
                .enabled
        );
        assert!(app.open_library_entry(0));
        let first = app.active_document;
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(1));
        assert_ne!(first, app.active_document);
        assert_eq!(app.session.document.title_page.title, ENTRIES[1].title);
        assert!(app.library.projects.iter().any(|project| {
            project
                .documents
                .iter()
                .any(|document| document.id == first && document.title == ENTRIES[0].title)
        }));
        assert!(app.open_library_entry(3));
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(4));
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(5));
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(6));
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.open_library_entry(7));
        assert!(app.session.document.kind.is_novel());
        assert!(app.session.path.is_none());
        assert!(app.unsaved());
    }

    #[test]
    fn library_menu_state_tracks_the_window() {
        let mut app = ScriptApp::without_document();
        let ctx = egui::Context::default();
        let before = app.menu_sync_hash(&ctx, false);
        app.run_menu_action(crate::MenuAction::Library, &ctx);
        assert!(
            app.menu_action_state(crate::MenuAction::Library, &ctx)
                .checked
        );
        assert_ne!(before, app.menu_sync_hash(&ctx, false));
        app.run_menu_action(crate::MenuAction::Library, &ctx);
        assert!(
            !app.menu_action_state(crate::MenuAction::Library, &ctx)
                .checked
        );
    }
}
