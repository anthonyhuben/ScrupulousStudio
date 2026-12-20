use scrupulous_studio_ui::{DocumentTheme, IndexCardMode, ScriptApp, View};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().ok_or(
        "Usage: snapshot OUTPUT.png [blank|blank-dark|home|projects|schedule|write|pages|board|cards|reports|storage-bins|pitch-deck|pitch-deck-dark|dark] [WIDTH HEIGHT] [retina]",
    )?;
    let mode = args.get(1).map(String::as_str).unwrap_or("write");
    let session = if mode.starts_with("pitch-deck") {
        let mut document = scrupulous_studio_doc::Document::new_pitch_deck();
        document.title_page.title = "The Last Train — Pitch Deck".into();
        if let Some(deck) = document.pitch_deck.as_mut() {
            deck.slides[0].title = "The Last Train".into();
            deck.slides[0].body = "A daughter returns to an empty station with a letter, a broken promise, and one last chance to say goodbye.".into();
            deck.slides
                .push(scrupulous_studio_doc::PitchDeckSlide::structure_beat(2));
            deck.slides[1].title = "The world of the story".into();
            deck.slides
                .push(scrupulous_studio_doc::PitchDeckSlide::panel(3));
            deck.slides[2].title = "A story about finding the way home".into();
            deck.next_id = 4;
        }
        scrupulous_studio_engine::Session::new(document)?
    } else if mode.starts_with("blank") || mode.starts_with("title") || mode.starts_with("elements")
    {
        scrupulous_studio_engine::Session::blank()
    } else {
        scrupulous_studio_engine::Session::sample()?
    };
    let session = if let Some(path) = args.iter().find_map(|s| s.strip_prefix("--document=")) {
        scrupulous_studio_engine::Session::open(std::path::Path::new(path))?
    } else {
        session
    };
    let mut app = if mode.starts_with("welcome") {
        ScriptApp::without_document()
    } else {
        ScriptApp::new(session)
    };
    app.view = match args.get(1).map(String::as_str) {
        Some("home") => View::Home,
        Some("welcome" | "welcome-dark") => View::Home,
        Some("projects") => View::Projects,
        Some("schedule") => View::Schedule,
        Some("pages") => View::Pages,
        Some("board") => View::Board,
        Some("cards") => View::Cards,
        Some("reports") => View::Reports,
        Some("title" | "title-dark") => View::TitlePage,
        _ => View::Writing,
    };
    if mode.starts_with("storage-bins") {
        app.view = View::Pages;
        app.inspector_tab = 4;
        app.zoom = 0.78;
        let source = app
            .session
            .document
            .paragraphs
            .iter()
            .enumerate()
            .find(|(_, paragraph)| {
                paragraph.kind == scrupulous_studio_doc::Element::Character
                    && paragraph.text.trim() == "BRANCH"
            })
            .and_then(|(index, cue)| {
                app.session
                    .document
                    .paragraphs
                    .get(index + 1)
                    .filter(|paragraph| paragraph.kind == scrupulous_studio_doc::Element::Dialogue)
                    .map(|dialogue| (cue.id, dialogue.id, dialogue.text.chars().count()))
            });

        app.command(scrupulous_studio_engine::Command::EditStorageBins {
            edit: scrupulous_studio_engine::StorageBinEdit::CreateTodo,
        });
        let todo_id = app.session.document.storage_bins.first().map(|bin| bin.id);
        if let Some(todo_id) = todo_id {
            for text in [
                "Plant the storm clue before the reveal",
                "Check Leaf’s arc in the final scene",
            ] {
                app.command(scrupulous_studio_engine::Command::EditStorageBins {
                    edit: scrupulous_studio_engine::StorageBinEdit::AddTodoItem {
                        id: todo_id,
                        text: text.into(),
                    },
                });
            }
            app.command(scrupulous_studio_engine::Command::EditStorageBins {
                edit: scrupulous_studio_engine::StorageBinEdit::SetTodoDone {
                    id: todo_id,
                    item: 0,
                    done: true,
                },
            });
        }
        app.command(scrupulous_studio_engine::Command::EditStorageBins {
            edit: scrupulous_studio_engine::StorageBinEdit::CreateNote,
        });
        let note_id = app.session.document.storage_bins.first().map(|bin| bin.id);
        if let Some(note_id) = note_id {
            app.command(scrupulous_studio_engine::Command::EditStorageBins {
                edit: scrupulous_studio_engine::StorageBinEdit::SetNote {
                    id: note_id,
                    text: "Let Branch notice the first hint of the storm before Leaf turns it into a joke.".into(),
                },
            });
        }
        if let (Some((cue, dialogue, dialogue_len)), Some(note_id)) = (source, note_id) {
            app.command(scrupulous_studio_engine::Command::EditStorageBins {
                edit: scrupulous_studio_engine::StorageBinEdit::Store {
                    start: (cue, 0),
                    end: (dialogue, dialogue_len),
                    before: Some(note_id),
                    copy: true,
                },
            });
        }
        app.session.checkpoint();
    }
    if mode.starts_with("pitch-deck") {
        app.view = View::Pages;
        app.native_menu = true;
    } else if mode.starts_with("themes") {
        app.view = View::Pages;
        app.themes_open = true;
    } else if mode.starts_with("title") {
        app.view = View::TitlePage;
    } else if mode.starts_with("board") {
        app.view = View::Board;
    } else if mode.starts_with("scene-mapping") {
        app.view = View::SceneMapping;
    } else if mode.starts_with("cards") {
        app.view = View::Cards;
        if mode.contains("summary") {
            app.card_mode = IndexCardMode::Summary;
        }
    } else if mode.starts_with("pages") {
        app.view = View::Pages;
    }
    if mode.contains("break") {
        app.zoom = 0.5;
    }
    app.show_invisibles = args.iter().any(|arg| arg == "--invisibles");
    if args.iter().any(|arg| arg == "--split") {
        app.split_view = scrupulous_studio_ui::SplitView::Vertical;
    }
    // An explicit visual fixture; the user's sample document has no saved beats.
    if mode.starts_with("board-demo") {
        for (n, (title, body, color)) in [
            ("Branch confronts Leaf", "In a sun-dappled clearing, Branch tries to reason with Leaf about his obsession with carrion.", [175, 151, 228]),
            ("True to his roots", "Leaf defends the family tradition. Branch sees that his friend's roots are rotting.", [255, 255, 255]),
            ("A tempting distraction", "A deer collapses nearby. Leaf drags it over, ignoring Branch's warning.", [148, 193, 107]),
            ("Something in the air", "At sunset, the scent of skunk draws Leaf into the underbrush.", [101, 167, 231]),
            ("The final warning", "Branch begs Leaf to listen to reason. Leaf raises the skunk in a toast to his roots.", [255, 255, 255]),
            ("Turning over a new leaf", "One enormous bite. Leaf's bark blackens and his leaves begin to fall.", [148, 193, 107]),
        ].into_iter().enumerate() {
            app.command(scrupulous_studio_engine::Command::AddBeat {
                title: title.into(), body: body.into(), color: scrupulous_studio_doc::Color(color[0], color[1], color[2]),
                x: 32.0 + (n % 3) as f32 * 320.0, y: 64.0 + (n / 3) as f32 * 192.0,
            });
        }
        app.session.checkpoint();
    }
    if mode.starts_with("scene-mapping-demo") {
        for (scene, (intention, obstacle, reaction)) in
            app.session.document.index_cards().iter().zip([
                (
                    "Mira wants to catch the last train and return her father's letter.",
                    "The station is locked. The night guard refuses to let her through.",
                    "She offers to help the guard repair his radio in exchange for access.",
                ),
                (
                    "Mira needs the guard to trust her before the train arrives.",
                    "The radio's battery is dead, and the letter reveals why she left.",
                    "She reads the letter aloud and uses her phone to call the dispatcher.",
                ),
                (
                    "Mira wants one more chance to say goodbye.",
                    "The train is already leaving. Her father stays behind the glass.",
                    "She holds the letter against the window. He nods, and she lets the train go.",
                ),
            ])
        {
            app.command(scrupulous_studio_engine::Command::SetSceneMapping {
                scene: scene.id,
                mapping: scrupulous_studio_doc::SceneMapping {
                    intention: intention.into(),
                    obstacle: obstacle.into(),
                    reaction: reaction.into(),
                    ..Default::default()
                },
            });
        }
        app.session.checkpoint();
    }
    if mode.contains("outline-demo") {
        app.command(scrupulous_studio_engine::Command::Insert {
            after: None,
            kind: scrupulous_studio_doc::Element::Section,
            text: "ACT I - ROOTS".into(),
        });
        let scenes = app.session.document.scenes();
        if let Some(s) = scenes.get(1) {
            app.command(scrupulous_studio_engine::Command::Insert {
                after: Some(s.id),
                kind: scrupulous_studio_doc::Element::Section,
                text: "ACT II - ROT".into(),
            });
        }
        if let Some(s1) = scenes.first() {
            app.command(scrupulous_studio_engine::Command::AddBeat {
                title: "Opening Image".into(),
                body: "Branch warns Leaf".into(),
                color: scrupulous_studio_doc::Color(212, 154, 36),
                x: 0.0,
                y: 0.0,
            });
            if let Some(b) = app.session.document.beats.last_mut() {
                b.scene = Some(s1.id);
            }
        }
        if let Some(s2) = scenes.get(1) {
            app.command(scrupulous_studio_engine::Command::AddBeat {
                title: "Inciting Incident".into(),
                body: "Leaf defends his feast".into(),
                color: scrupulous_studio_doc::Color(217, 54, 85),
                x: 0.0,
                y: 0.0,
            });
            if let Some(b) = app.session.document.beats.last_mut() {
                b.scene = Some(s2.id);
            }
        }
        app.session.checkpoint();
    }
    if mode.ends_with("dark-light-page") || mode == "themes" {
        app.theme_mode = scrupulous_studio_ui::ThemeMode::DarkWithLightPage;
        app.dark = true;
    } else if mode.ends_with("dark") {
        app.theme_mode = scrupulous_studio_ui::ThemeMode::Dark;
        app.dark = true;
    } else {
        app.theme_mode = scrupulous_studio_ui::ThemeMode::Light;
        app.dark = false;
    }
    if let Some(name) = args.iter().find_map(|s| s.strip_prefix("--theme=")) {
        app.document_theme = DocumentTheme::ALL
            .into_iter()
            .find(|theme| theme.label().to_lowercase().replace(' ', "-") == name)
            .ok_or("Unknown document theme")?;
        if !app.document_theme.matches_appearance(app.theme_mode) {
            return Err("Document theme does not match app appearance".into());
        }
    }
    if mode.starts_with("elements") {
        app.elements_preview_tab(if mode.contains("font") {
            1
        } else if mode.contains("paragraph") {
            2
        } else {
            0
        });
    }
    if mode.starts_with("smart") {
        app.smart_types_preview_tab(mode.contains("options"));
    }
    if mode.starts_with("writer-preferences") {
        let section = args
            .iter()
            .find_map(|arg| arg.strip_prefix("--preferences-section="))
            .map(str::parse::<usize>)
            .transpose()?
            .unwrap_or(0);
        app.writer_preferences_preview_section(section);
        if mode.contains("uncensored") {
            app.writer_preferences_preview_uncensored_confirmation();
        }
    }
    if mode.starts_with("pdf-export") {
        app.open_pdf_export_options();
    }
    if mode.starts_with("proofreading") {
        if mode.contains("demo") {
            let paragraph = app.session.selected;
            app.command(scrupulous_studio_engine::Command::SetText {
                id: paragraph,
                text: "A charcter waits beside the window. She checks teh clock, then opens the the door.".into(),
            });
        }
        app.next_proofing_issue();
    }
    if mode.starts_with("names") {
        app.open_names_database(&egui::Context::default());
    }
    if mode.starts_with("gender") {
        app.open_gender_analysis();
    }
    if mode.starts_with("rename") {
        app.rename_character_preview("Maya");
    }
    if mode.starts_with("typewriter") {
        app.toggle_typewriter();
        if mode.contains("settings") {
            app.typewriter_settings_open = true;
        }
    }
    if mode.starts_with("appearances") {
        if mode.contains("types") {
            app.appearance_types_preview();
        } else {
            app.open_appearance_map();
        }
    }
    if app.view == View::Schedule {
        let rows = app
            .session
            .document
            .scenes()
            .into_iter()
            .map(|s| scrupulous_studio_doc::ScheduleEntry::Scene {
                scene: s.id,
                day: 1,
                minutes: 30,
            })
            .collect();
        app.command(scrupulous_studio_engine::Command::SetSchedule { rows });
    }
    if mode.contains("header-footer") {
        app.open_header_footer();
        if mode.contains("options") {
            app.header_footer_tab = 2;
        } else if mode.contains("tab-footer") {
            app.header_footer_tab = 1;
        } else {
            app.header_footer_tab = 0;
        }
    }
    if mode.starts_with("revisions") || mode.starts_with("numbers") {
        app.view = View::Pages;
        if mode.contains("dialog") {
            app.run_menu_action(
                scrupulous_studio_ui::MenuAction::Production(if mode.starts_with("numbers") {
                    scrupulous_studio_ui::ProductionAction::SceneNumbers
                } else {
                    scrupulous_studio_ui::ProductionAction::Revisions
                }),
                &egui::Context::default(),
            );
        }
    }
    let w = args
        .get(2)
        .map(|s| s.parse::<u32>())
        .transpose()?
        .unwrap_or(1410);
    let h = args
        .get(3)
        .map(|s| s.parse::<u32>())
        .transpose()?
        .unwrap_or(861);
    if mode.starts_with("storage-bins") {
        scrupulous_studio_ui::snapshot::render_storage_bins_guide(
            &mut app,
            std::path::Path::new(path),
            [w, h],
            args.iter().any(|s| s == "retina"),
        )
    } else {
        scrupulous_studio_ui::snapshot::render_sized_with_overlay(
            &mut app,
            std::path::Path::new(path),
            [w, h],
            args.iter().any(|s| s == "retina"),
            |app, ctx| {
                // Select the palette as the picker does so Studio colors reach the toolbar and Inspector.
                if app.themes_open && ctx.cumulative_frame_nr() == 0 {
                    app.set_document_theme(ctx, app.document_theme);
                }
            },
        )
    }
}
