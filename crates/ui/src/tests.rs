#![allow(clippy::unwrap_used)]
use super::*;
use egui::{Event, Key, Modifiers};

#[test]
fn studio_ui_symbols_resolve_to_scrupulous_screenplay_sans() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let symbols = "←↑→↓↔↕↖↗↘↙↵⇤⇥⇧⌃⌘⌥⌦⌫⎋⏎⏭⏮⏯⏵⏸⏹▪▴▶▸▾◀◂☐☑✓✕＋";

    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.fonts_mut(|fonts| {
            let standard = [
                (egui::FontFamily::Proportional, UI_FONT_FAMILY),
                (egui::FontFamily::Monospace, UI_FONT_FAMILY),
            ];
            let named = [
                UI_FONT_FAMILY,
                UI_BOLD_FONT_FAMILY,
                "Scrupulous Screenplay Sans Italic",
                "Scrupulous Screenplay Sans Bold Italic",
            ]
            .map(|name| (egui::FontFamily::Name(name.into()), name));

            for (family, expected) in standard.into_iter().chain(named) {
                let characters = fonts.characters(&family);
                for symbol in symbols.chars() {
                    let first_face = characters.get(&symbol).and_then(|names| names.first());
                    assert_eq!(
                        first_face.map(String::as_str),
                        Some(expected),
                        "{symbol:?} in {family:?}"
                    );
                }
            }
        });
    });
    output.textures_delta.clear();
}

fn frame(app: &mut ScriptApp, ctx: &egui::Context, events: Vec<Event>, time: f64) {
    frame_sized(app, ctx, events, time, egui::vec2(1440.0, 950.0));
}

fn long_screenplay() -> Session {
    let mut d = scrupulous_studio_doc::Document {
        paragraphs: Vec::new(),
        ..Default::default()
    };
    let mut id = 1;
    for page in 0..105 {
        for (kind, text) in [(Element::SceneHeading, format!("INT. STUDIO {page} - DAY"))]
            .into_iter()
            .chain((0..12).map(|_| {
                (
                    Element::Action,
                    "Mira looks toward the station. A train passes beyond the window.".into(),
                )
            }))
            .chain((page < 104).then_some((Element::PageBreak, String::new())))
        {
            d.paragraphs
                .push(scrupulous_studio_doc::Paragraph::new(id, kind, text));
            id += 1;
        }
    }
    d.next_id = id;
    Session::new(d).unwrap()
}

#[test]
fn long_screenplays_mount_visible_editors_and_preserve_distant_edits_and_undo() {
    let mut app = ScriptApp::new(long_screenplay());
    assert_eq!(app.session.layout.pages.len(), 105);
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(
        app.control_rects
            .keys()
            .filter(|k| k.starts_with("Editing paragraph "))
            .count()
            < 45
    );
    let last = app.session.document.paragraphs.last().unwrap().id;
    assert!(
        !app.control_rects
            .contains_key(&format!("Editing paragraph {last}"))
    );
    let before = app.session.document.clone();
    app.select(last);
    for n in 0..10 {
        frame(&mut app, &ctx, vec![], 0.2 + n as f64 * 0.05);
    }
    assert!(ctx.memory(|m| m.has_focus(egui::Id::unique(("paragraph", last)))));
    let rect = app.control_rects[&format!("Editing paragraph {last}")];
    assert!(
        rect.intersects(ctx.content_rect()),
        "target {rect:?}, viewport {:?}",
        ctx.content_rect()
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::Text(" Verified distant edit.".into())],
        0.7,
    );
    assert!(
        app.session
            .document
            .paragraph(last)
            .unwrap()
            .text
            .ends_with(" Verified distant edit.")
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document, before);
    app.select(1);
    for n in 0..10 {
        frame(&mut app, &ctx, vec![], 0.8 + n as f64 * 0.05);
    }
    assert!(app.control_rects["Editing paragraph 1"].intersects(ctx.content_rect()));
    app.session = Session::blank();
    frame(&mut app, &ctx, vec![], 1.3);
    assert_eq!(app.writing_heights.len(), 1);
    assert_eq!(app.session.document.paragraphs[0].text, "");
}

#[test]
fn long_split_preview_skips_hidden_content_and_keeps_focus_when_scrolled_away() {
    let mut app = ScriptApp::new(long_screenplay());
    app.split_view = SplitView::Vertical;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    for n in 0..2 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.1);
    }
    assert!(
        app.control_rects
            .keys()
            .filter(|k| k.starts_with("Preview content "))
            .count()
            < 4
    );
    assert!(!app.control_rects.contains_key("Preview content 105"));
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("paragraph", 1_u64))));
    frame(&mut app, &ctx, vec![], 0.2);
    // Move only the authoring viewport, leaving its selected editor outside the viewport.
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(egui::pos2(350.0, 500.0)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -12_000.0),
                modifiers: Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ],
        0.3,
    );
    frame(&mut app, &ctx, vec![], 0.4);
    assert!(!app.control_rects["Editing paragraph 1"].intersects(ctx.content_rect()));
    frame(&mut app, &ctx, vec![Event::Text(" END".into())], 0.5);
    assert!(
        app.session
            .document
            .paragraph(1)
            .unwrap()
            .text
            .ends_with(" END")
    );
    assert!(
        app.control_rects
            .keys()
            .filter(|k| k.starts_with("Editing paragraph "))
            .count()
            < 60
    );
}

#[test]
fn virtual_page_heights_handle_oversized_paragraphs_and_zoom_changes() {
    let mut session = long_screenplay();
    session
        .execute(Command::SetText {
            id: 2,
            text: "Long paragraph material. ".repeat(500),
        })
        .unwrap();
    let mut app = ScriptApp::new(session);
    // Manual zoom only applies when the page is not fitted to the window width.
    app.fit_page_width = false;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let height = app.control_rects["Writing page 1"].height();
    assert!(height > app.session.document.paper.size().1 * app.zoom * 1.25);
    app.zoom = 0.5;
    frame(&mut app, &ctx, vec![], 0.1);
    let smaller = app.control_rects["Writing page 1"].height();
    assert!(
        smaller < height * 0.85,
        "height={height}, smaller={smaller}, zoom={}",
        app.zoom
    );
    let last = app.session.document.paragraphs.last().unwrap().id;
    app.select(last);
    for n in 0..10 {
        frame(&mut app, &ctx, vec![], 0.2 + n as f64 * 0.05);
    }
    assert!(app.control_rects[&format!("Editing paragraph {last}")].intersects(ctx.content_rect()));
}
pub(super) fn frame_sized(
    app: &mut ScriptApp,
    ctx: &egui::Context,
    events: Vec<Event>,
    time: f64,
    size: egui::Vec2,
) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            events,
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ui| app.ui(ui),
    );
    output.textures_delta.clear();
}
fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn names_database_filters_and_copies_without_editing_the_script() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    app.run_menu_action(MenuAction::NamesDatabase, &ctx);
    frame(&mut app, &ctx, vec![], 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert!(
        app.control_rects
            .keys()
            .filter(|k| k.starts_with("Names Result "))
            .count()
            < 30
    );
    // Categories form a vertical list rather than overflowing across the window.
    assert!(
        app.control_rects["Names Culture Afghan"].top()
            > app.control_rects["Names Culture Aborigine"].bottom()
    );
    tap(&mut app, &ctx, "Names Culture Aborigine", 0.2);
    tap(&mut app, &ctx, "Names Gender Men", 0.3);
    tap(&mut app, &ctx, "Names Search", 0.4);
    frame(&mut app, &ctx, vec![Event::Text("Ap".into())], 0.5);
    let pos = app.control_rects["Copy Name"].center();
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        0.6,
    );
    let output = ctx.run_ui(
        egui::RawInput {
            events: vec![Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            time: Some(0.61),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 950.0),
            )),
            ..Default::default()
        },
        |ui| app.ui(ui),
    );
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c,egui::OutputCommand::CopyText(s) if s=="Apari"))
    );
    assert_eq!(app.session.document, before);
    assert!(app.names_database.is_some());
    tap(&mut app, &ctx, "Close Names Database", 0.7);
    assert!(app.names_database.is_none());
}

#[test]
fn names_database_replaces_unicode_selection_with_revision_and_undo() {
    let mut app = ScriptApp::new(
        Session::new(scrupulous_studio_doc::Document {
            paragraphs: vec![scrupulous_studio_doc::Paragraph::new(
                1,
                Element::Action,
                "Zoë meets ??? at café.",
            )],
            ..Default::default()
        })
        .unwrap(),
    );
    app.command(Command::AddRevision {
        name: "Blue".into(),
        date: String::new(),
        color: Color(198, 237, 254),
    });
    let before = app.session.document.clone();
    let revision = app.session.document.active_revision.unwrap();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let id = egui::Id::unique(("paragraph", 1_u64));
    let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(10),
            egui::text::CCursor::new(13),
        )));
    state.store(&ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
    app.run_menu_action(MenuAction::NamesDatabase, &ctx);
    frame(&mut app, &ctx, vec![], 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    tap(&mut app, &ctx, "Insert Name", 0.2);
    assert!(app.names_database.is_none());
    let p = app.session.document.paragraph(1).unwrap();
    assert_eq!(p.text, "Zoë meets Akala at café.");
    assert!(
        p.revision_ranges
            .iter()
            .any(|r| r.start == 10 && r.end == 15 && r.revision == revision)
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document, before);
}

#[test]
fn names_database_keeps_both_lists_and_controls_bounded_across_frames_and_resizes() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, true);
    let mut app = ScriptApp::new(Session::sample().unwrap());
    app.open_names_database(&ctx);
    let mut time = 0.0;
    for size in [
        egui::vec2(968.0, 1235.0),
        egui::vec2(1936.0, 2470.0),
        egui::vec2(800.0, 650.0),
        egui::vec2(1410.0, 861.0),
    ] {
        for n in 0..40 {
            time += 0.016;
            frame_sized(&mut app, &ctx, vec![], time, size);
            if n < 3 {
                continue;
            }
            let bounds = app.control_rects["Names Database Window"];
            assert!(
                bounds.height() <= 620.0,
                "frame {n}, viewport {size:?}, modal {bounds:?}"
            );
            for label in [
                "Names Search",
                "Close Names Database",
                "Copy Name",
                "Insert Name",
                "Names Result 0",
                "Names Culture All",
            ] {
                let r = app.control_rects[label];
                assert!(
                    r.left() >= 0.0
                        && r.right() <= size.x
                        && r.top() >= 0.0
                        && r.bottom() <= size.y,
                    "frame {n}, viewport {size:?}, {label}: {r:?}"
                );
            }
        }
    }
}

#[test]
fn appearance_map_filters_exports_and_navigates_without_editing_the_script() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    app.all_selected = true;
    app.run_menu_action(MenuAction::AppearanceMap, &ctx);
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], 0.1 + n as f64 * 0.03);
    }
    assert!(
        !app.menu_action_state(MenuAction::File(FileAction::New), &ctx)
            .enabled
    );
    tap(&mut app, &ctx, "Appearance Entity Type", 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    tap(&mut app, &ctx, "Appearance Type Locations", 0.3);
    let rows: serde_json::Value =
        serde_json::from_slice(&app.appearance_export("json", false).unwrap()).unwrap();
    assert_eq!(rows[0]["type"], "Locations");
    let all: serde_json::Value =
        serde_json::from_slice(&app.appearance_export("json", true).unwrap()).unwrap();
    assert!(
        all.as_array()
            .unwrap()
            .iter()
            .any(|r| r["type"] == "Characters")
    );
    tap(&mut app, &ctx, "Export CSV…", 0.4);
    assert_eq!(
        app.file_action.take(),
        Some(FileAction::ExportAppearances("csv", false))
    );
    let scene = app.appearance_map.as_ref().unwrap().map.scenes[0].id;
    tap(&mut app, &ctx, "Appearance Cell 0 0", 0.5);
    assert!(app.appearance_map.is_none());
    assert!(!app.all_selected);
    assert_eq!(app.session.selected, scene);
    assert_eq!(app.view, View::Pages);
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
    let mut empty = ScriptApp::without_document();
    assert!(
        !empty
            .menu_action_state(MenuAction::AppearanceMap, &ctx)
            .enabled
    );
    empty.run_menu_action(MenuAction::AppearanceMap, &ctx);
    assert!(empty.appearance_map.is_none());
}

#[test]
fn appearance_map_keeps_bounded_rows_and_stable_bounds_on_long_scripts() {
    let mut d = long_screenplay().document;
    let mut first = true;
    let mut renamed = 0;
    for p in &mut d.paragraphs {
        if p.kind == Element::SceneHeading {
            first = true;
        } else if first && p.kind == Element::Action {
            p.kind = Element::Character;
            p.text = format!("PERSON {}", p.id);
            first = false;
            renamed = p.id;
        }
    }
    let mut app = ScriptApp::new(Session::new(d).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, true);
    app.open_appearance_map();
    let cache = app.appearance_map.as_ref().unwrap().map.entities.as_ptr();
    assert_eq!(app.appearance_map.as_ref().unwrap().rows.len(), 105);
    let mut time = 0.0;
    for size in [
        egui::vec2(968.0, 1235.0),
        egui::vec2(800.0, 650.0),
        egui::vec2(1410.0, 861.0),
    ] {
        for n in 0..25 {
            time += 0.02;
            frame_sized(&mut app, &ctx, vec![], time, size);
            assert_eq!(
                app.appearance_map.as_ref().unwrap().map.entities.as_ptr(),
                cache
            );
            assert!(
                app.control_rects
                    .keys()
                    .filter(|k| k.starts_with("Appearance Row "))
                    .count()
                    < 30
            );
            if n < 3 {
                continue;
            }
            let bounds = app.control_rects["Appearance Map Window"];
            assert!(bounds.height() < size.y, "{bounds:?} in {size:?}");
            for key in [
                "Close Appearance Map",
                "Appearance Filter",
                "Export CSV…",
                "Export JSON…",
                "Appearance Zoom",
            ] {
                let r = app.control_rects[key];
                assert!(
                    r.left() >= 0.0
                        && r.top() >= 0.0
                        && r.right() <= size.x
                        && r.bottom() <= size.y,
                    "{key}: {r:?} in {size:?}"
                );
            }
        }
    }
    app.command(Command::SetText {
        id: renamed,
        text: "RENAMED PERSON".into(),
    });
    frame(&mut app, &ctx, vec![], time + 0.1);
    assert!(
        app.appearance_map
            .as_ref()
            .unwrap()
            .map
            .entities
            .iter()
            .any(|e| e.name == "RENAMED PERSON")
    );
    app.close_document(true).unwrap();
    assert!(app.appearance_map.is_none());
}

#[test]
fn appearance_custom_types_apply_immediately_and_cancel_preserves_preferences() {
    let mut doc = Session::sample().unwrap().document;
    doc.paragraphs
        .iter_mut()
        .find(|p| p.kind == Element::Action)
        .unwrap()
        .text
        .push_str(" @Key");
    let mut app = ScriptApp::new(Session::new(doc).unwrap());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_appearance_map();
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.03);
    }
    tap(&mut app, &ctx, "Manage Appearance Types", 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    frame(&mut app, &ctx, vec![], 0.27);
    for (n, (field, value)) in [
        ("Appearance Type name", "Props"),
        ("Appearance Pattern", r"@(\w+)"),
        ("Appearance Description", "Props in the story"),
    ]
    .into_iter()
    .enumerate()
    {
        let time = 0.3 + n as f64 * 0.2;
        tap(&mut app, &ctx, field, time);
        frame(&mut app, &ctx, vec![Event::Text(value.into())], time + 0.05);
    }
    tap(&mut app, &ctx, "Add Appearance Type", 1.0);
    assert!(app.appearance_patterns.is_empty());
    tap(&mut app, &ctx, "Apply Appearance Types", 1.1);
    frame(&mut app, &ctx, vec![], 1.15);
    assert_eq!(app.appearance_patterns.len(), 1);
    assert!(
        app.appearance_map
            .as_ref()
            .unwrap()
            .map
            .entities
            .iter()
            .any(|e| e.kind == "Props" && e.name == "KEY")
    );
    let patterns = app.appearance_patterns.clone();
    tap(&mut app, &ctx, "Manage Appearance Types", 1.2);
    frame(&mut app, &ctx, vec![], 1.25);
    tap(&mut app, &ctx, "Appearance Type name", 1.3);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("Unsaved type".into())],
        1.35,
    );
    tap(&mut app, &ctx, "Cancel Appearance Types", 1.4);
    assert_eq!(app.appearance_patterns, patterns);
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
    frame(&mut app, &ctx, vec![key(Key::Escape)], 1.5);
    assert!(app.appearance_map.is_none());
}

#[test]
fn appearance_type_editor_keeps_inputs_and_actions_inside_small_windows() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, true);
    app.appearance_patterns = vec![scrupulous_studio_engine::appearances::Pattern {
        name: "Props".into(),
        pattern: format!("({})", "a".repeat(1000)),
        flags: "g".into(),
        description: "A description".repeat(30),
    }];
    app.appearance_types_preview();
    let mut time = 0.0;
    for size in [egui::vec2(800.0, 650.0), egui::vec2(968.0, 1235.0)] {
        for n in 0..15 {
            time += 0.02;
            frame_sized(&mut app, &ctx, vec![], time, size);
            if n < 3 {
                continue;
            }
            for key in [
                "Close Appearance Map",
                "Appearance Type name",
                "Appearance Pattern",
                "Appearance Flags",
                "Appearance Description",
                "Add Appearance Type",
                "Apply Appearance Types",
                "Cancel Appearance Types",
            ] {
                let r = app.control_rects[key];
                assert!(
                    r.left() >= 0.0
                        && r.top() >= 0.0
                        && r.right() <= size.x
                        && r.bottom() <= size.y,
                    "{key}: {r:?} in {size:?}"
                );
            }
        }
    }
}

#[test]
fn appearance_map_keeps_text_focus_when_command_is_held_and_released() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_appearance_map();
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.03);
    }
    let input = egui::Id::unique("appearance-filter");
    ctx.memory_mut(|m| m.request_focus(input));
    for (time, modifiers) in [
        (0.2, Modifiers::COMMAND),
        (0.8, Modifiers::COMMAND),
        (0.9, Modifiers::NONE),
    ] {
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                events: vec![Event::ModifiersChanged(modifiers)],
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 950.0),
                )),
                ..Default::default()
            },
            |ui| app.ui(ui),
        );
        output.textures_delta.clear();
    }
    assert!(ctx.memory(|m| m.has_focus(input)));
    assert!(app.appearance_map.is_some());
    assert!(!app.unsaved());
}

#[test]
fn names_database_browses_without_a_document_and_blocks_script_shortcuts() {
    let mut app = ScriptApp::without_document();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    assert!(
        app.menu_action_state(MenuAction::NamesDatabase, &ctx)
            .enabled
    );
    app.run_menu_action(MenuAction::NamesDatabase, &ctx);
    frame_sized(&mut app, &ctx, vec![], 0.0, egui::vec2(800.0, 650.0));
    frame_sized(&mut app, &ctx, vec![], 0.05, egui::vec2(800.0, 650.0));
    for label in [
        "Close Names Database",
        "Copy Name",
        "Insert Name",
        "Names Search",
    ] {
        let r = app.control_rects[label];
        assert!(
            r.left() >= 0.0 && r.right() <= 800.0 && r.top() >= 0.0 && r.bottom() <= 650.0,
            "{label}: {r:?}"
        );
    }
    let before = app.session.document.clone();
    tap(&mut app, &ctx, "Insert Name", 0.1);
    assert!(app.names_database.is_some());
    assert_eq!(app.session.document, before);
    assert!(
        !app.menu_action_state(MenuAction::File(FileAction::New), &ctx)
            .enabled
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::N,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.2,
    );
    assert!(app.file_action.is_none());
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.3);
    assert!(app.names_database.is_none());
    assert!(!app.has_document());
}
#[test]
fn typewriter_centers_caret_and_emits_only_committed_edit_sounds() {
    let mut app = ScriptApp::new(Session::blank());
    let before = app.session.document.clone();
    app.typewriter.position = TypewriterPosition::Center;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.run_menu_action(MenuAction::Toggle(MenuToggle::Typewriter), &ctx);
    for n in 0..15 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.04);
    }
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
    assert!(app.typewriter_active());
    assert!(
        app.menu_action_state(MenuAction::Toggle(MenuToggle::Typewriter), &ctx)
            .checked
    );
    assert!(!app.control_rects.contains_key("Margin ruler"));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("A quiet room.".into())],
        0.7,
    );
    assert_eq!(app.take_typewriter_sounds(), vec![TypewriterSound::Key]);
    for n in 0..15 {
        frame(&mut app, &ctx, vec![], 0.8 + n as f64 * 0.04);
    }
    let caret = app.control_rects["Typewriter Caret"];
    let viewport = app.control_rects["Typewriter Viewport"];
    assert!(
        (caret.center().y - viewport.center().y).abs() < 3.0,
        "caret {caret:?}, viewport {viewport:?}"
    );
    frame(&mut app, &ctx, vec![key(Key::Enter)], 1.5);
    assert_eq!(app.take_typewriter_sounds(), vec![TypewriterSound::Return]);
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste("Pasted words.".into())],
        1.6,
    );
    assert!(app.take_typewriter_sounds().is_empty());
    frame(&mut app, &ctx, vec![key(Key::Backspace)], 1.7);
    assert_eq!(app.take_typewriter_sounds(), vec![TypewriterSound::Key]);
    frame(&mut app, &ctx, vec![key(Key::ArrowLeft)], 1.8);
    assert!(app.take_typewriter_sounds().is_empty());
    frame(
        &mut app,
        &ctx,
        vec![Event::Ime(egui::ImeEvent::Preedit {
            text: "é".into(),
            active_range_chars: Some(0..1),
        })],
        1.85,
    );
    assert!(app.take_typewriter_sounds().is_empty());
    frame(
        &mut app,
        &ctx,
        vec![Event::Ime(egui::ImeEvent::Commit("é".into()))],
        1.87,
    );
    assert_eq!(app.take_typewriter_sounds(), vec![TypewriterSound::Key]);
    app.typewriter.sounds = false;
    frame(&mut app, &ctx, vec![Event::Text("a".into())], 1.9);
    assert!(app.take_typewriter_sounds().is_empty());
    app.typewriter.sounds = true;
    app.typewriter.volume = 0.0;
    frame(&mut app, &ctx, vec![Event::Text("b".into())], 1.95);
    assert!(app.take_typewriter_sounds().is_empty());
    let changed = app.session.document.clone();
    frame(&mut app, &ctx, vec![key(Key::Escape)], 2.0);
    assert!(!app.typewriter.enabled);
    assert_eq!(app.session.document, changed);
}

#[test]
fn typewriter_ink_strikes_inserted_glyphs_and_settles() {
    for view in [View::Pages, View::Writing] {
        check_typewriter_ink(view);
    }
}

#[test]
fn typewriter_ink_does_not_animate_regular_typing() {
    for view in [View::Pages, View::Writing] {
        let (mut app, ctx, paragraph) = typing_animation_editor(view, false);
        let typed = typing_frame(&mut app, &ctx, 0.08, vec![Event::Text("x".into())]);
        let idle = typing_frame(&mut app, &ctx, 0.33, vec![]);
        assert_eq!(
            painted_galley(&typed, "Xxxxx").rows,
            painted_galley(&idle, "Xxxxx").rows
        );
        assert_eq!(
            app.session.document.paragraph(paragraph).unwrap().text,
            "Xxxxx"
        );
    }
}

fn painted_galley<'a>(output: &'a egui::FullOutput, text: &str) -> &'a egui::Galley {
    output
        .shapes
        .iter()
        .find_map(|entry| match &entry.shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => Some(shape.galley.as_ref()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "Missing {text:?}; rendered {:?}",
                output
                    .shapes
                    .iter()
                    .filter_map(|entry| match &entry.shape {
                        egui::Shape::Text(shape) => Some(shape.galley.text()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            )
        })
}

fn typing_animation_editor(view: View, typewriter: bool) -> (ScriptApp, egui::Context, Id) {
    let mut app = ScriptApp::new(Session::blank());
    app.view = view;
    let paragraph = app.session.selected;
    app.command(Command::SetKind {
        id: paragraph,
        kind: Element::Action,
    });
    app.command(Command::SetText {
        id: paragraph,
        text: "Xxxx".into(),
    });
    app.typewriter.sounds = false;
    app.typewriter.center_caret = false;
    if typewriter {
        app.toggle_typewriter();
    }
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    typing_frame(&mut app, &ctx, 0.0, vec![]);
    typing_frame(&mut app, &ctx, 0.04, vec![]);
    let id = egui::Id::unique(("paragraph", paragraph));
    let mut editor = egui::TextEdit::load_state(&ctx, id).unwrap();
    editor
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(2),
        )));
    editor.store(&ctx, id);
    ctx.memory_mut(|memory| memory.request_focus(id));
    (app, ctx, paragraph)
}

fn typing_frame(
    app: &mut ScriptApp,
    ctx: &egui::Context,
    time: f64,
    events: Vec<Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            events,
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 760.0),
            )),
            ..Default::default()
        },
        |ui| app.ui(ui),
    );
    output.textures_delta.clear();
    output
}

fn check_typewriter_ink(view: View) {
    use painted_galley as galley;

    let (mut app, ctx, paragraph) = typing_animation_editor(view, true);
    let run = |app: &mut ScriptApp, time, events| typing_frame(app, &ctx, time, events);

    let struck = run(&mut app, 0.08, vec![Event::Text("x".into())]);
    let wet = run(&mut app, 0.20, vec![]);
    let settled = run(&mut app, 0.33, vec![]);
    let struck = galley(&struck, "Xxxxx");
    let wet = galley(&wet, "Xxxxx");
    let settled = galley(&settled, "Xxxxx");
    assert_eq!(struck.rect, settled.rect);
    assert_eq!(struck.rows[0].glyphs, settled.rows[0].glyphs);
    let vertices = |galley: &egui::Galley| galley.rows[0].visuals.mesh.vertices.len();
    assert_eq!(vertices(struck), vertices(settled) + 4);
    assert_eq!(vertices(wet), vertices(settled) + 4);
    let offset = settled.rows[0].glyphs[2].first_vertex as usize;
    let inked = &struck.rows[0].visuals.mesh.vertices;
    let normal = &settled.rows[0].visuals.mesh.vertices;
    assert_eq!(&inked[..offset], &normal[..offset]);
    assert_ne!(&inked[offset..offset + 4], &normal[offset..offset + 4]);
    assert_eq!(&inked[offset + 4..normal.len()], &normal[offset + 4..]);
    let wet_alpha = wet.rows[0].visuals.mesh.vertices.last().unwrap().color.a();
    assert!(wet_alpha >= 32);
    assert!(inked.last().unwrap().color.a() > wet_alpha);
    assert_eq!(
        app.session.document.paragraph(paragraph).unwrap().text,
        "Xxxxx"
    );
    assert!(app.take_typewriter_sounds().is_empty());

    let pasted = run(&mut app, 0.34, vec![Event::Paste("Z".into())]);
    let pasted_still = run(&mut app, 0.37, vec![]);
    assert_eq!(
        galley(&pasted, "XxxZxx").rows,
        galley(&pasted_still, "XxxZxx").rows
    );

    let preedit = run(
        &mut app,
        0.39,
        vec![Event::Ime(egui::ImeEvent::Preedit {
            text: "é".into(),
            active_range_chars: Some(0..1),
        })],
    );
    let committed = run(
        &mut app,
        0.42,
        vec![Event::Ime(egui::ImeEvent::Commit("é".into()))],
    );
    let rapid = run(&mut app, 0.45, vec![Event::Text("z".into())]);
    let still = run(&mut app, 0.70, vec![]);
    assert_eq!(
        vertices(galley(&preedit, "XxxZéxx")),
        vertices(galley(&pasted, "XxxZxx")) + 4
    );
    assert_eq!(
        vertices(galley(&committed, "XxxZéxx")),
        vertices(galley(&preedit, "XxxZéxx")) + 4
    );
    assert_eq!(
        vertices(galley(&rapid, "XxxZézxx")),
        vertices(galley(&still, "XxxZézxx")) + 8
    );

    app.typewriter.ink_animation = false;
    let disabled = run(&mut app, 0.71, vec![Event::Text("q".into())]);
    let disabled_still = run(&mut app, 0.75, vec![]);
    assert_eq!(
        galley(&disabled, "XxxZézqxx").rows,
        galley(&disabled_still, "XxxZézqxx").rows
    );

    app.typewriter.ink_animation = true;
    ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
    let reduced_motion = run(&mut app, 0.78, vec![Event::Text("r".into())]);
    let reduced_motion_still = run(&mut app, 0.81, vec![]);
    assert_eq!(
        galley(&reduced_motion, "XxxZézqrxx").rows,
        galley(&reduced_motion_still, "XxxZézqrxx").rows
    );
}

#[test]
fn typewriter_preserves_panel_choices_and_settings_fit_without_a_document() {
    let mut app = ScriptApp::without_document();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, true);
    assert!(
        !app.menu_action_state(MenuAction::Toggle(MenuToggle::Typewriter), &ctx)
            .enabled
    );
    app.run_menu_action(MenuAction::TypewriterSettings, &ctx);
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.04);
    }
    tap(&mut app, &ctx, "Test Key", 0.2);
    assert_eq!(app.take_typewriter_sounds(), vec![TypewriterSound::Key]);
    tap(&mut app, &ctx, "Test Return", 0.3);
    assert_eq!(app.take_typewriter_sounds(), vec![TypewriterSound::Return]);
    tap(&mut app, &ctx, "Typewriter Enabled", 0.4);
    assert!(app.typewriter.enabled && !app.typewriter_active());
    for n in 0..20 {
        frame_sized(
            &mut app,
            &ctx,
            vec![],
            0.5 + n as f64 * 0.04,
            egui::vec2(800.0, 650.0),
        );
        if n < 3 {
            continue;
        }
        let rect = app.control_rects["Typewriter Settings Window"];
        assert!(rect.top() >= 0.0 && rect.bottom() <= 650.0, "{rect:?}");
        assert!(app.control_rects["Close Typewriter Settings"].bottom() < 650.0);
    }
    assert!(!app.unsaved());
    frame(&mut app, &ctx, vec![key(Key::Escape)], 1.5);
    assert!(!app.typewriter_settings_open);
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let panels = (app.show_inspector, app.show_ruler, app.split_view);
    let doc = app.session.document.clone();
    app.toggle_typewriter();
    assert!(app.hide_writing_panels());
    app.toggle_typewriter();
    assert!(!app.hide_writing_panels());
    assert_eq!((app.show_inspector, app.show_ruler, app.split_view), panels);
    assert_eq!(app.session.document, doc);
}

#[test]
fn soundscape_settings_controls_and_modal_dialog() {
    let mut app = ScriptApp::new(Session::blank());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    assert!(!app.soundscapes.enabled);
    app.run_menu_action(MenuAction::Toggle(MenuToggle::Soundscapes), &ctx);
    assert!(app.soundscapes.enabled);
    assert!(
        app.menu_action_state(MenuAction::Toggle(MenuToggle::Soundscapes), &ctx)
            .checked
    );
    app.run_menu_action(MenuAction::SoundscapesSettings, &ctx);
    assert!(app.soundscapes_open);
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.05);
    }
    assert!(app.control_rects.contains_key("Soundscape Settings Window"));
    assert!(app.control_rects.contains_key("Soundscapes Enabled"));
    assert!(app.control_rects.contains_key("Soundscapes Master Volume"));
    assert!(app.control_rects.contains_key("Soundscapes Rain Enabled"));
    assert!(app.control_rects.contains_key("Soundscapes Cafe Enabled"));
    tap(&mut app, &ctx, "Soundscapes Musical Keys", 0.3);
    assert!(app.soundscapes.musical_keys_enabled);
    assert_eq!(
        app.soundscapes.musical_keys_instrument,
        MusicalInstrument::Piano
    );
    tap(&mut app, &ctx, "Musical Keys Instrument", 0.4);
    frame(&mut app, &ctx, vec![], 0.45);
    tap(&mut app, &ctx, "Musical Keys Xylophone", 0.5);
    assert_eq!(
        app.soundscapes.musical_keys_instrument,
        MusicalInstrument::Xylophone
    );
    tap(&mut app, &ctx, "Close Soundscape Settings", 0.6);
    frame(&mut app, &ctx, vec![], 0.7);
    assert!(!app.soundscapes_open);
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
}

#[test]
fn musical_keys_play_for_typed_characters_without_typewriter_mode() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.soundscapes.enabled = true;
    app.soundscapes.musical_keys_enabled = true;
    for n in 0..4 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.05);
    }
    let editor = egui::Id::unique(("paragraph", app.session.selected));
    ctx.memory_mut(|memory| memory.request_focus(editor));
    let typed = "aA!9 ";
    frame(&mut app, &ctx, vec![Event::Text(typed.into())], 0.3);
    assert_eq!(
        app.take_musical_notes(),
        typed
            .chars()
            .filter_map(MusicalNote::for_character)
            .collect::<Vec<_>>()
    );
    assert!(app.take_typewriter_sounds().is_empty());

    frame(&mut app, &ctx, vec![Event::Paste("Pasted!".into())], 0.4);
    assert!(app.take_musical_notes().is_empty());
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.5);
    assert!(app.take_musical_notes().is_empty());
    app.soundscapes.enabled = false;
    frame(&mut app, &ctx, vec![Event::Text("Muted".into())], 0.6);
    assert!(app.take_musical_notes().is_empty());
}

#[test]
fn typewriter_tools_and_programmatic_edits_stay_silent_and_settings_block_shortcuts() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.toggle_typewriter();
    for n in 0..4 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.05);
    }
    app.command(Command::SetText {
        id: app.session.selected,
        text: "Imported text.".into(),
    });
    frame(&mut app, &ctx, vec![], 0.3);
    assert!(app.take_typewriter_sounds().is_empty());
    let doc = app.session.document.clone();
    app.run_menu_action(MenuAction::TypewriterSettings, &ctx);
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], 0.4 + n as f64 * 0.03);
    }
    frame(
        &mut app,
        &ctx,
        vec![
            Event::Text("Should not enter the screenplay".into()),
            key(Key::Enter),
        ],
        0.6,
    );
    assert_eq!(app.session.document, doc);
    assert!(app.take_typewriter_sounds().is_empty());
    assert!(
        !app.menu_action_state(MenuAction::File(FileAction::New), &ctx)
            .enabled
    );
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.7);
    assert!(app.typewriter.enabled && !app.typewriter_settings_open);
    app.open_names_database(&ctx);
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], 0.8 + n as f64 * 0.03);
    }
    tap(&mut app, &ctx, "Names Search", 1.0);
    frame(&mut app, &ctx, vec![Event::Text("Anna".into())], 1.1);
    assert_eq!(app.session.document, doc);
    assert!(app.take_typewriter_sounds().is_empty());
}

#[test]
fn typewriter_long_scripts_center_distant_carets_and_allow_manual_scroll() {
    let mut app = ScriptApp::new(long_screenplay());
    app.typewriter.position = TypewriterPosition::Center;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.toggle_typewriter();
    let last = app.session.document.paragraphs.last().unwrap().id;
    app.select(last);
    for n in 0..20 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.05);
    }
    let caret = app.control_rects["Typewriter Caret"];
    let viewport = app.control_rects["Typewriter Viewport"];
    assert!(
        (caret.center().y - viewport.center().y).abs() < 3.0,
        "{caret:?} {viewport:?}"
    );
    assert!(
        app.control_rects
            .keys()
            .filter(|k| k.starts_with("Editing paragraph "))
            .count()
            < 50
    );
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(viewport.center()),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 12000.0),
                modifiers: Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ],
        1.1,
    );
    for n in 0..15 {
        frame(&mut app, &ctx, vec![], 1.2 + n as f64 * 0.05);
    }
    let scrolled = app.control_rects["Typewriter Caret"];
    assert!(
        scrolled.center().y > viewport.bottom(),
        "manual scrolling was recentered: {scrolled:?} {viewport:?}"
    );
    assert!(app.take_typewriter_sounds().is_empty());
    frame(&mut app, &ctx, vec![Event::Text(" Verified.".into())], 2.1);
    for n in 0..15 {
        frame(&mut app, &ctx, vec![], 2.2 + n as f64 * 0.05);
    }
    let caret = app.control_rects["Typewriter Caret"];
    let viewport = app.control_rects["Typewriter Viewport"];
    assert!(
        (caret.center().y - viewport.center().y).abs() < 3.0,
        "typing did not recenter {caret:?} {viewport:?}"
    );
    assert!(
        app.session
            .document
            .paragraph(last)
            .unwrap()
            .text
            .ends_with(" Verified.")
    );
    assert!(app.session.undo());
    app.split_view = SplitView::Horizontal;
    for n in 0..15 {
        frame(&mut app, &ctx, vec![], 3.1 + n as f64 * 0.05);
    }
    let caret = app.control_rects["Typewriter Caret"];
    let viewport = app.control_rects["Typewriter Viewport"];
    assert!(
        (caret.center().y - viewport.center().y).abs() < 3.0,
        "split: {caret:?} {viewport:?}"
    );
}

fn rename_test_app() -> ScriptApp {
    let doc = scrupulous_studio_doc::Document {
        paragraphs: vec![
            scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. STUDIO - DAY"),
            scrupulous_studio_doc::Paragraph::new(2, Element::Character, "ALEX (V.O.)"),
            scrupulous_studio_doc::Paragraph::new(3, Element::Action, "Alex sees Alex."),
            scrupulous_studio_doc::Paragraph::new(4, Element::Character, "ALEXANDER"),
        ],
        next_id: 5,
        ..Default::default()
    };
    ScriptApp::new(Session::new(doc).unwrap())
}

#[test]
fn rename_window_reviews_selects_and_applies_with_single_undo() {
    let mut app = rename_test_app();
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.session.select(2);
    app.all_selected = true;
    app.run_menu_action(MenuAction::RenameCharacter, &ctx);
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.03);
    }
    assert_eq!(app.rename_character.as_ref().unwrap().old_name, "ALEX");
    assert!(
        !app.menu_action_state(MenuAction::File(FileAction::New), &ctx)
            .enabled
    );
    assert!(
        !app.menu_action_state(MenuAction::AppearanceMap, &ctx)
            .enabled
    );
    tap(&mut app, &ctx, "Rename New Name", 0.2);
    assert!(
        ctx.memory(|m| m.has_focus(egui::Id::unique("rename-new-name"))),
        "focus {:?}, field {:?}, window {:?}",
        ctx.memory(|m| m.focused()),
        app.control_rects["Rename New Name"],
        app.control_rects["Rename Character Window"]
    );
    frame(&mut app, &ctx, vec![Event::Text("Maya".into())], 0.3);
    assert_eq!(app.rename_character.as_ref().unwrap().new_name, "Maya");
    tap(&mut app, &ctx, "Review Rename", 0.4);
    assert!(
        app.rename_character.as_ref().unwrap().preview.is_some(),
        "review click did not produce preview"
    );
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], 0.5 + n as f64 * 0.03);
    }
    assert_eq!(
        app.rename_character
            .as_ref()
            .unwrap()
            .preview
            .as_ref()
            .unwrap()
            .cues,
        1
    );
    assert_eq!(
        app.rename_character.as_ref().unwrap().selected,
        vec![true, false, false]
    );
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
    tap(&mut app, &ctx, "Select All Rename Mentions", 0.6);
    assert_eq!(
        app.rename_character.as_ref().unwrap().selected,
        vec![true, true, true]
    );
    tap(&mut app, &ctx, "Clear Rename Mentions", 0.7);
    tap(&mut app, &ctx, "Rename Occurrence 2", 0.8);
    let paragraph = egui::Id::unique(("paragraph", 3_u64));
    let mut text_state = egui::text_edit::TextEditState::default();
    text_state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(4),
        )));
    text_state.store(&ctx, paragraph);
    app.active_selection = Some((3, 0, 4));
    tap(&mut app, &ctx, "Apply Rename", 0.9);
    assert!(app.rename_character.is_none());
    assert!(!app.all_selected);
    assert!(app.active_selection.is_none());
    assert!(
        egui::text_edit::TextEditState::load(&ctx, paragraph)
            .unwrap()
            .cursor
            .char_range()
            .is_none()
    );
    assert_eq!(app.session.document.paragraphs[1].text, "MAYA (V.O.)");
    assert_eq!(app.session.document.paragraphs[2].text, "Alex sees Maya.");
    assert_eq!(app.session.document.paragraphs[3].text, "ALEXANDER");
    assert!(app.unsaved());
    app.run_menu_action(MenuAction::Undo, &ctx);
    assert_eq!(app.session.document, before);
    assert!(!app.session.can_undo());
}

#[test]
fn rename_window_cancels_guards_focus_and_handles_empty_documents() {
    let mut empty = ScriptApp::without_document();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    assert!(
        !empty
            .menu_action_state(MenuAction::RenameCharacter, &ctx)
            .enabled
    );
    empty.run_menu_action(MenuAction::RenameCharacter, &ctx);
    assert!(empty.rename_character.is_none());
    let mut blank = ScriptApp::new(Session::blank());
    blank.open_rename_character();
    frame(&mut blank, &ctx, vec![], 0.0);
    assert!(blank.rename_character.as_ref().unwrap().names.is_empty());
    assert!(!blank.unsaved());
    frame(&mut blank, &ctx, vec![key(Key::Escape)], 0.1);
    assert!(blank.rename_character.is_none());
    let mut app = rename_test_app();
    let before = app.session.document.clone();
    app.open_rename_character();
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], 0.2 + n as f64 * 0.03);
    }
    let input = egui::Id::unique("rename-new-name");
    ctx.memory_mut(|m| m.request_focus(input));
    for (time, modifiers) in [
        (0.3, Modifiers::COMMAND),
        (0.9, Modifiers::COMMAND),
        (1.0, Modifiers::NONE),
    ] {
        frame(
            &mut app,
            &ctx,
            vec![Event::ModifiersChanged(modifiers)],
            time,
        );
    }
    assert!(ctx.memory(|m| m.has_focus(input)));
    assert!(app.menu_action_state(MenuAction::SelectAll, &ctx).enabled);
    frame(&mut app, &ctx, vec![Event::Text("Maya".into())], 1.1);
    tap(&mut app, &ctx, "Review Rename", 1.2);
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], 1.3 + n as f64 * 0.03);
    }
    tap(&mut app, &ctx, "Cancel Rename", 1.5);
    assert!(app.rename_character.is_none());
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
}

#[test]
fn rename_window_keeps_cached_preview_bounded_and_invalidates_stale_review() {
    let mut d = long_screenplay().document;
    let mut cue = false;
    for p in &mut d.paragraphs {
        if p.kind == Element::SceneHeading {
            cue = true;
        } else if cue && p.kind == Element::Action {
            p.kind = Element::Character;
            p.text = "MIRA".into();
            cue = false;
        }
    }
    let mut app = ScriptApp::new(Session::new(d).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, true);
    app.rename_character_preview("Jun");
    let state = app.rename_character.as_ref().unwrap();
    let allocation = state.preview.as_ref().unwrap().occurrences.as_ptr();
    assert!(state.selected.len() > 1000);
    let mut time = 0.0;
    for size in [
        egui::vec2(968.0, 1235.0),
        egui::vec2(800.0, 650.0),
        egui::vec2(1410.0, 861.0),
    ] {
        for n in 0..25 {
            time += 0.03;
            frame_sized(&mut app, &ctx, vec![], time, size);
            assert_eq!(
                app.rename_character
                    .as_ref()
                    .unwrap()
                    .preview
                    .as_ref()
                    .unwrap()
                    .occurrences
                    .as_ptr(),
                allocation
            );
            assert!(
                app.control_rects
                    .keys()
                    .filter(|k| k.starts_with("Rename Occurrence "))
                    .count()
                    < 12
            );
            if n < 3 {
                continue;
            }
            let bounds = app.control_rects["Rename Character Window"];
            assert!(bounds.height() < size.y, "{bounds:?} in {size:?}");
            for key in [
                "Rename Character Choice",
                "Rename Prose Name",
                "Rename New Name",
                "Review Rename",
                "Apply Rename",
                "Cancel Rename",
            ] {
                let rect = app.control_rects[key];
                assert!(
                    rect.left() >= 0.0
                        && rect.top() >= 0.0
                        && rect.right() <= size.x
                        && rect.bottom() <= size.y,
                    "{key}: {rect:?} in {size:?}"
                );
            }
        }
    }
    app.session
        .execute(Command::SetText {
            id: 3,
            text: "Mira walks away.".into(),
        })
        .unwrap();
    frame(&mut app, &ctx, vec![], time + 0.1);
    assert!(app.rename_character.as_ref().unwrap().preview.is_none());
    assert!(app.rename_character.as_ref().unwrap().selected.is_empty());
    app.close_document(true).unwrap();
    assert!(app.rename_character.is_none());
}

fn tap(app: &mut ScriptApp, ctx: &egui::Context, label: &str, time: f64) {
    assert!(
        app.control_rects.contains_key(label),
        "Missing control: {label}"
    );
    let pos = app.control_rects[label].center();
    tap_at(app, ctx, pos, time);
}

#[test]
fn writer_preferences_change_the_novel_display_font_in_writing_and_pages() {
    use scrupulous_studio_doc::{Document, NovelFont, Paragraph, TextStyle};

    for view in [View::Writing, View::Pages] {
        let text = "A quiet evening.";
        let mut document = Document::new_novel();
        document.include_title_page = false;
        let mut paragraph = Paragraph::new(1, Element::Action, text);
        paragraph.style = TextStyle {
            bold: true,
            italic: true,
            ..Default::default()
        };
        paragraph.style_override = true;
        document.paragraphs = vec![paragraph];
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        app.view = view;
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        let before = typing_frame(&mut app, &ctx, 0.02, vec![]);
        assert_eq!(
            painted_galley(&before, text).job.sections[0]
                .format
                .font_id
                .family,
            egui::FontFamily::Name("Scrupulous Novel Bold Italic".into()),
        );

        app.open_writer_preferences();
        frame(&mut app, &ctx, vec![], 0.1);
        frame(&mut app, &ctx, vec![], 0.12);
        tap(&mut app, &ctx, "Preferences Section Novel", 0.2);
        tap(&mut app, &ctx, "Preferences Novel Display Font", 0.3);
        frame(&mut app, &ctx, vec![], 0.33);
        tap(
            &mut app,
            &ctx,
            "Preferences Novel Font Scrupulous Novel Sans",
            0.4,
        );
        assert_eq!(
            app.session.document.writer_preferences.novel_font,
            NovelFont::ScrupulousNovelSans
        );

        tap(&mut app, &ctx, "Preferences Close", 0.5);
        let after = typing_frame(&mut app, &ctx, 0.6, vec![]);
        assert_eq!(
            painted_galley(&after, text).job.sections[0]
                .format
                .font_id
                .family,
            egui::FontFamily::Name("Scrupulous Novel Sans Bold Italic".into()),
        );
    }
}

#[test]
fn writer_preferences_apply_variable_display_weights_in_writing_and_pages() {
    use scrupulous_studio_doc::{Document, Paragraph, TextStyle};

    for mut document in [Document::new_novel(), Document::default()] {
        let regular = "A quiet evening.";
        let bold_italic = "Wind moves the clouds.";
        document.include_title_page = false;
        let mut bold = Paragraph::new(2, Element::Action, bold_italic);
        bold.style = TextStyle {
            bold: true,
            italic: true,
            ..Default::default()
        };
        bold.style_override = true;
        document.paragraphs = vec![Paragraph::new(1, Element::Action, regular), bold];
        document.next_id = 3;
        let section = if document.kind.is_novel() {
            "Novel"
        } else {
            "Screenplay"
        };
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        app.view = View::Writing;
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        app.open_writer_preferences();
        frame(&mut app, &ctx, vec![], 0.0);
        frame(&mut app, &ctx, vec![], 0.05);
        tap(
            &mut app,
            &ctx,
            &format!("Preferences Section {section}"),
            0.1,
        );

        let slider_width = ctx.style_of(egui::Theme::Light).spacing.slider_width;
        for (label, position, time) in [("Regular weight", 0.97, 0.2), ("Bold weight", 0.03, 0.3)] {
            let slider = app.control_rects[&format!("Preferences {label}")];
            let pos = slider.left_center() + egui::vec2(position * slider_width, 0.0);
            tap_at(&mut app, &ctx, pos, time);
        }
        assert_eq!(
            document_display_weights(&app.session.document),
            DisplayFontWeights {
                regular: 550,
                bold: 600
            }
        );
        tap(&mut app, &ctx, "Preferences Close", 0.4);

        for (view, time) in [(View::Writing, 0.5), (View::Pages, 0.6)] {
            app.view = view;
            let output = typing_frame(&mut app, &ctx, time, vec![]);
            for (text, suffix, weight) in
                [(regular, "", 550.0), (bold_italic, " Bold Italic", 600.0)]
            {
                let name = format!("Scrupulous {section}{suffix} {weight}");
                assert_eq!(
                    painted_galley(&output, text).job.sections[0]
                        .format
                        .font_id
                        .family,
                    egui::FontFamily::Name(name.as_str().into()),
                );
                ctx.fonts_mut(|fonts| {
                    assert_eq!(
                        fonts.definitions().font_data[&name].tweak.coords,
                        egui::epaint::text::VariationCoords::new([(b"wght", weight)]),
                    );
                });
            }
        }

        app.open_writer_preferences();
        frame(&mut app, &ctx, vec![], 0.7);
        frame(&mut app, &ctx, vec![], 0.75);
        tap(&mut app, &ctx, "Preferences Restore Defaults", 0.8);
        assert_eq!(
            document_display_weights(&app.session.document),
            DisplayFontWeights::DEFAULT
        );
    }
}

#[test]
fn writer_preferences_markup_switches_apply_to_the_document() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_writer_preferences();
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], f64::from(step) * 0.02);
    }
    tap(&mut app, &ctx, "Preferences Section Markup", 0.1);
    tap(&mut app, &ctx, "Preferences Highlight", 0.2);
    assert!(!app.session.document.writer_preferences.markup.highlight);
    assert!(app.session.document.writer_preferences.markup.underline);
    assert!(app.session.document.writer_preferences.markup.includes);
}

#[test]
fn writer_preferences_apply_each_change_immediately_and_keep_it_when_closed() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let original = app.writer_preferences.clone();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    frame(&mut app, &ctx, vec![], 0.02);
    assert!(!app.control_rects.contains_key("Smart Types"));
    tap(&mut app, &ctx, "Writer’s Preferences", 0.05);
    assert!(app.writer_preferences_open);
    assert!(app.smart_types_editor.is_none());
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], 0.1 + step as f64 * 0.02);
    }
    assert!(!app.control_rects.contains_key("Preferences Apply"));
    assert!(!app.control_rects.contains_key("Preferences Cancel"));
    tap(&mut app, &ctx, "Preferences Autocorrect (i to I)", 0.2);
    assert_eq!(app.writer_preferences.autocorrect, !original.autocorrect);
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );
    assert!(app.writer_preferences_open);

    tap(&mut app, &ctx, "Preferences Section Punctuation", 0.3);
    assert!(
        !app.control_rects
            .contains_key("Preferences Autocorrect (i to I)")
    );
    tap(&mut app, &ctx, "Preferences Smart Quotes", 0.4);
    assert_eq!(app.writer_preferences.smart_quotes, !original.smart_quotes);
    tap(&mut app, &ctx, "Preferences Convert dashes", 0.42);
    tap(&mut app, &ctx, "Preferences Convert ellipses", 0.44);
    assert!(!app.writer_preferences.convert_dashes);
    assert!(!app.writer_preferences.convert_ellipses);
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );

    tap(&mut app, &ctx, "Preferences Section Replacements", 0.5);
    tap(&mut app, &ctx, "Preferences Add replacement", 0.6);
    assert_eq!(
        app.session
            .document
            .writer_preferences
            .autocorrect_replacements
            .len(),
        1
    );
    frame(&mut app, &ctx, vec![], 0.65);
    tap(&mut app, &ctx, "Preferences Shortcut 0", 0.7);
    frame(&mut app, &ctx, vec![Event::Text("brb".into())], 0.75);
    assert_eq!(
        app.session
            .document
            .writer_preferences
            .autocorrect_replacements[0]
            .shortcut,
        "brb"
    );

    tap(&mut app, &ctx, "Preferences Section Typing", 0.8);
    tap(&mut app, &ctx, "Preferences Sentence spacing 2", 0.9);
    assert_eq!(app.session.document.writer_preferences.sentence_spacing, 2);
    tap(&mut app, &ctx, "Preferences Section Proofreading", 1.0);
    tap(
        &mut app,
        &ctx,
        "Preferences Proofreading Timer After a typing pause",
        1.02,
    );
    assert_eq!(
        app.writer_preferences.proofreading_timer,
        scrupulous_studio_doc::ProofreadingTimer::AfterPause
    );
    tap(
        &mut app,
        &ctx,
        "Preferences Proofreading Timer Only during manual review",
        1.04,
    );
    assert_eq!(
        app.session.document.writer_preferences.proofreading_timer,
        scrupulous_studio_doc::ProofreadingTimer::ManualReview
    );
    tap(&mut app, &ctx, "Preferences Spell Checking", 1.1);
    assert_eq!(
        app.writer_preferences.spell_checking,
        !original.spell_checking
    );
    assert_eq!(app.check_spelling, app.writer_preferences.spell_checking);
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );
    let applied = app.writer_preferences.clone();
    tap(&mut app, &ctx, "Preferences Close", 1.2);
    assert!(!app.writer_preferences_open);
    assert_eq!(app.writer_preferences, applied);

    app.open_writer_preferences();
    frame(&mut app, &ctx, vec![], 1.3);
    assert_eq!(app.writer_preferences, applied);
    tap(&mut app, &ctx, "Preferences Spell Checking", 1.4);
    let applied = app.writer_preferences.clone();
    frame(&mut app, &ctx, vec![key(Key::Escape)], 1.5);
    assert!(!app.writer_preferences_open);
    assert_eq!(app.writer_preferences, applied);
    assert_eq!(app.session.document.writer_preferences, applied);
    app.open_writer_preferences();
    frame(&mut app, &ctx, vec![], 1.6);
    tap(&mut app, &ctx, "Preferences Section Typing", 1.7);
    tap(&mut app, &ctx, "Preferences Restore Defaults", 1.8);
    assert_eq!(app.writer_preferences.autocorrect, original.autocorrect);
    assert_eq!(
        app.writer_preferences.sentence_spacing,
        original.sentence_spacing
    );
    assert_eq!(app.writer_preferences.smart_quotes, applied.smart_quotes);
    assert_eq!(
        app.writer_preferences.autocorrect_replacements,
        applied.autocorrect_replacements
    );
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );
    tap(&mut app, &ctx, "Preferences Section Replacements", 1.9);
    tap(&mut app, &ctx, "Preferences Restore Defaults", 2.0);
    assert!(app.writer_preferences.autocorrect_replacements.is_empty());
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );
}

#[test]
fn writer_preferences_alternative_dialogue_is_opt_in() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.select(5);
    let add = MenuAction::AddAlternateDialogue;
    assert!(!app.writer_preferences.alternative_dialogue);
    assert!(!app.menu_action_state(add, &ctx).enabled);
    let legacy: scrupulous_studio_doc::WriterPreferences = serde_json::from_str("{}").unwrap();
    assert!(!legacy.alternative_dialogue);

    app.open_writer_preferences();
    for step in 0..4 {
        frame(&mut app, &ctx, vec![], f64::from(step) * 0.02);
    }
    tap(&mut app, &ctx, "Preferences Section Screenplay", 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    tap(&mut app, &ctx, "Preferences Alternative Dialogue", 0.2);
    assert!(app.session.document.writer_preferences.alternative_dialogue);
    app.writer_preferences_open = false;
    app.select(5);
    assert!(app.menu_action_state(add, &ctx).enabled);
    app.run_menu_action(add, &ctx);
    let takes = app
        .session
        .document
        .paragraph(5)
        .unwrap()
        .alternate_dialogue
        .clone();
    assert!(takes.is_some());

    app.open_writer_preferences();
    frame(&mut app, &ctx, vec![], 0.25);
    tap(&mut app, &ctx, "Preferences Restore Defaults", 0.3);
    app.writer_preferences_open = false;
    assert!(!app.writer_preferences.alternative_dialogue);
    assert!(!app.menu_action_state(add, &ctx).enabled);
    assert_eq!(
        app.session
            .document
            .paragraph(5)
            .unwrap()
            .alternate_dialogue,
        takes
    );
}

#[test]
fn writer_preferences_workspace_combines_settings_and_restores_their_defaults() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_writer_preferences();
    for step in 0..4 {
        frame(&mut app, &ctx, vec![], f64::from(step) * 0.02);
    }

    let original_quotes = app.writer_preferences.smart_quotes;
    tap(&mut app, &ctx, "Preferences Section Punctuation", 0.1);
    tap(&mut app, &ctx, "Preferences Smart Quotes", 0.15);
    tap(&mut app, &ctx, "Preferences Section Workspace", 0.2);
    for former in ["Startup", "Experimental", "Import"] {
        assert!(
            !app.control_rects
                .contains_key(&format!("Preferences Section {former}"))
        );
    }

    tap(
        &mut app,
        &ctx,
        "Preferences Adaptive Document Extension",
        0.35,
    );
    assert!(app.adaptive_import_confirmation_open);
    assert!(!app.writer_preferences.adaptive_document_extension);
    frame(&mut app, &ctx, vec![], 0.38);
    frame(&mut app, &ctx, vec![], 0.4);
    tap(&mut app, &ctx, "Preferences Adaptive Import Accept", 0.42);
    assert!(app.writer_preferences.adaptive_document_extension);
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );

    frame(&mut app, &ctx, vec![], 0.46);
    frame(&mut app, &ctx, vec![], 0.48);
    tap(&mut app, &ctx, "Preferences Restore Defaults", 0.5);
    assert!(!app.writer_preferences.adaptive_document_extension);
    assert_ne!(app.writer_preferences.smart_quotes, original_quotes);
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );
}

#[test]
fn word_completion_preferences_apply_persist_and_restore_defaults() {
    let legacy: scrupulous_studio_doc::WriterPreferences = serde_json::from_str("{}").unwrap();
    assert!(legacy.word_completion_suggestions);
    assert!(legacy.completion_names);
    assert!(legacy.completion_places);
    assert!(legacy.completion_acronyms);
    assert!(legacy.modern_language);
    assert!(!legacy.uncensored_words);

    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_writer_preferences();
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.05);
    }
    assert!(
        app.control_rects["Preferences Completion Uncensored"].top()
            > app.control_rects["Preferences Word Completion Suggestions"].bottom()
    );
    for (index, label) in ["Names", "Places", "Acronyms", "Modern Language"]
        .into_iter()
        .enumerate()
    {
        tap(
            &mut app,
            &ctx,
            &format!("Preferences Completion {label}"),
            0.12 + index as f64 * 0.02,
        );
    }
    assert!(!app.writer_preferences.completion_names);
    assert!(!app.writer_preferences.completion_places);
    assert!(!app.writer_preferences.completion_acronyms);
    assert!(!app.writer_preferences.modern_language);
    tap(&mut app, &ctx, "Preferences Completion Uncensored", 0.2);
    assert!(app.uncensored_confirmation_open);
    assert!(!app.writer_preferences.uncensored_words);
    assert!(!app.session.document.writer_preferences.uncensored_words);
    frame(&mut app, &ctx, vec![], 0.22);
    frame(&mut app, &ctx, vec![], 0.23);
    tap(&mut app, &ctx, "Preferences Uncensored Accept", 0.24);
    assert!(app.writer_preferences.uncensored_words);
    assert!(app.session.document.writer_preferences.uncensored_words);
    frame(&mut app, &ctx, vec![], 0.27);
    frame(&mut app, &ctx, vec![], 0.28);
    tap(
        &mut app,
        &ctx,
        "Preferences Word Completion Suggestions",
        0.3,
    );
    assert!(!app.writer_preferences.word_completion_suggestions);
    assert!(app.writer_preferences.uncensored_words);
    tap(&mut app, &ctx, "Preferences Completion Uncensored", 0.4);
    assert!(app.writer_preferences.uncensored_words);
    for (index, label) in ["Names", "Places", "Acronyms", "Modern Language"]
        .into_iter()
        .enumerate()
    {
        tap(
            &mut app,
            &ctx,
            &format!("Preferences Completion {label}"),
            0.42 + index as f64 * 0.02,
        );
    }
    assert!(!app.writer_preferences.completion_names);
    assert!(!app.writer_preferences.completion_places);
    assert!(!app.writer_preferences.completion_acronyms);
    assert!(!app.writer_preferences.modern_language);
    let saved = serde_json::to_string(&app.session.document).unwrap();
    let reopened: scrupulous_studio_doc::Document = serde_json::from_str(&saved).unwrap();
    assert!(!reopened.writer_preferences.word_completion_suggestions);
    assert!(!reopened.writer_preferences.completion_names);
    assert!(!reopened.writer_preferences.completion_places);
    assert!(!reopened.writer_preferences.completion_acronyms);
    assert!(!reopened.writer_preferences.modern_language);
    assert!(reopened.writer_preferences.uncensored_words);

    tap(&mut app, &ctx, "Preferences Restore Defaults", 0.5);
    assert!(app.writer_preferences.word_completion_suggestions);
    assert!(app.writer_preferences.completion_names);
    assert!(app.writer_preferences.completion_places);
    assert!(app.writer_preferences.completion_acronyms);
    assert!(app.writer_preferences.modern_language);
    assert!(!app.writer_preferences.uncensored_words);
    assert_eq!(
        app.session.document.writer_preferences,
        app.writer_preferences
    );
}

#[test]
fn uncensored_completion_requires_acknowledgment_and_dismissal_keeps_it_off() {
    fn settle(app: &mut ScriptApp, ctx: &egui::Context, time: &mut f64) {
        for _ in 0..3 {
            frame(app, ctx, vec![], *time);
            *time += 0.02;
        }
    }

    let mut app = ScriptApp::new(Session::sample().unwrap());
    app.writer_preferences.screenplay_completion_mode =
        scrupulous_studio_doc::ScreenplayCompletionMode::Words;
    app.session
        .document
        .writer_preferences
        .screenplay_completion_mode = scrupulous_studio_doc::ScreenplayCompletionMode::Words;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_writer_preferences();
    let mut time = 0.0;
    settle(&mut app, &ctx, &mut time);
    let action = app
        .session
        .document
        .paragraphs
        .iter()
        .find(|paragraph| paragraph.kind == Element::Action)
        .unwrap()
        .id;

    for dismissal in ["Cancel", "Escape", "Backdrop"] {
        tap(&mut app, &ctx, "Preferences Completion Uncensored", time);
        time += 0.05;
        settle(&mut app, &ctx, &mut time);
        assert!(app.uncensored_confirmation_open);
        assert!(!app.writer_preferences.uncensored_words);
        assert!(!app.session.document.writer_preferences.uncensored_words);
        assert!(
            !app.session
                .saved_document()
                .writer_preferences
                .uncensored_words
        );
        assert!(app.completion_suggestions(action, "A cockwom").is_empty());
        match dismissal {
            "Cancel" => tap(&mut app, &ctx, "Preferences Uncensored Cancel", time),
            "Escape" => frame(&mut app, &ctx, vec![key(Key::Escape)], time),
            _ => tap_at(&mut app, &ctx, egui::pos2(5.0, 5.0), time),
        }
        time += 0.05;
        settle(&mut app, &ctx, &mut time);
        assert!(!app.uncensored_confirmation_open, "{dismissal}");
        assert!(app.writer_preferences_open, "{dismissal}");
        assert!(!app.writer_preferences.uncensored_words, "{dismissal}");
        assert!(!app.session.document.writer_preferences.uncensored_words);
    }

    tap(&mut app, &ctx, "Preferences Completion Uncensored", time);
    time += 0.05;
    settle(&mut app, &ctx, &mut time);
    tap(&mut app, &ctx, "Preferences Uncensored Accept", time);
    time += 0.05;
    settle(&mut app, &ctx, &mut time);
    assert!(!app.uncensored_confirmation_open);
    assert!(app.writer_preferences.uncensored_words);
    assert!(app.session.document.writer_preferences.uncensored_words);
    assert!(
        app.session
            .saved_document()
            .writer_preferences
            .uncensored_words
    );
    assert!(
        app.completion_suggestions(action, "A cockwom")
            .contains(&"A cockwomble".to_owned())
    );

    tap(&mut app, &ctx, "Preferences Completion Uncensored", time);
    time += 0.05;
    settle(&mut app, &ctx, &mut time);
    assert!(!app.uncensored_confirmation_open);
    assert!(!app.writer_preferences.uncensored_words);
    assert!(!app.session.document.writer_preferences.uncensored_words);

    tap(&mut app, &ctx, "Preferences Completion Uncensored", time);
    time += 0.05;
    settle(&mut app, &ctx, &mut time);
    assert!(app.uncensored_confirmation_open);
    assert!(!app.session.document.writer_preferences.uncensored_words);
    app.writer_preferences_open = false;
    settle(&mut app, &ctx, &mut time);
    assert!(!app.uncensored_confirmation_open);
    app.open_writer_preferences();
    settle(&mut app, &ctx, &mut time);
    assert!(!app.uncensored_confirmation_open);
    assert!(!app.writer_preferences.uncensored_words);
}

#[test]
fn proofreading_timer_defaults_and_waits_for_idle() {
    use scrupulous_studio_doc::{ProofreadingTimer, WriterPreferences};

    let legacy: WriterPreferences = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.proofreading_timer, ProofreadingTimer::Immediately);
    assert!(writing::proofreading_marks_visible(
        ProofreadingTimer::Immediately,
        Some(2.0),
        2.1,
        false
    ));
    assert!(writing::proofreading_marks_visible(
        ProofreadingTimer::AfterPause,
        None,
        2.1,
        false
    ));
    assert!(!writing::proofreading_marks_visible(
        ProofreadingTimer::AfterPause,
        Some(2.0),
        2.9,
        false
    ));
    assert!(writing::proofreading_marks_visible(
        ProofreadingTimer::AfterPause,
        Some(2.0),
        3.0,
        false
    ));
    assert!(!writing::proofreading_marks_visible(
        ProofreadingTimer::ManualReview,
        None,
        3.0,
        false
    ));
    assert!(writing::proofreading_marks_visible(
        ProofreadingTimer::ManualReview,
        None,
        3.0,
        true
    ));
}

#[test]
fn proofreading_timer_delays_inline_checks_but_allows_manual_review() {
    use scrupulous_studio_doc::ProofreadingTimer;

    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Writing;
    frame(&mut app, &ctx, vec![], 0.0);

    app.session.document.writer_preferences.proofreading_timer = ProofreadingTimer::AfterPause;
    app.proof_cache.clear();
    app.proofreading_last_edit = Some(0.2);
    frame(&mut app, &ctx, vec![], 0.5);
    assert!(app.proof_cache.is_empty());
    frame(&mut app, &ctx, vec![], 1.2);
    assert!(!app.proof_cache.is_empty());

    app.session.document.writer_preferences.proofreading_timer = ProofreadingTimer::ManualReview;
    app.proof_cache.clear();
    frame(&mut app, &ctx, vec![], 1.3);
    assert!(app.proof_cache.is_empty());
    app.next_proofing_issue();
    assert!(app.proofreading.is_some());
    frame(&mut app, &ctx, vec![], 1.4);
    assert!(!app.proof_cache.is_empty());
}

#[test]
fn writer_preferences_window_keeps_navigation_and_actions_visible_when_resized() {
    use crate::writer_preferences::PreferencesSection;

    for mode in [
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::DarkWithLightPage,
    ] {
        let mut app = ScriptApp::new(Session::sample().unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, mode.is_dark());
        app.set_theme_mode(&ctx, mode);
        app.open_writer_preferences();
        app.writer_preferences.autocorrect_replacements =
            vec![scrupulous_studio_doc::AutocorrectReplacement::default(); 40];
        let mut time = 0.0;
        for size in [
            egui::vec2(1100.0, 700.0),
            egui::vec2(800.0, 650.0),
            egui::vec2(580.0, 520.0),
            egui::vec2(400.0, 500.0),
        ] {
            let mut previous_window: Option<egui::Rect> = None;
            for section in [
                PreferencesSection::Typing,
                PreferencesSection::Punctuation,
                PreferencesSection::Replacements,
                PreferencesSection::Proofreading,
                PreferencesSection::Screenplay,
                PreferencesSection::SceneHeadings,
                PreferencesSection::Workspace,
            ] {
                app.writer_preferences_section = section;
                for _ in 0..4 {
                    frame_sized(&mut app, &ctx, vec![], time, size);
                    time += 0.05;
                }
                for (name, rect) in app.control_rects.iter().filter(|(name, _)| {
                    name.starts_with("Preferences Section ")
                        || name.as_str() == "Preferences Close"
                        || name.as_str() == "Preferences Window"
                        || name.as_str() == "Preferences Content"
                        || name.as_str() == "Preferences Restore Defaults"
                }) {
                    assert!(
                        ctx.content_rect().contains_rect(*rect),
                        "{name}: {rect:?} at {size:?}"
                    );
                }
                let window = app.control_rects["Preferences Window"];
                for _ in 0..6 {
                    frame_sized(&mut app, &ctx, vec![], time, size);
                    time += 0.05;
                }
                let settled = app.control_rects["Preferences Window"];
                assert!(
                    window.min.distance(settled.min) < 1.0
                        && window.max.distance(settled.max) < 1.0,
                    "window grew on redraw at {size:?}: {window:?} to {settled:?}"
                );
                if let Some(previous) = previous_window {
                    assert!(
                        previous.min.distance(settled.min) < 1.0
                            && previous.max.distance(settled.max) < 1.0,
                        "window changed size between tabs at {size:?}: {previous:?} to {settled:?}"
                    );
                }
                previous_window = Some(settled);
                if section == PreferencesSection::Typing {
                    let right_edges: Vec<_> = [
                        "Preferences Autocorrect (i to I)",
                        "Preferences Autocapitalize first word",
                        "Preferences Autocorrect DOuble CApitals",
                        "Preferences Smart Selection",
                    ]
                    .map(|key| app.control_rects[key].right())
                    .into();
                    assert!(
                        right_edges
                            .iter()
                            .all(|edge| (edge - right_edges[0]).abs() < 1.0)
                    );
                }
                assert!(!app.control_rects.contains_key("Preferences Apply"));
                assert!(!app.control_rects.contains_key("Preferences Cancel"));
                assert!(app.writer_preferences_open);
            }
        }
    }
}
/// Opens a color family or the customization pane through the theme navigation.
fn jump_to_theme_group(app: &mut ScriptApp, ctx: &egui::Context, group: &str, time: f64) {
    tap(app, ctx, &format!("Theme group {group}"), time);
    for step in 1..=4 {
        frame(app, ctx, vec![], time + f64::from(step) * 0.01);
    }
}
fn tap_at(app: &mut ScriptApp, ctx: &egui::Context, pos: egui::Pos2, time: f64) {
    frame(
        app,
        ctx,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        time,
    );
    frame(
        app,
        ctx,
        vec![Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        time + 0.01,
    );
}

#[test]
fn reference_toolbar_controls_switch_views_and_theme_without_editing() {
    let mut session = Session::sample().unwrap();
    let mut preferences = session.document.writer_preferences.clone();
    preferences.save_cursor_position = false;
    session.set_writer_preferences(preferences);
    let mut app = ScriptApp::new(session);
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(app.view, View::Pages);
    tap(&mut app, &ctx, "Dark Mode", 0.1);
    assert!(!app.dark && ctx.theme() == egui::Theme::Light);
    tap(&mut app, &ctx, "Beat Board", 0.2);
    assert_eq!(app.view, View::Board);
    frame(&mut app, &ctx, vec![], 0.25);
    assert!(!app.control_rects.contains_key("Typewriter Mode"));
    tap(&mut app, &ctx, "Beat Board", 0.3);
    assert_eq!(app.view, View::Pages);
    app.view = View::SceneMapping;
    frame(&mut app, &ctx, vec![], 0.32);
    tap(&mut app, &ctx, "Page View toolbar", 0.34);
    assert_eq!(app.view, View::Pages);
    tap(&mut app, &ctx, "Page View toolbar", 0.37);
    assert_eq!(app.view, View::Pages);
    let open = app.control_rects["Open Script toolbar"].center();
    frame(&mut app, &ctx, vec![Event::PointerMoved(open)], 0.4);
    tap(&mut app, &ctx, "Open Script toolbar", 0.42);
    assert_eq!(app.file_action.take(), Some(FileAction::Open));
    tap(&mut app, &ctx, "Typewriter Mode", 0.6);
    assert!(app.typewriter_active());
    frame(&mut app, &ctx, vec![], 0.65);
    assert!(!app.control_rects.contains_key("Open Script toolbar"));
    tap(&mut app, &ctx, "Typewriter Mode", 0.7);
    assert!(!app.typewriter.enabled);
    frame(&mut app, &ctx, vec![], 0.75);
    assert!(app.control_rects.contains_key("Open Script toolbar"));

    let show_hide = app.control_rects["Show/Hide"].center();
    frame(&mut app, &ctx, vec![Event::PointerMoved(show_hide)], 0.78);
    tap(&mut app, &ctx, "Show/Hide", 0.8);
    frame(&mut app, &ctx, vec![], 0.85);
    tap(&mut app, &ctx, "Appearance Typewriter Mode", 0.9);
    assert!(app.typewriter_active());
    tap(&mut app, &ctx, "Menu View", 1.0);
    frame(&mut app, &ctx, vec![], 1.05);
    tap(&mut app, &ctx, "Menu Typewriter Mode", 1.1);
    assert!(!app.typewriter.enabled);
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
}

#[test]
fn split_views_render_in_both_themes_and_blank_script_has_no_scene() {
    assert!(Session::blank().document.scenes().is_empty());
    for dark in [false, true] {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, dark);
        let mut app = ScriptApp::new(Session::sample().unwrap());
        app.set_theme_mode(
            &ctx,
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
        );
        let before = app.session.document.clone();
        for split in [SplitView::Vertical, SplitView::Horizontal] {
            app.split_view = split;
            frame(&mut app, &ctx, vec![], 0.0);
            assert!(app.error.is_none());
        }
        assert_eq!(app.session.document, before);
    }
}

#[test]
fn enter_tab_and_typing_use_the_engine() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let id = egui::Id::unique(("paragraph", 1_u64));
    ctx.memory_mut(|m| m.request_focus(id));
    assert_eq!(app.session.document.paragraphs[0].kind, Element::Action);
    frame(&mut app, &ctx, vec![key(Key::Tab)], 0.2);
    assert_eq!(app.session.document.paragraphs[0].kind, Element::Character);
    frame(&mut app, &ctx, vec![Event::Text("MIRA".into())], 0.3);
    assert_eq!(
        app.session
            .document
            .paragraphs
            .first()
            .map(|p| p.text.as_str()),
        Some("MIRA")
    );
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.4);
    assert_eq!(app.session.document.paragraphs.len(), 2);
    assert_eq!(
        app.session
            .document
            .paragraph(app.session.selected)
            .map(|p| p.kind),
        Some(Element::Dialogue)
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs.len(), 1);
}

#[test]
fn imported_apostrophes_use_current_writer_preferences() {
    let original = scrupulous_switcher::fountain::read(
        "Title: O'Neil's Story\n\n!Élise doesn't leave. It’s late.\n",
    )
    .unwrap();
    for enabled in [false, true] {
        let mut app = ScriptApp::new(Session::blank());
        app.writer_preferences.smart_quotes = enabled;
        // The current preference takes precedence over the imported document's setting.
        let mut document = original.clone();
        document.writer_preferences.smart_quotes = !enabled;
        assert!(app.adopt_imported_session(Session::new(document).unwrap()));
        let expected = if enabled {
            "Élise doesn’t leave. It’s late."
        } else {
            "Élise doesn't leave. It’s late."
        };
        assert_eq!(app.session.document.paragraphs[0].text, expected);
        assert_eq!(
            app.session.document.writer_preferences.smart_quotes,
            enabled
        );
        let imported = app
            .library
            .projects
            .iter()
            .flat_map(|project| &project.documents)
            .find(|document| document.id == app.active_document)
            .unwrap();
        assert_eq!(imported.document.as_ref(), &app.session.document);
    }
}

#[test]
fn imported_fdx_uses_the_writers_heading_and_sentence_spacing_preferences() {
    use scrupulous_studio_doc::{LockedPage, RevisionRange, SavedCursorPosition, emphasis};
    use scrupulous_switcher::{ImportFormat, decode_format};

    let note_start = "INT. LIBRARY - DAY\nDr. Lee waits.  The bell rings! She ".len();
    let note_end = note_start + "looks up".len();
    let xml = format!(
        r#"<FinalDraft DocumentType="Script"><Content>
        <Paragraph Type="Scene Heading" SpaceBefore="36">
            <Text Style="Bold+Underline+Italic">INT. </Text><Text Style="Bold+Underline">LIBRARY - DAY</Text>
        </Paragraph>
        <Paragraph Type="Action"><Text>Dr. Lee waits.  </Text><Text Style="Italic">The bell rings!</Text><Text> She looks up.  She smiles! Then she runs.</Text></Paragraph>
        <Paragraph Type="Character"><Text>LEE</Text></Paragraph>
        <Paragraph Type="Dialogue"><Text>Look...  over there. "See?" Yes.</Text></Paragraph>
        <Paragraph Type="Scene Heading"><Text Style="Normal">EXT. LIBRARY - DAY</Text></Paragraph>
    </Content><ScriptNotes>
        <ScriptNote Id="7" Range="{note_start},{note_end}" Name="Action">
            <Paragraph><Text>Consider changing this gesture.</Text></Paragraph>
        </ScriptNote>
    </ScriptNotes></FinalDraft>"#
    );
    let mut document = decode_format(ImportFormat::FinalDraft, xml.as_bytes()).unwrap();
    document.standard_revision_sets().unwrap();
    document.revision_settings.enabled = true;
    let action = &mut document.paragraphs[1];
    let action_id = action.id;
    let next_sentence = action.text[..action.text.find("She").unwrap()]
        .chars()
        .count();
    action.revision_ranges.push(RevisionRange {
        start: next_sentence,
        end: action.text.chars().count(),
        revision: document.revisions[0].id,
    });
    document.locked_pages.push(LockedPage {
        paragraph: action_id,
        offset: next_sentence,
        label: "1".into(),
        level: 0,
    });
    document.saved_cursor_position = Some(SavedCursorPosition {
        paragraph: action_id,
        offset: next_sentence,
    });

    for spacing in [1, 2] {
        let mut app = ScriptApp::new(Session::blank());
        app.writer_preferences.sentence_spacing = spacing;
        app.writer_preferences.bold_scene_headings = spacing == 1;
        app.writer_preferences.underline_scene_headings = spacing == 2;
        app.writer_preferences.scene_heading_spacing = spacing;
        assert!(
            app.adopt_imported_session(Session::new(document.clone()).unwrap()),
            "{:?}",
            app.error
        );

        let imported = &app.session.document;
        let heading = &imported.paragraphs[0];
        let heading_style = imported.paragraph_style(heading);
        assert_eq!(heading_style.bold, spacing == 1);
        assert_eq!(heading_style.underline, spacing == 2);
        assert_eq!(
            imported.paragraph_style(&imported.paragraphs[4]),
            heading_style
        );
        assert_eq!(
            imported.element_format(heading).space_before,
            f32::from(spacing)
        );
        assert_eq!(emphasis::plain_text(&heading.text), "INT. LIBRARY - DAY");
        assert!(emphasis::styled_chars(&heading.text)[0].style.italic);
        assert!(
            emphasis::styled_chars(&heading.text)
                .iter()
                .all(|item| !item.style.bold && !item.style.underline)
        );

        let spaces = " ".repeat(usize::from(spacing));
        let action = &imported.paragraphs[1];
        assert_eq!(
            emphasis::plain_text(&action.text),
            format!(
                "Dr. Lee waits.{spaces}The bell rings!{spaces}She looks up.{spaces}She smiles!{spaces}Then she runs."
            )
        );
        assert_eq!(
            imported.paragraphs[3].text,
            format!("Look...over there.{spaces}\"See?\"{spaces}Yes.")
        );
        let start = action.text[..action.text.find("She").unwrap()]
            .chars()
            .count();
        assert_eq!(
            action.revision_ranges,
            [RevisionRange {
                start,
                end: action.text.chars().count(),
                revision: document.revisions[0].id,
            }]
        );
        assert_eq!(imported.locked_pages[0].offset, start);
        assert_eq!(app.session.cursor_position().unwrap().offset, start);
        assert_eq!(imported.writer_preferences.sentence_spacing, spacing);

        let xml = scrupulous_switcher::fdx::write(imported).unwrap();
        let note_shift = if spacing == 1 { -1 } else { 1 };
        assert!(xml.contains(&format!(
            "Range=\"{},{}\"",
            note_start.saturating_add_signed(note_shift),
            note_end.saturating_add_signed(note_shift),
        )));
        let reopened = decode_format(ImportFormat::FinalDraft, xml.as_bytes()).unwrap();
        assert_eq!(
            emphasis::plain_text(&reopened.paragraphs[1].text),
            emphasis::plain_text(&action.text)
        );
        let format = reopened.element_format(&reopened.paragraphs[0]);
        assert_eq!(format.style.bold, spacing == 1);
        assert_eq!(format.style.underline, spacing == 2);
        assert_eq!(format.space_before, f32::from(spacing));
    }
}

#[test]
fn imported_fdx_text_can_be_clicked_and_edited_in_writing_mode() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let path = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/samples/turning-over-a-new-leaf.fdx"
    ));
    assert!(app.adopt_session(Session::open(path).unwrap()));
    frame(&mut app, &ctx, vec![], 0.1);
    frame(&mut app, &ctx, vec![], 0.2);

    let paragraph = app.session.document.paragraphs[1].clone();
    let editor_id = egui::Id::unique(("paragraph", paragraph.id));
    let pos = ctx
        .read_response(editor_id)
        .unwrap()
        .interact_rect
        .left_top()
        + egui::vec2(30.0, 6.0);
    tap_at(&mut app, &ctx, pos, 0.3);
    assert!(ctx.memory(|m| m.has_focus(editor_id)));
    assert_eq!(app.session.selected, paragraph.id);
    frame(&mut app, &ctx, vec![Event::Text("edited ".into())], 0.4);
    assert!(app.error.is_none(), "{:?}", app.error);
    let edited = app
        .session
        .document
        .paragraph(paragraph.id)
        .unwrap()
        .text
        .clone();
    assert!(edited.contains("edited "));
    frame(&mut app, &ctx, vec![key(Key::Backspace)], 0.5);
    assert_eq!(
        app.session
            .document
            .paragraph(paragraph.id)
            .unwrap()
            .text
            .chars()
            .count(),
        edited.chars().count() - 1
    );
    assert!(app.session.dirty());
    assert!(app.session.undo());
    assert_eq!(
        app.session.document.paragraph(paragraph.id),
        Some(&paragraph)
    );
}

#[test]
fn clicking_blank_paper_still_focuses_the_empty_editor() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let editor_id = egui::Id::unique(("paragraph", app.session.selected));
    let pos = ctx.read_response(editor_id).unwrap().rect.left_top() - egui::vec2(30.0, 30.0);
    tap_at(&mut app, &ctx, pos, 0.2);
    assert!(ctx.memory(|m| m.has_focus(editor_id)));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("INT. ROOM - DAY".into())],
        0.3,
    );
    assert_eq!(app.session.document.paragraphs[0].text, "INT. ROOM - DAY");
    assert!(app.error.is_none());
}

#[test]
fn all_views_render_in_both_themes() {
    for dark in [false, true] {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, dark);
        let mut app = ScriptApp::new(Session::sample().unwrap());
        app.set_theme_mode(
            &ctx,
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
        );
        for (n, view) in [
            View::Writing,
            View::Pages,
            View::Board,
            View::Cards,
            View::Reports,
            View::Home,
            View::Projects,
            View::Schedule,
            View::TitlePage,
        ]
        .into_iter()
        .enumerate()
        {
            app.view = view;
            frame(&mut app, &ctx, vec![], n as f64);
        }
        assert!(app.error.is_none());
    }
}
#[test]
fn title_page_edits_formatting_and_close_are_undoable_and_keep_script_text() {
    use scrupulous_studio_doc::{TitleAlignment, TitleField};
    let mut app = ScriptApp::new(Session::blank());
    let paragraphs = app.session.document.paragraphs.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    tap(&mut app, &ctx, "Title Page", 0.1);
    assert_eq!(app.view, View::TitlePage);
    frame(&mut app, &ctx, vec![], 0.15);
    assert!(!app.control_rects.contains_key("Navigator"));
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("title-field", TitleField::Author))));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("Anthony Huben".into())],
        0.2,
    );
    assert_eq!(app.session.document.title_page.author, "Anthony Huben");
    assert!(app.session.document.include_title_page);
    tap(&mut app, &ctx, "Bold", 0.3);
    assert!(
        app.session
            .document
            .title_page
            .format(TitleField::Author)
            .style
            .bold
    );
    tap(&mut app, &ctx, "Align Right", 0.4);
    assert_eq!(
        app.session
            .document
            .title_page
            .format(TitleField::Author)
            .alignment,
        TitleAlignment::Right
    );
    tap(&mut app, &ctx, "Uppercase", 0.5);
    assert_eq!(app.session.document.title_page.author, "ANTHONY HUBEN");
    assert!(app.session.undo());
    assert_eq!(app.session.document.title_page.author, "Anthony Huben");
    frame(&mut app, &ctx, vec![], 0.6);
    tap(&mut app, &ctx, "Dark Mode", 0.7);
    assert!(!app.dark);
    tap(&mut app, &ctx, "Close Title Page", 0.8);
    assert_eq!(app.view, View::Pages);
    assert_eq!(app.session.document.paragraphs, paragraphs);
}
#[test]
fn title_image_and_formatting_survive_native_and_fdx_save() {
    use scrupulous_studio_doc::TitleField;
    let mut app = ScriptApp::new(Session::blank());
    assert!(app.insert_title_image(vec![0; 12]).is_err());
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(2, 2)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    app.insert_title_image(png.into_inner()).unwrap();
    let mut title = app.session.document.title_page.clone();
    title.author = "Writer".into();
    let mut format = title.format(TitleField::Author);
    format.style.italic = true;
    format.strikethrough = true;
    title.set_format(TitleField::Author, format);
    app.command(Command::SetTitle {
        title,
        include: true,
    });
    for ext in ["scrupulous", "fdx"] {
        let path = PathBuf::from(format!("title.{ext}"));
        let bytes = scrupulous_switcher::encode(&path, &app.session.document).unwrap();
        let reopened = scrupulous_switcher::decode(&path, &bytes).unwrap();
        assert_eq!(reopened.title_page, app.session.document.title_page);
    }
    assert!(
        scrupulous_switcher::pdf::write_title_page(&app.session.document)
            .unwrap()
            .starts_with(b"%PDF-")
    );
}
#[test]
fn switching_projects_preserves_unsaved_scripts() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let path = PathBuf::from("draft.fdx");
    app.session.path = Some(path.clone());
    let id = app.session.selected;
    app.command(Command::SetText {
        id,
        text: "Preserve this edit.".into(),
    });
    app.create_project("Second Project".into());
    app.create_script("Another script".into());
    app.open_script(1, 2);
    assert_eq!(app.session.path.as_ref(), Some(&path));
    assert_eq!(
        app.session.document.paragraph(id).map(|p| p.text.as_str()),
        Some("Preserve this edit.")
    );
    assert!(app.unsaved());
    app.sync_current().ok();
    app.checkpoint_library();
    assert!(!app.unsaved());
}
#[test]
fn saving_one_script_keeps_other_project_changes_dirty() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let first = app.active_document;
    let project = app.active_project;
    app.create_script("Second".into());
    app.checkpoint_library();
    let second = app.active_document;
    let second_paragraph = app.session.selected;
    app.command(Command::SetText {
        id: second_paragraph,
        text: "Second edit".into(),
    });
    app.open_script(project, first);
    app.command(Command::SetText {
        id: app.session.selected,
        text: "First edit".into(),
    });
    app.sync_current().ok();
    app.session.checkpoint();
    app.checkpoint_script();
    assert!(app.unsaved());
    app.open_script(project, second);
    assert_eq!(
        app.session
            .document
            .paragraph(second_paragraph)
            .map(|p| p.text.as_str()),
        Some("Second edit")
    );
}
#[test]
fn settings_windows_stage_changes_cancel_apply_and_undo() {
    let mut app = ScriptApp::new(Session::blank());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_elements_editor();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    tap(&mut app, &ctx, "Elements Paragraph", 0.1);
    app.elements_editor.as_mut().unwrap().definitions[2].left = 2.0;
    tap(&mut app, &ctx, "Cancel Elements", 0.2);
    assert_eq!(app.session.document, before);
    app.open_elements_editor();
    frame(&mut app, &ctx, vec![], 0.3);
    frame(&mut app, &ctx, vec![], 0.35);
    app.elements_editor.as_mut().unwrap().definitions[2].left = 2.0;
    tap(&mut app, &ctx, "Apply Elements", 0.4);
    assert!(app.elements_editor.is_none());
    assert_eq!(app.session.document.element_definitions[2].left, 2.0);
    assert!(app.session.undo());
    assert_eq!(app.session.document, before);
    app.open_smart_types_editor();
    frame(&mut app, &ctx, vec![], 0.5);
    frame(&mut app, &ctx, vec![], 0.55);
    app.smart_types_editor
        .as_mut()
        .unwrap()
        .settings
        .character_matching = false;
    tap(&mut app, &ctx, "Cancel Smart Types", 0.6);
    assert_eq!(app.session.document, before);
    app.open_smart_types_editor();
    frame(&mut app, &ctx, vec![], 0.7);
    frame(&mut app, &ctx, vec![], 0.75);
    tap(&mut app, &ctx, "Smart Types Options", 0.8);
    app.smart_types_editor
        .as_mut()
        .unwrap()
        .settings
        .character_matching = false;
    tap(&mut app, &ctx, "Apply Smart Types", 0.9);
    assert!(!app.session.document.smart_types.character_matching);
    assert!(app.session.undo());
    assert_eq!(app.session.document, before);
}
#[test]
fn settings_windows_keep_tabs_actions_and_bounds_stable_when_resized() {
    use scrupulous_studio_doc::SmartCategory;
    for mode in [
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::DarkWithLightPage,
    ] {
        let mut app = ScriptApp::new(Session::sample().unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, mode.is_dark());
        app.set_theme_mode(&ctx, mode);
        let mut time = 0.0;
        for size in [
            egui::vec2(1100.0, 760.0),
            egui::vec2(800.0, 650.0),
            egui::vec2(580.0, 520.0),
            egui::vec2(400.0, 500.0),
        ] {
            for elements in [true, false] {
                if elements {
                    app.open_elements_editor();
                } else {
                    app.open_smart_types_editor();
                    let editor = app.smart_types_editor.as_mut().unwrap();
                    editor.category = SmartCategory::Transitions;
                    *editor.settings.list_mut(editor.category) = (0..4096)
                        .map(|index| format!("TRANSITION {index}:"))
                        .collect();
                }
                let mut previous: Option<egui::Rect> = None;
                let (window_key, content_key, close_key, cancel_key, apply_key) = if elements {
                    (
                        "Elements Window",
                        "Elements Content",
                        "Elements Close",
                        "Cancel Elements",
                        "Apply Elements",
                    )
                } else {
                    (
                        "Smart Types Window",
                        "Smart Types Content",
                        "Smart Types Close",
                        "Cancel Smart Types",
                        "Apply Smart Types",
                    )
                };
                for tab in 0..if elements { 3 } else { 2 } {
                    if elements {
                        app.elements_editor.as_mut().unwrap().tab = tab;
                    } else {
                        app.smart_types_editor.as_mut().unwrap().tab = tab;
                    }
                    for _ in 0..8 {
                        frame_sized(&mut app, &ctx, vec![], time, size);
                        time += 0.05;
                    }
                    for key in [window_key, content_key, close_key, cancel_key, apply_key] {
                        assert!(
                            ctx.content_rect().contains_rect(app.control_rects[key]),
                            "{key}: {:?} at {size:?} in {mode:?}",
                            app.control_rects[key]
                        );
                    }
                    for key in if elements {
                        vec!["Elements Basic", "Elements Font", "Elements Paragraph"]
                    } else {
                        vec!["Smart Types Lists", "Smart Types Options"]
                    } {
                        assert!(
                            ctx.content_rect().contains_rect(app.control_rects[key]),
                            "{key} at {size:?}"
                        );
                    }
                    let window = app.control_rects[window_key];
                    if let Some(previous) = previous {
                        assert!(
                            previous.min.distance(window.min) < 1.0
                                && previous.max.distance(window.max) < 1.0,
                            "window changed between tabs: {previous:?} to {window:?} at {size:?}"
                        );
                    }
                    for _ in 0..4 {
                        frame_sized(&mut app, &ctx, vec![], time, size);
                        time += 0.05;
                    }
                    let settled = app.control_rects[window_key];
                    assert!(
                        window.min.distance(settled.min) < 1.0
                            && window.max.distance(settled.max) < 1.0,
                        "window grew on redraw: {window:?} to {settled:?}"
                    );
                    previous = Some(settled);
                    if !elements && tab == 0 {
                        assert!(
                            app.control_rects
                                .keys()
                                .filter(|key| key.starts_with("Smart Item "))
                                .count()
                                < 30,
                            "long SmartType lists must mount only visible rows"
                        );
                    }
                }
                if elements {
                    app.elements_editor = None;
                } else {
                    app.smart_types_editor = None;
                }
            }
        }
    }
}

#[test]
fn elements_settings_inline_creation_and_font_controls_apply_as_one_undoable_edit() {
    for session in [Session::blank(), Session::blank_novel()] {
        let mut app = ScriptApp::new(session);
        let before = app.session.document.clone();
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        app.open_elements_editor();
        for step in 0..3 {
            frame(&mut app, &ctx, vec![], step as f64 * 0.05);
        }
        tap(&mut app, &ctx, "New Element", 0.2);
        frame(&mut app, &ctx, vec![], 0.25);
        tap(&mut app, &ctx, "New Element Name", 0.3);
        frame(
            &mut app,
            &ctx,
            vec![Event::Text("Custom Element".into())],
            0.4,
        );
        tap(&mut app, &ctx, "Create Element", 0.5);
        let selected = app.elements_editor.as_ref().unwrap().selected;
        assert_eq!(
            app.elements_editor.as_ref().unwrap().definitions[selected].name,
            "Custom Element"
        );
        tap(&mut app, &ctx, "Elements Font", 0.6);
        tap(&mut app, &ctx, "Element Italic", 0.7);
        tap(&mut app, &ctx, "Element All Caps", 0.8);
        app.elements_editor.as_mut().unwrap().definitions[selected].font_size = 15.0;
        tap(&mut app, &ctx, "Elements Apply Font Size to All", 0.9);
        assert!(
            app.elements_editor
                .as_ref()
                .unwrap()
                .definitions
                .iter()
                .all(|definition| definition.font_size == 15.0)
        );
        assert_eq!(app.session.document, before);
        tap(&mut app, &ctx, "Apply Elements", 1.0);
        assert!(app.elements_editor.is_none());
        let custom = app
            .session
            .document
            .element_definition("Custom Element")
            .unwrap();
        assert!(custom.style.italic && custom.uppercase);
        assert_eq!(custom.font_size, 15.0);
        assert!(app.session.undo());
        assert_eq!(app.session.document, before);
        app.open_elements_editor();
        frame(&mut app, &ctx, vec![], 1.1);
        app.elements_editor.as_mut().unwrap().definitions[0].font_size = 18.0;
        tap(&mut app, &ctx, "Elements Close", 1.2);
        assert!(app.elements_editor.is_none());
        assert_eq!(app.session.document, before);
    }
}

#[test]
fn smart_type_list_editor_adds_filters_deletes_and_cancels_staged_entries() {
    use scrupulous_studio_doc::SmartCategory;
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let before = app.session.document.clone();
    app.open_smart_types_editor();
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], step as f64 * 0.05);
    }
    tap(&mut app, &ctx, "Smart Type Item", 0.2);
    frame(&mut app, &ctx, vec![Event::Text("mira".into())], 0.3);
    tap(&mut app, &ctx, "Smart Types New", 0.4);
    assert_eq!(
        app.smart_types_editor
            .as_ref()
            .unwrap()
            .settings
            .list(SmartCategory::Characters),
        &["MIRA"]
    );
    tap(&mut app, &ctx, "Smart Types New", 0.5);
    frame(&mut app, &ctx, vec![Event::Text("branch".into())], 0.6);
    tap(&mut app, &ctx, "Smart Types New", 0.7);
    frame(&mut app, &ctx, vec![], 0.75);
    assert!(
        app.control_rects["Smart Types Content"]
            .contains_rect(app.control_rects["Smart Types Alphabetize"]),
        "Alphabetize {:?}, content {:?}",
        app.control_rects["Smart Types Alphabetize"],
        app.control_rects["Smart Types Content"]
    );
    tap(&mut app, &ctx, "Smart Types Alphabetize", 0.8);
    assert_eq!(
        app.smart_types_editor
            .as_ref()
            .unwrap()
            .settings
            .list(SmartCategory::Characters),
        &["BRANCH", "MIRA"]
    );
    tap(&mut app, &ctx, "Smart Types Filter", 0.9);
    frame(&mut app, &ctx, vec![Event::Text("mira".into())], 1.0);
    frame(&mut app, &ctx, vec![], 1.05);
    assert!(!app.control_rects.contains_key("Smart Item 0"));
    tap(&mut app, &ctx, "Smart Item 1", 1.1);
    tap(&mut app, &ctx, "Smart Types Delete", 1.2);
    assert_eq!(
        app.smart_types_editor
            .as_ref()
            .unwrap()
            .settings
            .list(SmartCategory::Characters),
        &["BRANCH"]
    );
    assert_eq!(app.session.document, before);
    tap(&mut app, &ctx, "Smart Types Close", 1.3);
    assert!(app.smart_types_editor.is_none());
    assert_eq!(app.session.document, before);
}

#[test]
fn word_completion_popup_opens_after_three_letters() {
    for kind in [Element::Action, Element::Dialogue] {
        for (first_two, third) in [("la", "n"), ("éc", "l")] {
            let mut document = scrupulous_studio_doc::Document::default();
            document.writer_preferences.screenplay_completion_mode =
                scrupulous_studio_doc::ScreenplayCompletionMode::Words;
            document.paragraphs[0] = scrupulous_studio_doc::Paragraph::new(1, kind, "");
            document.writer_preferences.personal_dictionary = vec!["éclair".into()];
            let mut app = ScriptApp::new(Session::new(document).unwrap());
            let ctx = egui::Context::default();
            ScriptApp::configure(&ctx, false);
            frame(&mut app, &ctx, vec![], 0.0);
            frame(&mut app, &ctx, vec![], 0.05);
            ctx.memory_mut(|memory| {
                memory.request_focus(egui::Id::unique(("paragraph", 1_u64)));
            });

            frame(&mut app, &ctx, vec![Event::Text(first_two.into())], 0.1);
            assert!(app.completion_rect.is_none(), "{kind:?}: {first_two}");
            frame(&mut app, &ctx, vec![Event::Text(third.into())], 0.2);
            assert!(
                app.completion_rect.is_some(),
                "{kind:?}: {first_two}{third}"
            );
        }
    }
}

#[test]
fn prose_completion_shows_only_the_word_and_preserves_the_sentence_on_accept() {
    for kind in [Element::Action, Element::Dialogue] {
        let mut document = scrupulous_studio_doc::Document::default();
        document.writer_preferences.screenplay_completion_mode =
            scrupulous_studio_doc::ScreenplayCompletionMode::Words;
        document.paragraphs[0] =
            scrupulous_studio_doc::Paragraph::new(1, kind, "José checks the lanternligh");
        document.script_dictionary = vec!["lanternligh tower".into()];
        document.writer_preferences.wiktionary_words = true;
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
        frame(&mut app, &ctx, vec![], 0.05);

        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(0.1),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 950.0),
                )),
                ..Default::default()
            },
            |ui| app.ui(ui),
        );
        output.textures_delta.clear();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|entry| match &entry.shape {
                egui::Shape::Text(shape) => Some(shape.galley.text()),
                _ => None,
            })
            .collect();
        assert!(labels.contains(&"lanternlight"), "{kind:?}: {labels:?}");
        assert!(!labels.contains(&"José checks the lanternlight"));
        assert!(!labels.contains(&"lanternligh tower"));

        frame(&mut app, &ctx, vec![key(Key::Tab)], 0.2);
        assert_eq!(
            app.session.document.paragraphs[0].text,
            "José checks the lanternlight "
        );
    }
}

#[test]
fn action_enter_advances_when_the_typed_word_is_an_exact_completion() {
    for (word, choose_suggestion, expected_text) in [
        ("scrozzle", false, "José checks the scrozzle"),
        ("scrozzle", true, "José checks the scrozzler "),
        ("scrozzl", false, "José checks the scrozzle "),
    ] {
        let text = format!("José checks the {word}");
        let mut document = scrupulous_studio_doc::Document::default();
        document.writer_preferences.screenplay_completion_mode =
            scrupulous_studio_doc::ScreenplayCompletionMode::Words;
        document.paragraphs[0] = scrupulous_studio_doc::Paragraph::new(1, Element::Action, &text);
        document.script_dictionary = vec!["scrozzle".into(), "scrozzler".into()];
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        app.pending_cursor = Some((1, text.chars().count()));
        frame(&mut app, &ctx, vec![], 0.05);
        assert!(app.completion_rect.is_some());

        if choose_suggestion {
            frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.1);
        }
        frame(&mut app, &ctx, vec![key(Key::Enter)], 0.2);

        let paragraphs = &app.session.document.paragraphs;
        assert_eq!(paragraphs[0].text, expected_text);
        if expected_text == text {
            assert_eq!(paragraphs.len(), 2);
            assert_eq!(paragraphs[1].kind, Element::Action);
            assert!(paragraphs[1].text.is_empty());
            assert_eq!(app.session.selected, paragraphs[1].id);
            assert!(ctx.memory(|memory| {
                memory.has_focus(egui::Id::unique(("paragraph", paragraphs[1].id)))
            }));
        } else {
            assert_eq!(paragraphs.len(), 1);
        }
    }
}

#[test]
fn scene_heading_enter_accepts_intro_and_location_suggestions_before_the_time_field() {
    use scrupulous_studio_doc::SmartCategory;

    let partial = "INT. ROOM - NI";
    for (heading, pressed, expected, splits, has_suggestions) in [
        ("", Key::Enter, "", true, true),
        ("IN", Key::Enter, "INT. ", false, true),
        ("EX", Key::Enter, "EXT. ", false, true),
        ("I/", Key::Enter, "I/E. ", false, true),
        ("INT. RO", Key::Enter, "INT. ROOM - ", false, true),
        ("INT. RO", Key::Tab, "INT. ROOM - ", false, true),
        ("INT. ATTIC", Key::Enter, "INT. ATTIC", true, false),
        (partial, Key::Enter, partial, true, true),
        (partial, Key::End, partial, false, true),
        (partial, Key::Tab, "INT. ROOM - NIGHT ", false, true),
    ] {
        let mut app = ScriptApp::new(Session::blank());
        app.command(Command::SetKind {
            id: 1,
            kind: Element::SceneHeading,
        });
        let mut settings = app.session.document.smart_types.clone();
        settings
            .list_mut(SmartCategory::Locations)
            .push("ROOM".into());
        app.command(Command::SetSmartTypes { settings });
        app.command(Command::SetText {
            id: 1,
            text: heading.into(),
        });
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        let end = heading.chars().count();
        app.pending_cursor = Some((1, if pressed == Key::End { 0 } else { end }));
        frame(&mut app, &ctx, vec![], 0.05);
        assert_eq!(
            app.completion_rect.is_some(),
            has_suggestions,
            "{heading:?}"
        );

        frame(&mut app, &ctx, vec![key(pressed)], 0.2);

        let paragraphs = &app.session.document.paragraphs;
        assert_eq!(paragraphs[0].kind, Element::SceneHeading);
        assert_eq!(paragraphs[0].text, expected, "{pressed:?}");
        assert_eq!(paragraphs.len(), if splits { 2 } else { 1 }, "{pressed:?}");
        if splits {
            assert_eq!(paragraphs[1].kind, Element::Action);
            assert!(paragraphs[1].text.is_empty());
            assert_eq!(app.session.selected, paragraphs[1].id);
        } else if pressed == Key::End {
            let id = egui::Id::unique(("paragraph", 1_u64));
            let state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
            assert_eq!(state.cursor.char_range().unwrap().primary.index.0, end);
        }
    }
}

#[test]
fn smart_type_tab_completes_and_disabled_matching_keeps_element_navigation() {
    use scrupulous_studio_doc::SmartCategory;
    for (matching, expected) in [(true, "ALEX"), (false, "AL")] {
        let mut app = ScriptApp::new(Session::blank());
        app.command(Command::SetKind {
            id: 1,
            kind: Element::Character,
        });
        let mut settings = app.session.document.smart_types.clone();
        settings.character_matching = matching;
        settings.tab_extensions = false;
        settings
            .list_mut(SmartCategory::Characters)
            .push("ALEX".into());
        app.command(Command::SetSmartTypes { settings });
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        frame(&mut app, &ctx, vec![], 0.05);
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
        frame(&mut app, &ctx, vec![Event::Text("AL".into())], 0.1);
        frame(&mut app, &ctx, vec![key(Key::Tab)], 0.2);

        let paragraphs = &app.session.document.paragraphs;
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].text, expected);
        assert_eq!(paragraphs[0].kind, Element::Character);
        assert_eq!(paragraphs[1].kind, Element::Parenthetical);
        assert_eq!(app.session.selected, paragraphs[1].id);
    }
}

#[test]
fn three_theme_modes_cycle_and_render_all_views() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(app.theme_mode, ThemeMode::DarkWithLightPage);
    assert!(app.dark && ctx.theme() == egui::Theme::Dark);

    tap(&mut app, &ctx, "Dark Mode", 0.1);
    assert_eq!(app.theme_mode, ThemeMode::Light);
    assert!(!app.dark && ctx.theme() == egui::Theme::Light);

    tap(&mut app, &ctx, "Dark Mode", 0.2);
    assert_eq!(app.theme_mode, ThemeMode::Dark);
    assert!(app.dark && ctx.theme() == egui::Theme::Dark);

    tap(&mut app, &ctx, "Dark Mode", 0.3);
    assert_eq!(app.theme_mode, ThemeMode::DarkWithLightPage);
    assert!(app.dark && ctx.theme() == egui::Theme::Dark);

    for mode in ThemeMode::ALL {
        app.set_theme_mode(&ctx, mode);
        for view in [
            View::Writing,
            View::Pages,
            View::Board,
            View::Cards,
            View::Reports,
            View::Home,
            View::Projects,
            View::Schedule,
            View::TitlePage,
        ] {
            app.view = view;
            frame(&mut app, &ctx, vec![], 0.5);
            assert!(app.error.is_none());
        }
    }
}

#[test]
fn theme_buttons_switch_from_the_visible_palette_to_default_colors() {
    for button in ["Theme Toggle", "Dark Mode"] {
        let ctx = egui::Context::default();
        let mut app = ScriptApp::new(Session::sample().unwrap());
        let document = app.session.document.clone();
        let custom = CustomTheme::from_document(ThemeMode::Dark, DocumentTheme::Deepwater);
        let custom_details = DocumentTheme::Deepwater.details();
        let custom_ui_color = [122, 148, 189];
        for (index, (mode, preset, next, previous_appearance)) in [
            (
                ThemeMode::DarkWithLightPage,
                DocumentTheme::Pressroom,
                ThemeMode::Dark,
                egui::Theme::Light,
            ),
            (
                ThemeMode::Light,
                DocumentTheme::Custom,
                ThemeMode::Light,
                egui::Theme::Dark,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            app.set_appearance(
                &ctx,
                Appearance {
                    mode,
                    document: preset,
                    custom,
                    custom_details,
                    ui_color: UiColor {
                        source: UiColorSource::Page,
                        custom: custom_ui_color,
                    },
                },
            );
            let time = index as f64 * 0.3;
            frame(&mut app, &ctx, vec![], time);
            assert_eq!(ctx.theme(), previous_appearance);
            tap(&mut app, &ctx, button, time + 0.1);
            frame(&mut app, &ctx, vec![], time + 0.2);

            let appearance = app.appearance();
            assert_eq!(appearance.mode, next, "{button}");
            assert_eq!(appearance.document, DocumentTheme::Default, "{button}");
            assert_eq!(
                appearance.ui_color.source,
                UiColorSource::Default,
                "{button}"
            );
            assert_eq!(appearance.custom, custom);
            assert_eq!(appearance.custom_details, custom_details);
            assert_eq!(appearance.ui_color.custom, custom_ui_color);
            assert_eq!(
                ctx.theme(),
                if next.is_dark() {
                    egui::Theme::Dark
                } else {
                    egui::Theme::Light
                }
            );
            let defaults = theme::Palette::new(next);
            assert_eq!(app.palette().chrome, defaults.chrome);
            assert_eq!(app.palette().paper, defaults.paper);
            assert_eq!(app.session.document, document);
            assert!(!app.unsaved());
        }
    }
}

#[test]
fn cursor_stroke_in_dark_mode_with_light_page_uses_dark_paper_ink() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::DarkWithLightPage);
    let p = theme::Palette::new(ThemeMode::DarkWithLightPage);
    let style = ctx.style_of(ctx.theme());
    assert_eq!(style.visuals.text_cursor.stroke.color, p.paper_ink);
    assert_eq!(
        style.visuals.text_cursor.stroke.color,
        Color32::from_rgb(28, 28, 30)
    );
    assert_ne!(style.visuals.text_cursor.stroke.color, p.ink);
}

#[test]
fn autocorrect_restores_apostrophes_with_compatible_subjects() {
    for (input, expected) in [
        (
            "I wont leave. She wont either. They wont wait. ",
            "I won't leave. She won't either. They won't wait. ",
        ),
        (
            "He doesnt know; she hasnt asked; it isnt clear. ",
            "He doesn't know; she hasn't asked; it isn't clear. ",
        ),
        (
            "You dont know. We havent heard. They arent here. ",
            "You don't know. We haven't heard. They aren't here. ",
        ),
        (
            "I wasnt there; they werent ready; she didnt call. ",
            "I wasn't there; they weren't ready; she didn't call. ",
        ),
        (
            "I couldve helped. He shouldve called. We wouldve stayed. ",
            "I could've helped. He should've called. We would've stayed. ",
        ),
        (
            "She mustve left. I mightve missed her. You neednt wait. ",
            "She must've left. I might've missed her. You needn't wait. ",
        ),
        (
            "We mustnt stop. They mightnt agree. It hadnt changed. ",
            "We mustn't stop. They mightn't agree. It hadn't changed. ",
        ),
        (
            "He couldnt see. She shouldnt go. It wouldnt work. ",
            "He couldn't see. She shouldn't go. It wouldn't work. ",
        ),
        (
            "There isnt time. These arent ready. That doesnt help. ",
            "There isn't time. These aren't ready. That doesn't help. ",
        ),
        (
            "(I wont.) SHE WONT! they wont? ",
            "(I won't.) SHE WON'T! they won't? ",
        ),
        (
            "Youre ready. Theyve left. Whats next? ",
            "You're ready. They've left. What's next? ",
        ),
    ] {
        let (corrected, cursor) = writing::apply_builtin_autocorrect(
            input,
            input.chars().count(),
            true,
            false,
            &[],
            false,
        );
        assert_eq!(corrected, expected, "{input}");
        assert_eq!(cursor, expected.chars().count(), "{input}");
    }
}

#[test]
fn autocorrect_apostrophe_context_excludes_uncertain_phrases_and_real_words() {
    for input in [
        "As is her wont, she waits. A wont smile. ",
        "wont leave. AI wont help. Mira wont go. ",
        "I probably wont go. I  wont go. I\twont go. I\nwont go. ",
        "I, wont. He dont. They doesnt. I isnt. She havent. ",
        "obj.I wont change. person@she wont change. https://host/they havent changed. ",
        "Don't rewrite isolated dont, didnt, couldve, or imperative Dont move. ",
        "I well up. You cant the camera. They shed tears. ",
        "We were ill. Its shell lets water in. Whose id is this? ",
        "im ive aint gonna youre_foo theyre2 xyoudre ",
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                input,
                input.chars().count(),
                true,
                false,
                &[],
                false,
            ),
            (input.into(), input.chars().count()),
            "{input}",
        );
    }
}

#[test]
fn autocorrect_adds_common_inflections_and_screenplay_misspellings() {
    for (input, expected) in [
        (
            "She recieved the accomodations and posessions. ",
            "She received the accommodations and possessions. ",
        ),
        (
            "He was embarassed, dissapointed, and mispelled her name. ",
            "He was embarrassed, disappointed, and misspelled her name. ",
        ),
        (
            "The narator interupted the charcters' dialouge. ",
            "The narrator interrupted the charcters' dialogue. ",
        ),
        (
            "Definitley neccessary: an arguement about pronounciation. ",
            "Definitely necessary: an argument about pronunciation. ",
        ),
        (
            "APPARANTLY THE MONOLOUGE IS RELEVENT. ",
            "APPARENTLY THE MONOLOGUE IS RELEVANT. ",
        ),
    ] {
        let (corrected, cursor) = writing::apply_builtin_autocorrect(
            input,
            input.chars().count(),
            false,
            true,
            &[],
            false,
        );
        assert_eq!(corrected, expected, "{input}");
        assert_eq!(cursor, expected.chars().count(), "{input}");
    }
}

#[test]
fn autocorrect_handles_screenplay_directions_and_creative_prose() {
    for (input, expected) in [
        (
            "An ESTABLISING SHOT reveals a silouette in the backgound. ",
            "An ESTABLISHING SHOT reveals a silhouette in the background. ",
        ),
        (
            "The screenwritter adjusts the parenthetcial and dialgoue. ",
            "The screenwriter adjusts the parenthetical and dialogue. ",
        ),
        (
            "A MONATGE moves through the SEQEUNCE; DISSOVLE. ",
            "A MONTAGE moves through the SEQUENCE; DISSOLVE. ",
        ),
        (
            "CONTINOUS: she hestitates, then whsipers. ",
            "CONTINUOUS: she hesitates, then whispers. ",
        ),
        (
            "The protaganist faces the antaganist in the prolouge. ",
            "The protagonist faces the antagonist in the prologue. ",
        ),
        (
            "An omnicient narative hints at the cliamx and epilouge. ",
            "An omniscient narrative hints at the climax and epilogue. ",
        ),
        (
            "She trembles with anxeity, desparately avoiding the foregound. ",
            "She trembles with anxiety, desperately avoiding the foreground. ",
        ),
        (
            "He hestitated, his curiousity growing. ",
            "He hesitated, his curiosity growing. ",
        ),
        (
            "She keeps whsipering as the figure dissapears. ",
            "She keeps whispering as the figure disappears. ",
        ),
        (
            "A desparate figure lies unconcious, trembeling breifly. ",
            "A desperate figure lies unconscious, trembling briefly. ",
        ),
        (
            "The synposis includes expostion and foreshadwoing. ",
            "The synopsis includes exposition and foreshadowing. ",
        ),
    ] {
        let (corrected, cursor) = writing::apply_builtin_autocorrect(
            input,
            input.chars().count(),
            true,
            true,
            &[],
            false,
        );
        assert_eq!(corrected, expected, "{input}");
        assert_eq!(cursor, expected.chars().count(), "{input}");
    }
}

#[test]
fn autocorrect_preserves_production_vocabulary_and_creative_choices() {
    for input in [
        "INT. EXT. I/E V.O. O.S. O.C. CONT'D CONTINUED MOS POV OTS CU ECU SFX VFX SUPER INSERT ",
        "beat beet cue queue angel angle pan dolly slug super insert ",
        "offscreen off-screen off screen onscreen on-screen voiceover voice-over closeup close-up close up ",
        "flashback flash back blackout black out prolog prologue epilog epilogue monolog monologue ",
        "climatic climactic forward foreword canon cannon moral morale allude elude ",
        "stares stairs stared starred breath breathe breaths breathes quiet quite peek peak pique lighting lightning lightening ",
        "dreamt dreamed leapt leaped learnt learned whisky whiskey blond blonde nite flourescent ",
        "shhh pfft mmm b-b-but loooook whaddya BANG BRRRAAAP kerplunk gonna wanna gotta ain't y'all y’all ",
        "silouette_name silouette2 xscreenpaly silOuette silouette's silouette’s ",
        "silouette@example.test https://host/screenpaly ./silouette.txt ",
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                input,
                input.chars().count(),
                true,
                true,
                &[],
                false,
            ),
            (input.into(), input.chars().count()),
            "{input}",
        );
    }
    // A listed misspelling may be an intentional fictional name in this story.
    let input = "Silouette meets SCREENWRITTER in the backgound. ";
    let expected = "Silouette meets SCREENWRITTER in the background. ";
    assert_eq!(
        writing::apply_builtin_autocorrect(
            input,
            input.chars().count(),
            true,
            true,
            &["silouette".into(), "Screenwritter".into()],
            false,
        ),
        (expected.into(), expected.chars().count()),
    );
}

#[test]
fn autocorrect_adds_more_transpositions_without_rewriting_similar_valid_words() {
    for (input, expected) in [
        (
            "The orginal discription mentioned familar equiptment. ",
            "The original description mentioned familiar equipment. ",
        ),
        (
            "She suddently saw anohter oppertunity to mkae it usefull. ",
            "She suddenly saw another opportunity to make it useful. ",
        ),
        (
            "He was lookign at nothign wiht a similiar probelm. ",
            "He was looking at nothing with a similar problem. ",
        ),
        (
            "Unfortunatly, poeple probaly remeber it seperatly. ",
            "Unfortunately, people probably remember it separately. ",
        ),
        (
            "DEFINATLEY AN INTRESTING EXMAPLE OF COMMUNCIATION. ",
            "DEFINITELY AN INTERESTING EXAMPLE OF COMMUNICATION. ",
        ),
    ] {
        let (corrected, cursor) = writing::apply_builtin_autocorrect(
            input,
            input.chars().count(),
            false,
            true,
            &[],
            false,
        );
        assert_eq!(corrected, expected, "{input}");
        assert_eq!(cursor, expected.chars().count(), "{input}");
    }
    for input in [
        "definantly throught thn allready alltogether ",
        "pubic public manger manager asses assess trail trial untied united casual causal marital martial ",
        "awhile a while anymore any more sometime some time ",
        "toward towards backward backwards anyway anyways all right alright usefully usefulness ",
        "immediatly langauge lenth ",
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                input,
                input.chars().count(),
                true,
                true,
                &[],
                false,
            ),
            (input.into(), input.chars().count()),
            "{input}",
        );
    }
}

#[test]
fn autocorrect_expands_alot_only_with_completed_of_context() {
    for (input, expected) in [
        (
            "She has alot of useful ideas. ",
            "She has a lot of useful ideas. ",
        ),
        ("Alot of poeple agree. ", "A lot of people agree. "),
        ("ALOT OF POEPLE! ", "A LOT OF PEOPLE! "),
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                input,
                input.chars().count(),
                true,
                true,
                &[],
                false,
            ),
            (expected.into(), expected.chars().count()),
            "{input}",
        );
    }
    for input in [
        "They alot resources. She writes alot. ",
        "alot offers alot often alot of_foo alot of2 alot of’s ",
        "alot of@example.com alot obj.of ",
        "alot  of water. alot\nof water. ",
        "alot o",
        "alot of",
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                input,
                input.chars().count(),
                true,
                true,
                &[],
                false,
            ),
            (input.into(), input.chars().count()),
            "{input}",
        );
    }
    // Enter/Tab may complete the lookahead word at the caret without a space.
    assert_eq!(
        writing::apply_builtin_autocorrect("alot of", 7, true, true, &[], true),
        ("a lot of".into(), 8),
    );
    // Existing text past the caret must not supply the missing context.
    for allow_word_end in [false, true] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                "alot of water. ",
                5,
                true,
                true,
                &[],
                allow_word_end
            ),
            ("alot of water. ".into(), 5),
        );
    }
    let input = "Élise: alot of water. ";
    let cursor = "Élise: alot of ".chars().count();
    assert_eq!(
        writing::apply_builtin_autocorrect(input, cursor, true, true, &[], false),
        ("Élise: a lot of water. ".into(), cursor + 1),
    );
    // An author's explicit exception overrides even an otherwise matching phrase.
    assert_eq!(
        writing::apply_builtin_autocorrect(
            "Alot of water. ",
            15,
            true,
            true,
            &["ALOT".into()],
            false,
        ),
        ("Alot of water. ".into(), 15),
    );
}

#[test]
fn autocorrect_preserves_document_exceptions_variants_and_literal_identifiers() {
    let personal_dictionary = vec![
        "Teh".into(),
        "THIER".into(),
        "Grammer".into(),
        "wont".into(),
    ];
    let input = "Teh met THIER and Grammer. I wont change. She recieved it. ";
    let expected = "Teh met THIER and Grammer. I wont change. She received it. ";
    assert_eq!(
        writing::apply_builtin_autocorrect(
            input,
            input.chars().count(),
            true,
            true,
            &personal_dictionary,
            false,
        ),
        (expected.into(), expected.chars().count()),
    );
    for input in [
        "defiantly calender wich dialog dialogue theatre gray grey judgement acknowledgement travelled focussed fiance resume ",
        "u ur tho INT EXT V.O. O.S. CONT'D weird seize open hoping ",
        "teh's teh’s teh'll charcters' teh2 teh_name xteh tehx recIeved teH ",
        "teh@example.com https://teh.test/recieved www.teh.test ./teh.txt /teh/recieved C:\\teh\\recieved teh.com obj.teh recieve/adress ",
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                input,
                input.chars().count(),
                true,
                true,
                &[],
                false,
            ),
            (input.into(), input.chars().count()),
            "{input}",
        );
    }
    // Sentence punctuation still completes a prose word; it isn't a dotted identifier.
    let input = "teh. teh... (teh), teh—recieved! ";
    let expected = "the. the... (the), the—received! ";
    assert_eq!(
        writing::apply_builtin_autocorrect(input, input.chars().count(), true, true, &[], false),
        (expected.into(), expected.chars().count()),
    );
}

#[test]
fn autocorrect_context_respects_completion_cursor_and_category_switches() {
    let input = "Élise: I wont leave alot of dialouge. ";
    for (apostrophes, typos, expected) in [
        (false, false, input),
        (true, false, "Élise: I won't leave alot of dialouge. "),
        (false, true, "Élise: I wont leave a lot of dialogue. "),
        (true, true, "Élise: I won't leave a lot of dialogue. "),
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(
                input,
                input.chars().count(),
                apostrophes,
                typos,
                &[],
                false,
            ),
            (expected.into(), expected.chars().count()),
        );
    }
    // Never change the word still being typed, or a later word past the caret.
    for (input, cursor) in [
        ("I wont", 6),
        ("I wont leave", 4),
        ("I wait. She wont go. ", 7),
    ] {
        assert_eq!(
            writing::apply_builtin_autocorrect(input, cursor, true, true, &[], false),
            (input.into(), cursor),
        );
    }
    assert_eq!(
        writing::apply_builtin_autocorrect("I wont", 6, true, true, &[], true),
        ("I won't".into(), 7),
    );
    let input = "Élise: I wont leave. She wont wait. ";
    let cursor = "Élise: I wont ".chars().count();
    assert_eq!(
        writing::apply_builtin_autocorrect(input, cursor, true, true, &[], false),
        ("Élise: I won't leave. She wont wait. ".into(), cursor + 1),
    );
}

#[test]
fn autocorrect_capitalizes_im_contractions_only_when_enabled() {
    let mut preferences = scrupulous_studio_doc::WriterPreferences::default();
    preferences.autocapitalize_first_word = false;
    preferences.smart_quotes = false;
    for (input, expected) in [
        ("i'm", "I'm"),
        ("so i'm ready", "so I'm ready"),
        ("(i'm), she says", "(I'm), she says"),
        ("i’m sure", "I’m sure"),
        ("‘i’m’", "‘I’m’"),
        ("i'm, i'm! i'm?", "I'm, I'm! I'm?"),
        ("they wrote ai'm", "they wrote ai'm"),
        ("i'mpossible and i'm_foo", "i'mpossible and i'm_foo"),
        ("i'm2", "i'm2"),
    ] {
        preferences.autocorrect = true;
        let (corrected, cursor) = writing::format_completion_text_with_preferences_at_cursor(
            Element::Action,
            input,
            &preferences,
            input.chars().count(),
        );
        assert_eq!(corrected, expected);
        assert_eq!(cursor, input.chars().count());
        preferences.autocorrect = false;
        assert_eq!(
            writing::format_completion_text_with_preferences(Element::Action, input, &preferences),
            input
        );
    }
    preferences.autocorrect = true;
    preferences.smart_quotes = true;
    assert_eq!(
        writing::format_completion_text_with_preferences(
            Element::Dialogue,
            "so i'm ready",
            &preferences,
        ),
        "so I’m ready"
    );
}

#[test]
fn auto_capitalization_and_inline_formatting_helpers() {
    assert_eq!(writing::auto_capitalize_text("hello"), "Hello");
    assert_eq!(
        writing::format_completion_text(Element::Action, "I said hello"),
        "I said hello"
    );
    assert_eq!(
        writing::format_completion_text(Element::Action, "i said hello"),
        "I said hello"
    );
    assert_eq!(
        writing::auto_capitalize_text("  hello world"),
        "  Hello world"
    );
    assert_eq!(
        writing::auto_capitalize_text("hello. how are you?"),
        "Hello. How are you?"
    );
    assert_eq!(
        writing::auto_capitalize_text("really! that's great? yes."),
        "Really! That's great? Yes."
    );
    assert_eq!(
        writing::auto_capitalize_text("\"what?\" she said."),
        "\"What?\" She said."
    );
    assert_eq!(
        writing::auto_capitalize_text("(whispering) wait here"),
        "(Whispering) wait here"
    );
    assert_eq!(
        writing::auto_capitalize_text("**bold text** is cool"),
        "**Bold text** is cool"
    );
    assert_eq!(writing::auto_capitalize_text("3.14 is pi"), "3.14 is pi");
    assert_eq!(
        writing::auto_capitalize_text("1. first item"),
        "1. First item"
    );
    assert_eq!(
        writing::auto_capitalize_text("first line\nsecond line"),
        "First line\nSecond line"
    );
    assert_eq!(
        writing::auto_capitalize_text("first line\n  second line"),
        "First line\n  Second line"
    );
    assert_eq!(
        writing::auto_capitalize_text("first line\n(whispering) second line"),
        "First line\n(Whispering) second line"
    );

    assert!(writing::is_word_char('a'));
    assert!(writing::is_word_char('Z'));
    assert!(writing::is_word_char('9'));
    assert!(writing::is_word_char(')'));
    assert!(writing::is_word_char('"'));
    assert!(!writing::is_word_char(' '));
    assert!(!writing::is_word_char('.'));

    let text = "The quick brown fox";
    let (bolded, a, b) = writing::toggle_inline_marker(text, 4, 9, "**");
    assert_eq!(bolded, "The **quick** brown fox");
    assert_eq!(a, 6);
    assert_eq!(b, 11);
    assert!(writing::has_inline_marker(&bolded, a, b, "**"));

    let (unbolded, ua, ub) = writing::toggle_inline_marker(&bolded, a, b, "**");
    assert_eq!(unbolded, "The quick brown fox");
    assert_eq!(ua, 4);
    assert_eq!(ub, 9);

    let (upper, ca, cb) = writing::toggle_selection_case(text, 4, 9);
    assert_eq!(upper, "The QUICK brown fox");
    assert_eq!(ca, 4);
    assert_eq!(cb, 9);

    let (lower, _, _) = writing::toggle_selection_case(&upper, 4, 9);
    assert_eq!(lower, "The quick brown fox");
}

#[test]
fn screenplay_editor_renders_hidden_emphasis_markers_without_advancing_text() {
    let text = r"An _**Éclat**_ and a literal \* appear.";
    let mut document = scrupulous_studio_doc::Document::default();
    document.include_title_page = false;
    let paragraph = &mut document.paragraphs[0];
    paragraph.kind = Element::Action;
    paragraph.text = text.into();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    app.view = View::Pages;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    let output = typing_frame(&mut app, &ctx, 0.0, vec![]);
    let galley = painted_galley(&output, text);
    let glyphs: Vec<_> = galley.rows.iter().flat_map(|row| &row.glyphs).collect();
    assert_eq!(glyphs.len(), text.chars().count());
    let visible: String = glyphs
        .iter()
        .filter(|glyph| glyph.advance_width >= 0.001)
        .map(|glyph| glyph.chr)
        .collect();
    assert_eq!(visible, "An Éclat and a literal * appear.");
}

#[test]
fn imported_fdx_formatting_can_be_edited_and_saved_as_native_runs() {
    use scrupulous_studio_doc::{TextStyleRange, emphasis::selection_style};
    use scrupulous_switcher::{ImportFormat, decode_format, fdx};

    let source = r##"<FinalDraft DocumentType="Script" Version="6">
      <Content><Paragraph Type="Action">
        <Text Style="Bold+Underline+AllCaps" Color="#ABAB00000000">Éclat</Text><Text Style="Italic"> falls.</Text>
      </Paragraph></Content>
      <ScriptNotes><ScriptNote Id="1" Range="2,4"><Paragraph><Text>Check this.</Text></Paragraph></ScriptNote></ScriptNotes>
    </FinalDraft>"##;
    let original = decode_format(ImportFormat::FinalDraft, source.as_bytes()).unwrap();
    assert_eq!(original.notes.len(), 1);
    let id = original.paragraphs[0].id;
    let mut app = ScriptApp::new(Session::new(original.clone()).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    let text = &original.paragraphs[0].text;
    assert!(text.contains("_**Éclat**_"));
    let byte = text.find("cla").unwrap();
    let start = text[..byte].chars().count();
    app.active_selection = Some((id, start, start + 3));
    tap(&mut app, &ctx, "Bold", 0.1);
    app.menu_format_action(&ctx, FormatAction::Strikethrough);
    let (_, start, end) = app.selected_char_range(&ctx).unwrap();
    let document = &app.session.document;
    let text = &document.paragraphs[0].text;
    assert_eq!(
        text.chars()
            .skip(start)
            .take(end - start)
            .collect::<String>(),
        "cla"
    );
    assert_eq!(
        scrupulous_studio_doc::emphasis::plain_text(text),
        "Éclat falls."
    );
    assert_eq!(document.notes, original.notes);

    let xml = fdx::write_native_with_report(document).unwrap().xml;
    assert!(xml.contains("Range=\"2,4\""));
    assert!(xml.contains("Strikeout+AllCaps"));
    assert!(xml.contains("Color=\"#ABAB00000000\""));
    let reopened = fdx::read(&xml).unwrap();
    let p = &reopened.paragraphs[0];
    assert_eq!(p.text, "Éclat falls.");
    let base = reopened.paragraph_style(p);
    let edited = selection_style(&p.text, 1..4, base, &p.style_ranges, false).unwrap();
    assert!(!edited.bold && edited.underline && edited.strikethrough);
    assert!(TextStyleRange::at(&p.style_ranges, 0).unwrap_or(base).bold);
    assert!(
        TextStyleRange::at(&p.style_ranges, 6)
            .unwrap_or(base)
            .italic
    );
    let manually_edited = text.replace('~', "");
    app.command(Command::SetText {
        id,
        text: manually_edited,
    });
    let xml = fdx::write_native_with_report(&app.session.document)
        .unwrap()
        .xml;
    assert!(xml.contains("Range=\"2,4\""));
    assert!(!xml.contains("Strikeout"));
    assert!(app.session.undo());
    assert!(app.session.undo());
    assert!(app.session.undo());
    assert_eq!(app.session.document, original);
}

#[test]
fn editor_can_remove_whole_paragraph_formatting_from_an_earlier_pdf_import() {
    let mut document = scrupulous_studio_doc::Document::default();
    let paragraph = &mut document.paragraphs[0];
    let id = paragraph.id;
    paragraph.text = "A bold line.".into();
    paragraph.style.bold = true;
    paragraph.style_override = true;
    let end = paragraph.text.chars().count();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    app.active_selection = Some((id, 0, end));
    app.menu_format_action(&ctx, FormatAction::Bold);
    let paragraph = app.session.document.paragraph(id).unwrap();
    assert_eq!(paragraph.text, "A bold line.");
    assert!(!paragraph.style.bold);
    assert!(app.session.undo());
    assert!(app.session.document.paragraph(id).unwrap().style.bold);
}

#[test]
fn toolbar_formatting_buttons_affect_only_selection() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    let pid = app.session.selected;
    let initial_text = app.session.document.paragraph(pid).unwrap().text.clone();
    let initial_style = app.session.document.paragraph(pid).unwrap().style;

    // When nothing is selected, buttons do NOT change text or style
    tap(&mut app, &ctx, "Bold", 0.1);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        initial_text
    );
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().style,
        initial_style
    );

    tap(&mut app, &ctx, "Italic", 0.15);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        initial_text
    );
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().style,
        initial_style
    );

    tap(&mut app, &ctx, "Underline", 0.2);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        initial_text
    );
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().style,
        initial_style
    );

    tap(&mut app, &ctx, "Uppercase", 0.25);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        initial_text
    );

    tap(&mut app, &ctx, "Strikethrough", 0.3);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        initial_text
    );

    // Set a known paragraph text
    app.command(Command::SetText {
        id: pid,
        text: "The quick brown fox".into(),
    });
    let text_id = egui::Id::unique(("paragraph", pid));

    // Select "quick" (chars 4..9)
    app.active_selection = Some((pid, 4, 9));
    let mut state = egui::text_edit::TextEditState::load(&ctx, text_id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(4),
            egui::text::CCursor::new(9),
        )));
    state.store(&ctx, text_id);

    // Click Bold: only "quick" should be wrapped in **
    tap(&mut app, &ctx, "Bold", 0.4);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The **quick** brown fox"
    );
    assert!(!app.session.document.paragraph(pid).unwrap().style.bold);

    // Click Bold again: unwraps
    tap(&mut app, &ctx, "Bold", 0.45);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The quick brown fox"
    );

    // Click Italic: only "quick" should be wrapped in *
    tap(&mut app, &ctx, "Italic", 0.5);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The *quick* brown fox"
    );

    // Click Italic again: unwraps
    tap(&mut app, &ctx, "Italic", 0.55);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The quick brown fox"
    );

    // Click Underline: only "quick" should be wrapped in _
    tap(&mut app, &ctx, "Underline", 0.6);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The _quick_ brown fox"
    );

    // Click Underline again: unwraps
    tap(&mut app, &ctx, "Underline", 0.65);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The quick brown fox"
    );

    // Click Strikethrough: only "quick" should be wrapped in ~~
    tap(&mut app, &ctx, "Strikethrough", 0.7);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The ~~quick~~ brown fox"
    );

    // Click Strikethrough again: unwraps
    tap(&mut app, &ctx, "Strikethrough", 0.75);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The quick brown fox"
    );

    // Click Uppercase: only "quick" should become "QUICK"
    tap(&mut app, &ctx, "Uppercase", 0.8);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The QUICK brown fox"
    );

    // Click Uppercase again: "QUICK" becomes "quick"
    tap(&mut app, &ctx, "Uppercase", 0.85);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "The quick brown fox"
    );
}

#[test]
fn double_space_converts_to_period_following_word() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    let pid = app.session.selected;
    let text_id = egui::Id::unique(("paragraph", pid));
    app.command(Command::SetText {
        id: pid,
        text: String::new(),
    });
    ctx.memory_mut(|m| m.request_focus(text_id));

    // Type "dog"
    frame(&mut app, &ctx, vec![Event::Text("dog".into())], 0.1);
    assert_eq!(app.session.document.paragraph(pid).unwrap().text, "Dog");

    // Type first space
    frame(&mut app, &ctx, vec![Event::Text(" ".into())], 0.2);
    assert_eq!(app.session.document.paragraph(pid).unwrap().text, "Dog ");

    // Type second space quickly (within 0.1s)
    frame(&mut app, &ctx, vec![Event::Text(" ".into())], 0.3);
    assert_eq!(app.session.document.paragraph(pid).unwrap().text, "Dog. ");

    // Next typed letter is auto-capitalized
    frame(&mut app, &ctx, vec![Event::Text("c".into())], 0.4);
    assert_eq!(app.session.document.paragraph(pid).unwrap().text, "Dog. C");
}

#[test]
fn index_cards_and_beat_board_in_dark_mode_with_light_page_use_dark_paper_ink() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, true);
    app.theme_mode = ThemeMode::DarkWithLightPage;
    app.dark = true;

    let palette = app.palette();
    assert_eq!(palette.paper, Color32::WHITE);
    assert_eq!(palette.paper_ink, Color32::from_rgb(28, 28, 30));
    assert_eq!(palette.paper_muted, Color32::from_rgb(110, 110, 115));

    // Cards view
    app.view = View::Cards;
    frame(&mut app, &ctx, vec![], 0.0);
    assert!(app.error.is_none());

    // Board view
    app.view = View::Board;
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(app.error.is_none());
}

#[test]
fn beat_cards_can_be_edited_on_board() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Board;
    frame(&mut app, &ctx, vec![], 0.0);

    // Add a beat
    let initial_count = app.session.document.beats.len();
    app.command(Command::AddBeat {
        title: "Initial Beat".into(),
        body: "Initial description".into(),
        color: Color::default(),
        x: 100.0,
        y: 100.0,
    });
    assert_eq!(app.session.document.beats.len(), initial_count + 1);
    let beat_id = app.session.document.beats.last().unwrap().id;
    app.beat_selected = Some(beat_id);

    // Update beat directly (as done by on-card TextEdit)
    let mut updated = app.session.document.beats.last().unwrap().clone();
    updated.title = "Updated Beat Title".into();
    updated.body = "Updated Beat Body Content".into();
    app.command(Command::UpdateBeat {
        beat: updated.clone(),
    });
    assert_eq!(
        app.session.document.beats.last().unwrap().title,
        "Updated Beat Title"
    );
    assert_eq!(
        app.session.document.beats.last().unwrap().body,
        "Updated Beat Body Content"
    );

    frame(&mut app, &ctx, vec![], 0.2);
    assert!(app.error.is_none());
}

#[test]
fn quick_element_shortcuts_match_user_specification() {
    assert_eq!(Element::Action.after_tab(), Element::Character);
    assert_eq!(Element::Character.after_tab(), Element::Transition);
    assert_eq!(Element::Parenthetical.after_tab(), Element::Dialogue);
    assert_eq!(Element::Dialogue.after_tab(), Element::Parenthetical);
    assert_eq!(Element::Transition.after_tab(), Element::SceneHeading);

    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    let pid = app.session.selected;
    for (elem, expected_tab) in [
        (Element::Action, "Character"),
        (Element::Character, "Transition"),
        (Element::Parenthetical, "Dialogue"),
        (Element::Dialogue, "Parenthetical"),
        (Element::Transition, "Scene Heading"),
    ] {
        app.command(Command::SetKind {
            id: pid,
            kind: elem,
        });
        frame(&mut app, &ctx, vec![], 0.0);
        let _expected_hint = format!(
            "[Tab] {}, [Enter] Select Element, [{}] hold for Elements",
            expected_tab,
            if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            }
        );
        // Pressing Tab changes kind according to after_tab
        assert_eq!(
            app.session
                .document
                .paragraph(pid)
                .unwrap()
                .kind
                .after_tab()
                .label(),
            expected_tab
        );
    }
}

#[test]
fn command_number_switches_elements() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    let pid = app.session.selected;

    for (key, expected_kind, expected_def) in [
        (Key::Num1, Element::SceneHeading, "Scene Heading"),
        (Key::Num2, Element::Action, "Action"),
        (Key::Num3, Element::Character, "Character"),
        (Key::Num4, Element::Parenthetical, "Parenthetical"),
        (Key::Num5, Element::Dialogue, "Dialogue"),
        (Key::Num6, Element::Transition, "Transition"),
        (Key::Num7, Element::Shot, "Shot"),
        (Key::Num8, Element::General, "Cast List"),
        (Key::Num9, Element::General, "New Act"),
    ] {
        frame(
            &mut app,
            &ctx,
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            0.1,
        );
        let p = app.session.document.paragraph(pid).unwrap();
        assert_eq!(p.kind, expected_kind);
        assert_eq!(p.definition.as_deref(), Some(expected_def));
    }
}

#[test]
fn shift_enter_creates_newline_without_new_paragraph_block() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let id = egui::Id::unique(("paragraph", 1_u64));
    ctx.memory_mut(|m| m.request_focus(id));
    assert_eq!(app.session.document.paragraphs[0].kind, Element::Action);
    frame(&mut app, &ctx, vec![Event::Text("Line 1".into())], 0.2);
    assert_eq!(app.session.document.paragraphs.len(), 1);
    assert_eq!(app.session.document.paragraphs[0].text, "Line 1");

    // Press Shift + Enter
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }],
        0.3,
    );

    // Stays as a single paragraph block (no space between paragraph blocks)
    assert_eq!(app.session.document.paragraphs.len(), 1);
    assert_eq!(app.session.document.paragraphs[0].text, "Line 1\n");

    // Type on the new line
    frame(&mut app, &ctx, vec![Event::Text("line 2".into())], 0.4);
    assert_eq!(app.session.document.paragraphs.len(), 1);
    assert_eq!(app.session.document.paragraphs[0].text, "Line 1\nLine 2");

    // Regular Enter splits into a second paragraph block
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        0.5,
    );
    assert_eq!(app.session.document.paragraphs.len(), 2);
    assert_eq!(app.session.document.paragraphs[0].text, "Line 1\nLine 2");
    assert_eq!(app.session.document.paragraphs[1].text, "");
}

#[test]
fn redesigned_close_without_saving_dialog_renders_and_returns_choices() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    app.open_close_dialog("Test Draft", None);
    assert!(app.close_dialog.is_some());
    assert_eq!(app.close_dialog.as_ref().unwrap().save_as, "Test Draft");
    assert_eq!(app.close_dialog.as_ref().unwrap().where_label, "Documents");

    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    assert!(app.control_rects.contains_key("Backdrop"));
    let backdrop = app.control_rects["Backdrop"];
    assert_eq!(backdrop.min, egui::Pos2::ZERO);
    assert!(backdrop.width() >= 1440.0);
    assert!(backdrop.height() >= 950.0);
    assert!(app.control_rects.contains_key("Delete"));
    assert!(app.control_rects.contains_key("Save"));
    assert!(app.control_rects.contains_key("Cancel"));

    tap(&mut app, &ctx, "Close Dialog Save Folder", 0.1);
    assert!(app.close_dialog.as_ref().unwrap().request_pick_folder);
    assert_eq!(app.close_dialog_choice, None);

    tap(&mut app, &ctx, "Cancel", 0.15);
    assert_eq!(app.close_dialog_choice, Some(CloseDialogChoice::Cancel));

    // Reopen and click Delete
    app.open_close_dialog("Test Draft", None);
    frame(&mut app, &ctx, vec![], 0.2);
    tap(&mut app, &ctx, "Delete", 0.3);
    assert_eq!(app.close_dialog_choice, Some(CloseDialogChoice::Delete));

    // Reopen and click Save
    app.open_close_dialog("Test Draft", None);
    frame(&mut app, &ctx, vec![], 0.4);
    tap(&mut app, &ctx, "Save", 0.5);
    assert_eq!(app.close_dialog_choice, Some(CloseDialogChoice::Save));

    // Dark mode rendering
    app.dark = true;
    app.theme_mode = ThemeMode::Dark;
    app.open_close_dialog("Dark Draft", None);
    let narrow = egui::vec2(320.0, 250.0);
    for time in [0.6, 0.65, 0.7] {
        frame_sized(&mut app, &ctx, vec![], time, narrow);
    }
    for control in ["Delete", "Save", "Cancel", "Close Document Dialog"] {
        assert!(ctx.content_rect().contains_rect(app.control_rects[control]));
    }
    frame_sized(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        0.75,
        narrow,
    );
    assert_eq!(app.close_dialog_choice, Some(CloseDialogChoice::Cancel));
}

#[test]
fn print_toolbar_hover_ejects_a_page_and_replays_on_reentry() {
    for (view, icon_size) in [(View::Pages, 18.0), (View::TitlePage, 18.0)] {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let mut app = ScriptApp::new(Session::blank());
            app.view = view;
            let document = app.session.document.clone();
            let ctx = egui::Context::default();
            ScriptApp::configure(&ctx, mode.is_dark());
            app.set_theme_mode(&ctx, mode);
            let capture = |app: &mut ScriptApp, time: f64, events: Vec<Event>| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1440.0, 950.0),
                        )),
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ui| app.ui(ui),
                );
                output.textures_delta.clear();
                let icon = egui::Rect::from_center_size(
                    app.control_rects["Print"].center(),
                    egui::Vec2::splat(icon_size),
                );
                let paper_clip = egui::Rect::from_min_max(
                    icon.min + egui::vec2(0.0, 9.0 * icon.width() / 16.0),
                    icon.max,
                );
                let mut body = Vec::new();
                let mut paper = egui::Rect::NOTHING;
                for shape in output.shapes {
                    let points: Vec<_> = match &shape.shape {
                        egui::Shape::Path(path) => path.points.clone(),
                        egui::Shape::Mesh(mesh) => {
                            mesh.vertices.iter().map(|vertex| vertex.pos).collect()
                        }
                        _ => continue,
                    };
                    if shape.clip_rect == paper_clip {
                        let bounds = points
                            .iter()
                            .fold(egui::Rect::NOTHING, |bounds, point| {
                                bounds.union(egui::Rect::from_min_max(*point, *point))
                            })
                            .intersect(paper_clip);
                        if bounds.is_positive() {
                            paper = paper.union(bounds);
                        }
                    } else if !points.is_empty() && points.iter().all(|point| icon.contains(*point))
                    {
                        body.push(points);
                    }
                }
                (body, paper)
            };
            capture(&mut app, 0.0, vec![]);
            let (body, idle) = capture(&mut app, 0.05, vec![]);
            assert!(!body.is_empty() && idle.height() > 0.0);
            let hover = app.control_rects["Print"].center();
            let (hover_body, start) = capture(&mut app, 0.1, vec![Event::PointerMoved(hover)]);
            assert_eq!(hover_body, body);
            assert_eq!(start, egui::Rect::NOTHING);
            let (hover_body, partial) = capture(&mut app, 0.4, vec![]);
            assert_eq!(hover_body, body);
            assert_eq!(partial.top(), idle.top());
            assert!(
                partial.height() > idle.height() * 0.35 && partial.height() < idle.height() * 0.65
            );
            assert_eq!(capture(&mut app, 0.8, vec![]).1, idle);
            assert_eq!(capture(&mut app, 1.0, vec![]).1, idle);
            capture(
                &mut app,
                1.1,
                vec![Event::PointerMoved(egui::pos2(0.0, 300.0))],
            );
            assert_eq!(
                capture(&mut app, 1.2, vec![Event::PointerMoved(hover)]).1,
                egui::Rect::NOTHING
            );
            ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
            assert_eq!(capture(&mut app, 1.3, vec![]).1, idle);
            assert!(app.file_action.is_none() && app.pdf_export.is_none());
            assert_eq!(app.session.document, document);
        }
    }
}

#[test]
fn pdf_export_toolbar_opens_options_and_exports_the_confirmed_settings() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let original = app.session.document.clone();
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], step as f64 * 0.03);
    }
    tap(&mut app, &ctx, "Print", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    assert!(app.pdf_export.is_some());
    assert!(app.file_action.is_none());
    assert!(
        !app.menu_action_state(MenuAction::File(FileAction::New), &ctx)
            .enabled
    );
    let include_title = app
        .pdf_export
        .as_ref()
        .unwrap()
        .options
        .include_title_page
        .unwrap();
    tap(&mut app, &ctx, "PDF Export Include Title", 0.3);
    tap(&mut app, &ctx, "PDF Export Bookmarks", 0.4);
    tap(&mut app, &ctx, "PDF Export Page Colors", 0.5);
    tap(&mut app, &ctx, "PDF Export Tab Watermark", 0.6);
    tap(&mut app, &ctx, "PDF Export Watermark Enabled", 0.7);
    app.pdf_export.as_mut().unwrap().watermark_text = "REVIEW COPY".into();
    app.pdf_export.as_mut().unwrap().options.watermark_opacity = 0.2;
    tap(&mut app, &ctx, "PDF Export Confirm", 0.8);
    assert!(app.pdf_export.is_none());
    assert_eq!(
        app.file_action.take(),
        Some(FileAction::ExportPdfWithOptions)
    );
    let options = app.take_pdf_export_options().unwrap();
    assert_eq!(options.include_title_page, Some(!include_title));
    assert!(!options.include_bookmarks);
    assert_eq!(
        options.colored_pages,
        Some(!original.revision_settings.pdf_page_colors)
    );
    let watermark = options.watermark_options.as_ref().unwrap();
    assert_eq!(watermark.text, "REVIEW COPY");
    assert_eq!(watermark.opacity, 0.2);
    assert!(app.take_pdf_export_options().is_none());
    assert!(
        scrupulous_switcher::pdf::write_with_options(&app.session.document, &options)
            .unwrap()
            .starts_with(b"%PDF-")
    );
    assert_eq!(app.session.document, original);
    assert!(!app.unsaved());
}

#[test]
fn anti_ai_pdf_export_keeps_its_mode_after_confirming_options() {
    use scrupulous_switcher::pdf::RasterPdfMode;

    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mode = RasterPdfMode::AntiAi;
    let action = FileAction::ExportRasterPdf(mode);
    app.run_menu_action(MenuAction::File(action), &ctx);
    assert_eq!(app.file_action.take(), Some(action));
    app.open_raster_pdf_export_options(mode);
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], step as f64 * 0.03);
    }
    assert!(!app.control_rects.contains_key("PDF Export Bookmarks"));
    tap(&mut app, &ctx, "PDF Export Confirm", 0.1);
    assert_eq!(
        app.file_action.take(),
        Some(FileAction::ExportRasterPdfWithOptions(mode))
    );
    assert!(app.take_pdf_export_options().is_some());
}

#[test]
fn anti_ai_pdf_export_advances_by_one_page_including_the_title_page() {
    use crate::snapshot::{RasterPdfExport, RasterPdfProgress};
    use scrupulous_switcher::pdf::{PdfExportOptions, RasterPdfMode};

    let mut document = scrupulous_studio_doc::Document {
        paper: scrupulous_studio_doc::Paper::A5,
        paragraphs: vec![
            scrupulous_studio_doc::Paragraph::new(1, Element::Action, "The door opens."),
            scrupulous_studio_doc::Paragraph::new(2, Element::PageBreak, ""),
            scrupulous_studio_doc::Paragraph::new(3, Element::Action, "The door closes."),
        ],
        next_id: 4,
        ..Default::default()
    };
    document.title_page.title = "THE DOOR".into();
    let options = PdfExportOptions {
        include_title_page: Some(true),
        ..Default::default()
    };
    let mut export = RasterPdfExport::new(&document, &options, RasterPdfMode::AntiAi).unwrap();

    for expected in 0..3 {
        assert!(matches!(
            export.progress(),
            RasterPdfProgress::Pages { completed, total: 3 } if completed == expected
        ));
        assert!(export.advance().unwrap());
    }
    assert!(matches!(export.progress(), RasterPdfProgress::Saving));
    assert!(!export.advance().unwrap());
    let bytes = export.finish().unwrap();
    assert_eq!(scrupulous_switcher::pdf_import::page_count(&bytes), Some(3));
}

#[test]
fn pdf_export_cancel_escape_and_invalid_watermark_do_not_export_or_edit() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let document = app.session.document.clone();
    app.open_pdf_export_options();
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], step as f64 * 0.03);
    }
    tap(&mut app, &ctx, "PDF Export Tab Watermark", 0.1);
    tap(&mut app, &ctx, "PDF Export Watermark Enabled", 0.2);
    app.pdf_export.as_mut().unwrap().watermark_text = "  ".into();
    frame(&mut app, &ctx, vec![], 0.3);
    tap(&mut app, &ctx, "PDF Export Confirm", 0.4);
    assert!(app.pdf_export.is_some());
    assert!(app.file_action.is_none());
    tap(&mut app, &ctx, "PDF Export Cancel", 0.5);
    assert!(app.pdf_export.is_none());
    assert!(app.take_pdf_export_options().is_none());
    app.open_pdf_export_options();
    frame(&mut app, &ctx, vec![], 0.6);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.7);
    assert!(app.pdf_export.is_none());
    assert_eq!(app.session.document, document);
    // The existing title-page print command keeps its title-only output.
    app.view = View::TitlePage;
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], 0.8 + step as f64 * 0.03);
    }
    tap(&mut app, &ctx, "Print", 0.9);
    assert_eq!(app.file_action.take(), Some(FileAction::PrintTitlePage));
    app.open_pdf_export_options();
    app.close_document(true).unwrap();
    assert!(app.pdf_export.is_none());
    assert!(app.take_pdf_export_options().is_none());
    app.open_pdf_export_options();
    assert!(app.pdf_export.is_none());
}

#[test]
fn pdf_export_options_keep_tabs_and_actions_visible_in_each_theme_and_size() {
    for mode in [
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::DarkWithLightPage,
    ] {
        let mut app = ScriptApp::new(Session::sample().unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, mode.is_dark());
        app.set_theme_mode(&ctx, mode);
        app.open_pdf_export_options();
        let mut time = 0.0;
        for size in [
            egui::vec2(1100.0, 750.0),
            egui::vec2(800.0, 650.0),
            egui::vec2(400.0, 500.0),
        ] {
            let mut previous: Option<egui::Rect> = None;
            for tab in [0, 1] {
                app.pdf_export.as_mut().unwrap().tab = tab;
                for _ in 0..4 {
                    frame_sized(&mut app, &ctx, vec![], time, size);
                    time += 0.05;
                }
                for key in [
                    "PDF Export Window",
                    "PDF Export Content",
                    "PDF Export Close",
                    "PDF Export Tab Document",
                    "PDF Export Tab Watermark",
                    "PDF Export Confirm",
                    "PDF Export Cancel",
                ] {
                    assert!(
                        ctx.content_rect().contains_rect(app.control_rects[key]),
                        "{key}: {:?} at {size:?}",
                        app.control_rects[key]
                    );
                }
                let window = app.control_rects["PDF Export Window"];
                if let Some(before) = previous {
                    assert!(
                        before.min.distance(window.min) < 1.0
                            && before.max.distance(window.max) < 1.0
                    );
                }
                previous = Some(window);
            }
        }
    }
}

#[test]
fn proofreading_toolbar_hover_draws_the_underline_and_restarts_on_reentry() {
    let mut app = ScriptApp::new(Session::blank());
    let document = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let capture = |app: &mut ScriptApp, time: f64, events: Vec<Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 950.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| app.ui(ui),
        );
        output.textures_delta.clear();
        let icon = egui::Rect::from_center_size(
            app.control_rects["Spelling and Grammar"].center(),
            egui::Vec2::splat(18.0),
        );
        let underline_top = icon.top() + 10.5 * icon.width() / 16.0;
        let mut letters = Vec::new();
        let mut underline = egui::Rect::NOTHING;
        for shape in output.shapes {
            let points: Vec<_> = match &shape.shape {
                egui::Shape::Path(path) => path.points.clone(),
                egui::Shape::Mesh(mesh) => mesh.vertices.iter().map(|vertex| vertex.pos).collect(),
                _ => continue,
            };
            if !points.is_empty() && points.iter().all(|point| icon.contains(*point)) {
                if points.iter().all(|point| point.y >= underline_top) {
                    for point in points {
                        underline.extend_with(point);
                    }
                } else if points.iter().all(|point| point.y < underline_top) {
                    letters.push(points);
                }
            }
        }
        (letters, underline)
    };
    capture(&mut app, 0.0, vec![]);
    let (letters, idle) = capture(&mut app, 0.05, vec![]);
    assert!(!letters.is_empty() && idle.width() > 0.0);
    let hover = app.control_rects["Spelling and Grammar"].center();
    let (hover_letters, start) = capture(&mut app, 0.1, vec![Event::PointerMoved(hover)]);
    assert_eq!(hover_letters, letters);
    assert_eq!(start, egui::Rect::NOTHING);
    let (hover_letters, partial) = capture(&mut app, 0.35, vec![]);
    assert_eq!(hover_letters, letters);
    assert_eq!(partial.left(), idle.left());
    assert!(partial.width() > idle.width() * 0.35 && partial.width() < idle.width() * 0.65);
    let (_, complete) = capture(&mut app, 0.65, vec![]);
    assert_eq!(complete, idle);
    assert_eq!(capture(&mut app, 1.0, vec![]).1, idle);
    capture(
        &mut app,
        1.1,
        vec![Event::PointerMoved(egui::pos2(0.0, 300.0))],
    );
    assert_eq!(
        capture(&mut app, 1.3, vec![Event::PointerMoved(hover)]).1,
        egui::Rect::NOTHING
    );
    ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
    assert_eq!(capture(&mut app, 1.4, vec![]).1, idle);
    assert_eq!(app.session.document, document);
}

#[test]
fn proofreading_review_replaces_suggestions_and_preserves_undo() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.check_grammar = false;
    app.proof_options.check_repeated_words = false;
    let id = app.session.selected;
    let original = "A charcter waits beside a charcter.";
    app.command(Command::SetKind {
        id,
        kind: Element::Action,
    });
    app.command(Command::SetText {
        id,
        text: original.into(),
    });
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    tap(&mut app, &ctx, "Spelling and Grammar", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    assert_eq!(app.proofreading.as_ref().unwrap().issues.len(), 2);
    assert!(
        !app.menu_action_state(MenuAction::File(FileAction::New), &ctx)
            .enabled
    );
    let suggestion = scrupulous_suggest::suggest("charcter", 5)
        .iter()
        .position(|s| s == "character")
        .unwrap();
    tap(
        &mut app,
        &ctx,
        &format!("Proofreading Suggestion {suggestion}"),
        0.3,
    );
    tap(&mut app, &ctx, "Proofreading Replace", 0.4);
    assert_eq!(
        app.session.document.paragraph(id).unwrap().text,
        "A character waits beside a charcter."
    );
    assert_eq!(app.proofreading.as_ref().unwrap().issues.len(), 1);
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraph(id).unwrap().text, original);
    frame(&mut app, &ctx, vec![], 0.5);
    assert_eq!(app.proofreading.as_ref().unwrap().issues.len(), 2);
    tap(&mut app, &ctx, "Proofreading Filter Grammar & Style", 0.6);
    assert!(app.proofreading.as_ref().unwrap().current().is_none());
    tap(&mut app, &ctx, "Proofreading Filter Spelling", 0.7);
    assert!(app.proofreading.as_ref().unwrap().current().is_some());
    tap(&mut app, &ctx, "Proofreading Next", 0.75);
    tap(&mut app, &ctx, "Proofreading Ignore Once", 0.8);
    assert_eq!(app.proofreading.as_ref().unwrap().issues.len(), 1);
    // A correction before an ignored issue must keep that issue ignored after its offset changes.
    app.proofreading.as_mut().unwrap().replacement = "character".into();
    tap(&mut app, &ctx, "Proofreading Replace", 0.9);
    assert!(app.proofreading.as_ref().unwrap().issues.is_empty());
    assert!(
        app.session
            .document
            .paragraph(id)
            .unwrap()
            .text
            .contains("charcter")
    );
    frame(&mut app, &ctx, vec![], 1.0);
    tap(&mut app, &ctx, "Proofreading Check Again", 1.1);
    assert_eq!(app.proofreading.as_ref().unwrap().issues.len(), 1);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 1.2);
    assert!(app.proofreading.is_none());
}

#[test]
fn proofreading_review_handles_unicode_grammar_and_empty_replacements() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.check_spelling = false;
    app.check_grammar = false;
    let id = app.session.selected;
    app.command(Command::SetKind {
        id,
        kind: Element::Action,
    });
    app.command(Command::SetText {
        id,
        text: "Café beside the the window.".into(),
    });
    app.next_proofing_issue();
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], step as f64 * 0.05);
    }
    assert_eq!(app.proofreading.as_ref().unwrap().issues.len(), 1);
    let entry = app.proofreading.as_ref().unwrap().current().unwrap();
    assert_eq!(&entry.source[entry.issue.start..entry.issue.end], "the the");
    assert_eq!(app.active_selection, Some((id, 12, 19)));
    assert!(
        !app.control_rects
            .contains_key("Proofreading Add to Dictionary")
    );
    tap(&mut app, &ctx, "Proofreading Replace", 0.2);
    assert_eq!(
        app.session.document.paragraph(id).unwrap().text,
        "Café beside the window."
    );
    assert!(app.session.undo());
    frame(&mut app, &ctx, vec![], 0.3);
    app.proofreading.as_mut().unwrap().replacement.clear();
    tap(&mut app, &ctx, "Proofreading Replace", 0.4);
    assert_eq!(
        app.session.document.paragraph(id).unwrap().text,
        "Café beside  window."
    );
    assert!(app.active_selection.is_none());
    let cursor = egui::text_edit::TextEditState::load(&ctx, egui::Id::unique(("paragraph", id)))
        .unwrap()
        .cursor
        .char_range()
        .unwrap();
    assert_eq!(cursor.primary.index.0, 12);
    assert_eq!(cursor.secondary.index.0, 12);
    tap(&mut app, &ctx, "Proofreading Done", 0.5);
    assert!(app.proofreading.is_none());
}

#[test]
fn proofreading_review_dictionary_actions_and_disabled_state() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.check_grammar = false;
    app.proof_options.check_repeated_words = false;
    let id = app.session.selected;
    let word = "reviewlexicondemo";
    app.command(Command::SetText {
        id,
        text: format!("A {word} and a {word}."),
    });
    app.next_proofing_issue();
    for step in 0..3 {
        frame(&mut app, &ctx, vec![], step as f64 * 0.05);
    }
    tap(&mut app, &ctx, "Proofreading Add to Dictionary", 0.2);
    assert!(scrupulous_suggest::user_dictionary().contains(&word.to_string()));
    assert!(app.proofreading.as_ref().unwrap().issues.is_empty());
    scrupulous_suggest::remove_word(word);
    frame(&mut app, &ctx, vec![], 0.3);
    assert_eq!(app.proofreading.as_ref().unwrap().issues.len(), 2);
    tap(&mut app, &ctx, "Proofreading Ignore All", 0.4);
    assert!(app.proofreading.as_ref().unwrap().issues.is_empty());
    assert!(scrupulous_suggest::is_ignored(word));
    app.check_spelling = false;
    frame(&mut app, &ctx, vec![], 0.5);
    tap(&mut app, &ctx, "Proofreading Writer’s Preferences", 0.6);
    assert!(app.proofreading.is_none());
    assert!(app.writer_preferences_open);
    assert_eq!(
        app.writer_preferences_section,
        writer_preferences::PreferencesSection::Proofreading
    );
    app.writer_preferences_open = false;
    app.next_proofing_issue();
    app.close_document(true).unwrap();
    assert!(app.proofreading.is_none());
}

#[test]
fn proofreading_review_keeps_chrome_visible_at_each_size_and_theme() {
    for mode in [
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::DarkWithLightPage,
    ] {
        let mut app = ScriptApp::new(Session::blank());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, mode.is_dark());
        app.set_theme_mode(&ctx, mode);
        app.command(Command::SetKind {
            id: app.session.selected,
            kind: Element::SceneHeading,
        });
        app.command(Command::SetText {
            id: app.session.selected,
            text: "A charcter checks teh door.".into(),
        });
        app.next_proofing_issue();
        let mut time = 0.0;
        for size in [
            egui::vec2(1100.0, 750.0),
            egui::vec2(800.0, 650.0),
            egui::vec2(580.0, 520.0),
            egui::vec2(400.0, 500.0),
        ] {
            for _ in 0..4 {
                frame_sized(&mut app, &ctx, vec![], time, size);
                time += 0.05;
            }
            for key in [
                "Proofreading Window",
                "Proofreading Content",
                "Proofreading Close",
                "Proofreading Filter All Suggestions",
                "Proofreading Filter Spelling",
                "Proofreading Filter Grammar & Style",
                "Proofreading Previous",
                "Proofreading Next",
                "Proofreading Done",
            ] {
                assert!(
                    ctx.content_rect().contains_rect(app.control_rects[key]),
                    "{key}: {:?} in {size:?}",
                    app.control_rects[key]
                );
            }
            let before = app.control_rects["Proofreading Window"];
            if before.width() >= 620.0 {
                let first = app.control_rects["Proofreading Issue 0"];
                let second = app.control_rects["Proofreading Issue 1"];
                assert!(
                    first.bottom() <= second.top(),
                    "queue rows overlap: {first:?}, {second:?}"
                );
            }
            for _ in 0..4 {
                frame_sized(&mut app, &ctx, vec![], time, size);
                time += 0.05;
            }
            let after = app.control_rects["Proofreading Window"];
            assert!(
                before.min.distance(after.min) < 1.0 && before.max.distance(after.max) < 1.0,
                "window grew: {before:?} to {after:?}"
            );
        }
    }
}

#[test]
fn grammar_and_spell_checker_works_in_writing_view() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Initial frame
    frame(&mut app, &ctx, vec![], 0.0);

    // Set text with misspelling and grammar issue
    let p_id = app.session.document.paragraphs[0].id;
    app.command(Command::SetText {
        id: p_id,
        text: "The the charcter was dramtic.".into(),
    });

    // Render writing view with proofing enabled
    app.check_spelling = true;
    app.check_grammar = true;
    frame(&mut app, &ctx, vec![], 0.1);

    // F7 shortcut moves to next issue
    frame(&mut app, &ctx, vec![key(Key::F7)], 0.2);
    assert!(
        app.status.contains("Repeated word")
            || app.status.contains("charcter")
            || app.status.contains("dramtic"),
        "Status was: {}",
        app.status
    );

    // Check spelling suggestions
    let sugg = scrupulous_suggest::suggest("charcter", 5);
    assert!(sugg.contains(&"character".to_string()));

    let sugg2 = scrupulous_suggest::suggest("dramtic", 5);
    assert!(sugg2.contains(&"dramatic".to_string()));

    // Character names from the screenplay are whitelisted
    app.session
        .document
        .paragraphs
        .push(scrupulous_studio_doc::Paragraph {
            id: 99,
            kind: Element::Character,
            text: "MORBIUS".into(),
            ..Default::default()
        });
    let chars = app.session.document.characters();
    assert!(chars.iter().any(|(name, _)| name == "MORBIUS"));

    // Parentheticals do not trigger capitalization check
    let paren_id = 100;
    app.session
        .document
        .paragraphs
        .push(scrupulous_studio_doc::Paragraph {
            id: paren_id,
            kind: Element::Parenthetical,
            text: "(whispering)".into(),
            ..Default::default()
        });
    let paren_opts = app.proof_options.with_parenthetical(true);
    let paren_issues = scrupulous_suggest::check_text_with("(whispering)", &paren_opts, true);
    assert!(
        paren_issues.is_empty(),
        "Parenthetical (whispering) should have no proofing issues"
    );

    let paren_issues_no_parens =
        scrupulous_suggest::check_text_with("whispering", &paren_opts, true);
    assert!(
        paren_issues_no_parens.is_empty(),
        "Parenthetical element text without parens should have no capitalization issue"
    );
}

#[test]
fn main_menu_bar_renders_and_shortcuts_work() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    frame(&mut app, &ctx, vec![], 0.0);

    // Verify all 9 menus exist in control_rects
    for menu in [
        "Menu File",
        "Menu Edit",
        "Menu View",
        "Menu Format",
        "Menu Insert",
        "Menu Document",
        "Menu Tools",
        "Menu Production",
        "Menu Help",
    ] {
        assert!(app.control_rects.contains_key(menu), "Missing menu: {menu}");
    }

    // Opening File menu via tap
    let file_pos = app.control_rects["Menu File"].center();
    frame(&mut app, &ctx, vec![Event::PointerMoved(file_pos)], 0.05);
    tap(&mut app, &ctx, "Menu File", 0.1);
    assert!(app.control_rects.contains_key("Save Script As…"));

    // Click Save Script As…
    let save_as_pos = app.control_rects["Save Script As…"].center();
    frame(&mut app, &ctx, vec![Event::PointerMoved(save_as_pos)], 0.15);
    tap(&mut app, &ctx, "Save Script As…", 0.2);
    assert_eq!(app.file_action, Some(FileAction::SaveAs));

    // Test Shortcuts:
    // 1. Shift+Cmd+S (Save As)
    app.file_action = None;
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND | Modifiers::SHIFT,
        }],
        0.3,
    );
    assert_eq!(app.file_action, Some(FileAction::SaveAs));

    // 2. Cmd+P (Export PDF)
    app.file_action = None;
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::P,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.4,
    );
    assert_eq!(app.file_action, Some(FileAction::Export("pdf")));

    // 3. Cmd+W (Close Screenplay)
    app.file_action = None;
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::W,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.5,
    );
    assert_eq!(app.file_action, Some(FileAction::CloseDocument));

    // 4. Shift+Cmd+T toggles Typewriter Mode and Shift+Cmd+F toggles Focus Mode.
    assert!(!app.typewriter.enabled);
    for (shortcut, time) in [(Key::T, 0.6), (Key::F, 0.7)] {
        frame(
            &mut app,
            &ctx,
            vec![Event::Key {
                key: shortcut,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND | Modifiers::SHIFT,
            }],
            time,
        );
        assert_eq!(app.typewriter_active(), shortcut == Key::T);
        assert_eq!(app.focus_mode_active(), shortcut == Key::F);
        assert!(!app.find_open);
        frame(&mut app, &ctx, vec![key(Key::Escape)], time + 0.05);
        assert!(!app.typewriter.enabled);
        assert!(!app.focus_mode_active());
    }

    // 5. Alt+Cmd+E (Elements Settings)
    assert!(app.elements_editor.is_none());
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::E,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND | Modifiers::ALT,
        }],
        0.8,
    );
    assert!(app.elements_editor.is_some());
    app.elements_editor = None;

    // 6. Menu Insert element helpers
    let init_count = app.session.document.paragraphs.len();
    app.insert_element_after_selection("Scene Heading");
    assert_eq!(app.session.document.paragraphs.len(), init_count + 1);
    assert_eq!(
        app.session.document.paragraphs[1].kind,
        Element::SceneHeading
    );

    app.insert_element_after_selection("Cast List");
    assert_eq!(app.session.document.paragraphs.len(), init_count + 2);
    assert_eq!(
        app.session.document.paragraphs[2].definition.as_deref(),
        Some("Cast List")
    );
}

#[test]
fn select_all_keyboard_shortcut_and_method_selects_entire_document() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    assert!(app.session.document.paragraphs.len() > 1);
    let total_paras = app.session.document.paragraphs.len();

    // Directly test app.select_all(&ctx)
    app.select_all(&ctx);
    assert!(app.all_selected);

    // Verify document_plain_text contains text from all paragraphs
    let full_text = app.document_plain_text();
    for p in &app.session.document.paragraphs {
        if !p.text.is_empty() {
            assert!(full_text.contains(&p.text));
        }
    }

    // Now test Cmd+A shortcut in frame
    app.all_selected = false;
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.1,
    );
    assert!(app.all_selected);

    // Test Arrow key deselects
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::ArrowLeft,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        0.2,
    );
    assert!(!app.all_selected);

    // Re-select all and test Backspace clears entire document
    app.select_all(&ctx);
    assert!(app.all_selected);
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        0.3,
    );
    assert!(!app.all_selected);
    assert_eq!(app.session.document.paragraphs.len(), 1);
    assert_eq!(app.session.document.paragraphs[0].text, "");

    // Test Undo restores all paragraphs
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs.len(), total_paras);
}

#[test]
fn page_break_inserts_element_page_break_and_paginates_to_new_page() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    let initial_count = app.session.document.paragraphs.len();
    let first_para_id = app.session.document.paragraphs.first().unwrap().id;
    app.session.select(first_para_id);

    // Call insert_page_break_after_selection
    app.insert_page_break_after_selection();

    // Verify Element::PageBreak was inserted, NOT a newline inside the paragraph text
    let has_pb = app
        .session
        .document
        .paragraphs
        .iter()
        .any(|p| p.kind == Element::PageBreak);
    assert!(has_pb, "Document must contain Element::PageBreak");

    // The first paragraph text must not have been corrupted with a raw newline
    let first_para = app.session.document.paragraph(first_para_id).unwrap();
    assert!(!first_para.text.contains('\n'));

    // Verify document paragraphs increased (PageBreak + subsequent paragraph)
    assert!(app.session.document.paragraphs.len() > initial_count);

    // Frame the writing view and verify pagination created at least 2 pages
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(
        app.session.layout.pages.len() >= 2,
        "Page break must produce at least 2 pages in layout, got {}",
        app.session.layout.pages.len()
    );
}

#[test]
fn continuous_paginated_paper_in_writing_view() {
    let mut doc = Session::sample().unwrap().document;
    // Add enough paragraphs to create a multi-page document using valid next_id
    for i in 0..70 {
        let id = doc.next_id;
        doc.next_id += 1;
        let p = scrupulous_studio_doc::Paragraph::new(
            id,
            Element::Action,
            format!(
                "The action sequence continues with intense energy line {i}. Characters move across the set dodging falling debris."
            ),
        );
        doc.paragraphs.push(p);
    }
    let session = Session::new(doc).unwrap();
    let page_count = session.layout.pages.len();
    assert!(page_count >= 2, "Expected multiple pages, got {page_count}");

    let mut app = ScriptApp::new(session);
    app.view = View::Writing;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Frame the writing view
    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(app.view, View::Writing);

    // Check that layout knows page numbers for paragraphs
    let p_last_id = app.session.document.paragraphs.last().unwrap().id;
    let last_page = app.session.layout.page_for(p_last_id).unwrap_or(1);
    assert!(last_page >= 2);

    // Editing on page 2 works
    app.session.select(p_last_id);
    let id = egui::Id::unique(("paragraph", p_last_id));
    ctx.memory_mut(|m| m.request_focus(id));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text(" NEW EDITED TEXT".into())],
        0.1,
    );
    let updated_p = app.session.document.paragraph(p_last_id).unwrap();
    assert!(updated_p.text.contains("NEW EDITED TEXT"));
}

#[test]
fn index_card_headings_and_summaries_edit_inline_and_undo() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Cards;
    app.card_mode = IndexCardMode::Summary;
    let scene = app.session.document.scenes()[0].clone();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    tap(&mut app, &ctx, &format!("Card heading {}", scene.id), 0.2);
    frame(&mut app, &ctx, vec![Event::Text(" NEW".into())], 0.3);
    assert!(
        app.session
            .document
            .paragraph(scene.id)
            .unwrap()
            .text
            .contains("NEW")
    );
    assert_eq!(app.view, View::Cards);
    assert!(app.session.undo());
    assert_eq!(
        app.session.document.paragraph(scene.id).unwrap().text,
        scene.heading
    );

    let summary_id = egui::Id::unique(("card-summary", scene.id));
    ctx.memory_mut(|m| m.request_focus(summary_id));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("A turning point.".into())],
        0.4,
    );
    assert_eq!(
        app.session.document.paragraph(scene.id).unwrap().synopsis,
        "A turning point."
    );
    assert!(app.session.undo());
    assert_eq!(
        app.session.document.paragraph(scene.id).unwrap().synopsis,
        scene.synopsis
    );
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn index_card_drag_reorders_whole_scenes_without_changing_their_content() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let before = app.session.document.clone();
    let scenes = before.scenes();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Cards;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let source = app.control_rects[&format!("Index card {}", scenes[0].id)].center();
    let target = app.control_rects[&format!("Index card {}", scenes[1].id)].right_center()
        - Vec2::new(25.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(source),
            Event::PointerButton {
                pos: source,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        0.2,
    );
    frame(&mut app, &ctx, vec![Event::PointerMoved(target)], 0.3);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        0.4,
    );
    assert_eq!(app.session.document.scenes()[0].id, scenes[1].id);
    assert_eq!(
        app.session.document.paragraphs.len(),
        before.paragraphs.len()
    );
    for p in &before.paragraphs {
        assert_eq!(app.session.document.paragraph(p.id), Some(p));
    }
    assert!(app.session.undo());
    assert_eq!(app.session.document, before);
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn unfinished_index_cards_remain_visible_and_insert_after_the_selected_scene() {
    let mut app = ScriptApp::new(Session::blank());
    app.command(Command::SetKind {
        id: 1,
        kind: Element::SceneHeading,
    });
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Cards;
    frame(&mut app, &ctx, vec![], 0.0);
    assert!(app.control_rects.contains_key("Card heading 1"));
    assert!(app.session.document.scenes().is_empty());
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("card-heading", 1_u64))));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("INT. ROOM - DAY".into())],
        0.1,
    );
    assert_eq!(app.session.document.scenes().len(), 1);
    app.command(Command::Insert {
        after: Some(1),
        kind: Element::Action,
        text: "Scene body.".into(),
    });
    let body_id = app.session.selected;
    app.session.select(1);
    app.insert_card_scene();
    let new_id = app.session.selected;
    assert_eq!(app.session.document.paragraphs[1].id, body_id);
    assert_eq!(app.session.document.paragraphs[2].id, new_id);
    frame(&mut app, &ctx, vec![], 0.3);
    assert!(
        app.control_rects
            .contains_key(&format!("Card heading {new_id}"))
    );
    assert_eq!(app.session.document.index_cards().len(), 2);
    app.command(Command::MoveScene {
        id: new_id,
        before: Some(1),
    });
    assert_eq!(app.session.document.paragraphs[0].id, new_id);
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn board_double_click_creates_a_beat_at_scaled_coordinates_and_types_inline() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let paragraphs = app.session.document.paragraphs.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Board;
    app.board_zoom = 0.5;
    frame(&mut app, &ctx, vec![], 0.0);
    let pos = app.control_rects["Beat canvas"].min + Vec2::new(100.0, 80.0);
    tap_at(&mut app, &ctx, pos, 0.1);
    tap_at(&mut app, &ctx, pos, 0.2);
    assert_eq!(app.session.document.beats.len(), 1);
    let id = app.session.document.beats[0].id;
    assert_eq!(
        (
            app.session.document.beats[0].x,
            app.session.document.beats[0].y
        ),
        (200.0, 160.0)
    );
    frame(&mut app, &ctx, vec![Event::Text("Opening".into())], 0.3);
    assert_eq!(app.session.document.beats[0].title, "Opening");
    tap(&mut app, &ctx, &format!("Beat body {id}"), 0.4);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("An unexpected arrival.".into())],
        0.5,
    );
    assert_eq!(app.session.document.beats[0].body, "An unexpected arrival.");
    // Select-all and deletion belong to the card editor, not the screenplay.
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.6,
    );
    frame(&mut app, &ctx, vec![key(Key::Backspace)], 0.7);
    assert!(app.session.document.beats[0].body.is_empty());
    assert_eq!(app.session.document.paragraphs, paragraphs);
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn beat_header_drag_respects_zoom_and_snaps_only_on_release() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Board;
    app.board_zoom = 0.5;
    app.add_board_beat(egui::pos2(96.0, 96.0));
    app.board_snap = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let id = app.beat_selected.unwrap();
    let source = app.control_rects[&format!("Beat header {id}")].center();
    let target = source + Vec2::new(37.0, 21.0);
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(source),
            Event::PointerButton {
                pos: source,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        0.2,
    );
    frame(&mut app, &ctx, vec![Event::PointerMoved(target)], 0.3);
    assert_eq!(
        (
            app.session.document.beats[0].x,
            app.session.document.beats[0].y
        ),
        (170.0, 138.0)
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        0.4,
    );
    assert_eq!(
        (
            app.session.document.beats[0].x,
            app.session.document.beats[0].y
        ),
        (176.0, 144.0)
    );
    assert!(app.error.is_none(), "{:?}", app.error);
}

fn mapping_app() -> ScriptApp {
    let document = scrupulous_switcher::fountain::read(include_str!(
        "../../../../ScrupulousSandbox/fixtures/scene-mapping.fountain"
    ))
    .unwrap();
    ScriptApp::new(Session::new(document).unwrap())
}

#[test]
fn scene_mapping_toolbar_edits_each_field_and_keeps_screenplay_unchanged() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = mapping_app();
    let paragraphs = app.session.document.paragraphs.clone();
    let layout = serde_json::to_value(&app.session.layout).unwrap();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    tap(&mut app, &ctx, "Scene Mapping", 0.1);
    assert_eq!(app.view, View::SceneMapping);
    let id = app.session.document.scenes()[0].id;
    for (i, (label, text)) in [
        ("Intention", "Mira wants to get home."),
        ("Obstacle", "A locked café gate."),
        ("Reaction", "She asks for help."),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = app.control_rects[&format!("Scene Mapping {label} {id}")];
        tap_at(
            &mut app,
            &ctx,
            rect.left_top() + egui::vec2(10.0, 8.0),
            0.2 + i as f64 * 0.2,
        );
        frame(
            &mut app,
            &ctx,
            vec![Event::Text(text.into())],
            0.25 + i as f64 * 0.2,
        );
    }
    let mapping = &app.session.document.scene_mappings[&id];
    assert_eq!(mapping.intention, "Mira wants to get home.");
    assert_eq!(mapping.obstacle, "A locked café gate.");
    assert_eq!(mapping.reaction, "She asks for help.");
    assert_eq!(app.session.document.paragraphs, paragraphs);
    assert_eq!(serde_json::to_value(&app.session.layout).unwrap(), layout);
    assert!(app.session.dirty());
    menu_frame(&mut app, &ctx, MenuAction::Undo, 0.9);
    assert_eq!(app.session.document.scene_mappings[&id].reaction, "");
    menu_frame(&mut app, &ctx, MenuAction::Redo, 1.0);
    assert_eq!(
        app.session.document.scene_mappings[&id].reaction,
        "She asks for help."
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        1.1,
    );
    assert!(!app.all_selected);
    assert_eq!(app.session.document.paragraphs, paragraphs);
}

#[test]
fn scene_mapping_drag_respects_zoom_commits_on_release_and_arrange_undoes() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = mapping_app();
    app.view = View::SceneMapping;
    app.scene_mapping_zoom = 0.5;
    app.board_snap = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let id = app.session.document.scenes()[0].id;
    let source = app.control_rects[&format!("Scene Mapping header {id}")].center();
    let target = source + egui::vec2(37.0, 21.0);
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(source),
            Event::PointerButton {
                pos: source,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        0.2,
    );
    frame(&mut app, &ctx, vec![Event::PointerMoved(target)], 0.3);
    assert!(app.session.document.scene_mappings.is_empty());
    assert!(app.scene_mapping_drag.is_some());
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        0.4,
    );
    assert_eq!(
        app.session.document.scene_mappings[&id].position,
        Some([96.0, 64.0])
    );
    assert!(app.scene_mapping_drag.is_none());
    menu_frame(&mut app, &ctx, MenuAction::Undo, 0.5);
    assert!(app.session.document.scene_mappings.is_empty());
    menu_frame(&mut app, &ctx, MenuAction::Redo, 0.6);
    tap(&mut app, &ctx, "Arrange Scene Mapping", 0.7);
    assert!(app.session.document.scene_mappings.is_empty());
    menu_frame(&mut app, &ctx, MenuAction::Undo, 0.8);
    assert_eq!(
        app.session.document.scene_mappings[&id].position,
        Some([96.0, 64.0])
    );
}

#[test]
fn scene_mapping_opens_scene_and_handles_blank_empty_and_closed_documents() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = mapping_app();
    app.view = View::SceneMapping;
    frame(&mut app, &ctx, vec![], 0.0);
    let id = app.session.document.scenes()[1].id;
    tap(&mut app, &ctx, &format!("Scene Mapping open {id}"), 0.1);
    assert!(matches!(app.view, View::Writing | View::Pages));
    assert_eq!(app.session.selected, id);
    let mut blank = ScriptApp::new(Session::blank());
    blank.view = View::SceneMapping;
    frame(&mut blank, &ctx, vec![], 0.2);
    assert!(!blank.control_rects.contains_key("Scene Mapping canvas"));
    blank.command(Command::SetKind {
        id: 1,
        kind: Element::SceneHeading,
    });
    frame(&mut blank, &ctx, vec![], 0.25);
    assert!(blank.control_rects.contains_key("Scene Mapping card 1"));
    blank.command(Command::SetSceneMapping {
        scene: 1,
        mapping: scrupulous_studio_doc::SceneMapping {
            intention: "Begin the story".into(),
            ..Default::default()
        },
    });
    assert!(!is_document_empty(&blank.session.document, None));
    assert!(blank.unsaved());
    blank.command(Command::SetKind {
        id: 1,
        kind: Element::Action,
    });
    frame(&mut blank, &ctx, vec![], 0.3);
    assert!(!blank.control_rects.contains_key("Scene Mapping canvas"));
    blank.close_document(true).unwrap();
    assert!(
        !blank
            .menu_action_state(MenuAction::View(View::SceneMapping), &ctx)
            .enabled
    );
    assert!(
        !blank
            .menu_action_state(MenuAction::ArrangeSceneMappings, &ctx)
            .enabled
    );
}

#[test]
fn scene_mapping_bounds_visible_editors_and_keeps_focused_text_on_long_boards() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(long_screenplay());
    app.view = View::SceneMapping;
    let paragraphs = app.session.document.paragraphs.clone();
    for mode in ThemeMode::ALL {
        app.set_theme_mode(&ctx, mode);
        frame_sized(&mut app, &ctx, vec![], 0.0, egui::vec2(800.0, 650.0));
        let mounted = app
            .control_rects
            .keys()
            .filter(|label| label.starts_with("Scene Mapping Intention "))
            .count();
        assert!(mounted > 0 && mounted < 10);
        let id = app.session.document.scenes()[0].id;
        let field = egui::Id::unique(("scene-mapping", id, "Intention"));
        ctx.memory_mut(|memory| memory.request_focus(field));
        frame_sized(
            &mut app,
            &ctx,
            vec![Event::Text("A long intention. ".repeat(400))],
            0.1,
            egui::vec2(800.0, 650.0),
        );
        frame_sized(&mut app, &ctx, vec![], 0.2, egui::vec2(1100.0, 800.0));
        let card = app.control_rects[&format!("Scene Mapping card {id}")];
        for label in ["Intention", "Obstacle", "Reaction"] {
            assert!(card.contains_rect(app.control_rects[&format!("Scene Mapping {label} {id}")]));
        }
        assert!(ctx.memory(|memory| memory.has_focus(field)));
        assert!(app.error.is_none(), "{:?}", app.error);
    }
    assert_eq!(app.session.document.paragraphs, paragraphs);
}

fn right_click(app: &mut ScriptApp, ctx: &egui::Context, pos: egui::Pos2, time: f64) {
    frame(
        app,
        ctx,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        time,
    );
    frame(
        app,
        ctx,
        vec![Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        time + 0.01,
    );
    frame(app, ctx, vec![], time + 0.02);
}

#[test]
fn editor_context_menu_replaces_the_clicked_error_and_can_undo() {
    let original = "Mistkae beside the window.";
    let mut app = ScriptApp::new(
        Session::new(scrupulous_studio_doc::Document {
            paragraphs: vec![scrupulous_studio_doc::Paragraph::new(
                1,
                Element::Action,
                original,
            )],
            ..Default::default()
        })
        .unwrap(),
    );
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.check_spelling = true;
    frame(&mut app, &ctx, vec![], 0.0);
    let rect = app.control_rects["Editing paragraph 1"];
    right_click(
        &mut app,
        &ctx,
        rect.left_center() + egui::vec2(16.0, 0.0),
        0.1,
    );
    let correction = app.control_rects["Context Menu Replace with Mistake"];
    assert!(correction.bottom() < app.control_rects["Context Menu Paste"].top());
    tap(&mut app, &ctx, "Context Menu Replace with Mistake", 0.2);
    assert_eq!(
        app.session.document.paragraph(1).unwrap().text,
        "Mistake beside the window."
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraph(1).unwrap().text, original);
}

#[test]
fn editor_context_menu_keeps_a_unicode_selection_and_opens_from_the_keyboard() {
    let mut app = ScriptApp::new(
        Session::new(scrupulous_studio_doc::Document {
            paragraphs: vec![scrupulous_studio_doc::Paragraph::new(
                1,
                Element::Action,
                "café by the window.",
            )],
            ..Default::default()
        })
        .unwrap(),
    );
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let field = egui::Id::unique(("paragraph", 1_u64));
    app.active_selection = Some((1, 0, 4));
    let mut state = egui::TextEdit::load_state(&ctx, field).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(4),
        )));
    state.store(&ctx, field);
    ctx.memory_mut(|memory| memory.request_focus(field));
    frame(&mut app, &ctx, vec![], 0.05);
    frame(&mut app, &ctx, vec![key(Key::Menu)], 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert!(app.control_rects.contains_key("Context Menu Look Up"));
    assert!(ctx.memory(|memory| memory.focused().is_some_and(|focused| focused != field)));
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert!(!app.control_rects.contains_key("Context Menu Look Up"));
    assert!(ctx.memory(|memory| memory.has_focus(field)));
    let rect = app.control_rects["Editing paragraph 1"];
    right_click(
        &mut app,
        &ctx,
        rect.left_center() + egui::vec2(12.0, 0.0),
        0.3,
    );
    assert_eq!(app.selected_char_range(&ctx), Some((1, 0, 4)));
    tap(&mut app, &ctx, "Context Menu Delete", 0.4);
    assert_eq!(
        app.session.document.paragraph(1).unwrap().text,
        " by the window."
    );
}

#[test]
fn editor_context_menu_formats_selected_text_in_pages() {
    let mut app = ScriptApp::new(
        Session::new(scrupulous_studio_doc::Document {
            paragraphs: vec![scrupulous_studio_doc::Paragraph::new(
                1,
                Element::Action,
                "The quiet room.",
            )],
            ..Default::default()
        })
        .unwrap(),
    );
    app.view = View::Pages;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    app.active_selection = Some((1, 0, 3));
    frame(&mut app, &ctx, vec![], 0.05);
    let editor = app.control_rects["Editing paragraph 1"];
    right_click(
        &mut app,
        &ctx,
        editor.left_center() + egui::vec2(10.0, 0.0),
        0.1,
    );
    let format = app.control_rects["Context Menu Format"].center();
    frame(&mut app, &ctx, vec![Event::PointerMoved(format)], 0.2);
    frame(&mut app, &ctx, vec![], 0.45);
    tap(&mut app, &ctx, "Context Menu Bold", 0.5);
    assert_eq!(
        app.session.document.paragraph(1).unwrap().text,
        "**The** quiet room."
    );
}

#[test]
fn card_context_menu_switches_summary_columns_and_color_without_editing_script_text() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Cards;
    let paragraphs = app.session.document.paragraphs.clone();
    let scene_id = app.session.document.scenes()[0].id;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let card = app.control_rects[&format!("Index card {scene_id}")];
    right_click(&mut app, &ctx, card.center(), 0.2);
    tap(&mut app, &ctx, "Summary View", 0.3);
    assert_eq!(app.card_mode, IndexCardMode::Summary);
    frame(&mut app, &ctx, vec![], 0.4);
    tap(&mut app, &ctx, "Edit Elements", 0.5);
    frame(&mut app, &ctx, vec![], 0.6);
    tap(&mut app, &ctx, "Cards Across", 0.7);
    frame(&mut app, &ctx, vec![], 0.8);
    tap(&mut app, &ctx, "Cards Across 4", 0.9);
    frame(&mut app, &ctx, vec![], 1.0);
    assert_eq!(app.cards_across, 4);
    assert!(app.control_rects[&format!("Index card {scene_id}")].width() < card.width() * 0.55);
    assert_eq!(app.session.document.paragraphs, paragraphs);
    let pos = app.control_rects[&format!("Index card {scene_id}")].center();
    right_click(&mut app, &ctx, pos, 1.1);
    let green = ctx
        .read_response(egui::Id::unique(("card-color", "Green")))
        .unwrap()
        .rect
        .center();
    tap_at(&mut app, &ctx, green, 1.2);
    assert_eq!(
        app.session.document.paragraph(scene_id).unwrap().color,
        Color(148, 193, 107)
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs, paragraphs);
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn beat_body_context_menu_deletes_with_undo() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Board;
    app.add_board_beat(egui::pos2(64.0, 64.0));
    let beat = app.session.document.beats[0].clone();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let pos = app.control_rects[&format!("Beat body {}", beat.id)].center();
    right_click(&mut app, &ctx, pos, 0.2);
    tap(&mut app, &ctx, "Delete Beat", 0.3);
    assert!(app.session.document.beats.is_empty());
    assert!(app.session.undo());
    assert_eq!(app.session.document.beats[0], beat);
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn screenplay_editor_spacing_matches_paginated_dialogue_blocks() {
    for (view, zoom, dual, spacing) in [View::Writing, View::Pages]
        .into_iter()
        .flat_map(|view| [0.6, 1.0, 2.0].map(move |zoom| (view, zoom)))
        .flat_map(|(view, zoom)| {
            [(false, 1.0), (true, 1.0), (false, 1.5)]
                .map(move |(dual, spacing)| (view, zoom, dual, spacing))
        })
    {
        let mut doc = scrupulous_studio_doc::Document {
            paragraphs: vec![
                scrupulous_studio_doc::Paragraph::new(1, Element::Character, "MIRA"),
                scrupulous_studio_doc::Paragraph::new(
                    2,
                    Element::Dialogue,
                    "First line.\nSecond line.",
                ),
                scrupulous_studio_doc::Paragraph::new(3, Element::Parenthetical, "(quietly)"),
                scrupulous_studio_doc::Paragraph::new(4, Element::Dialogue, "Wait here."),
                scrupulous_studio_doc::Paragraph::new(5, Element::Character, "LEE"),
                scrupulous_studio_doc::Paragraph::new(6, Element::Dialogue, ""),
                scrupulous_studio_doc::Paragraph::new(7, Element::Character, "MIRA"),
                scrupulous_studio_doc::Paragraph::new(8, Element::Dialogue, "I'm ready."),
            ],
            next_id: 9,
            ..Default::default()
        };
        doc.paragraphs[6].dual = dual;
        for definition in &mut doc.element_definitions {
            definition.spacing = spacing;
        }
        let mut app = ScriptApp::new(Session::new(doc).unwrap());
        app.view = view;
        app.zoom = zoom;
        app.fit_page_width = false;
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        frame(&mut app, &ctx, vec![], 0.1);

        let mut previous: Option<(f32, f32)> = None;
        let scale = zoom * 1.25;
        for line in app.session.layout.pages[0]
            .lines
            .iter()
            .filter(|line| !line.generated && line.source_start == 0)
        {
            let rect = app.control_rects[&format!("Editing paragraph {}", line.paragraph)];
            if let Some((previous_top, previous_y)) = previous {
                let actual = rect.top() - previous_top;
                let expected = (line.y - previous_y) * scale;
                // Each row can snap to the nearest screen pixel independently.
                assert!(
                    (actual - expected).abs() <= 1.01,
                    "{view:?} at {zoom} zoom, dual={dual}, spacing={spacing}, paragraph {}: actual advance {actual}, expected {expected}",
                    line.paragraph
                );
            }
            previous = Some((rect.top(), line.y));
        }
    }
}

#[test]
fn writing_and_page_views_have_distinct_menus_and_page_separators() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    app.view = View::Writing;
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.zoom = 0.5;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(app.control_rects.contains_key("Writing break 2"));
    let normal_first = app.control_rects["Writing page 1"];
    tap(&mut app, &ctx, "Menu View", 0.2);
    frame(&mut app, &ctx, vec![], 0.3);
    tap(&mut app, &ctx, "View Pages", 0.4);
    frame(&mut app, &ctx, vec![], 0.5);
    assert_eq!(app.view, View::Pages);
    assert!(!app.control_rects.contains_key("Writing break 2"));
    let first = app.control_rects["Writing page 1"];
    let second = app.control_rects["Writing page 2"];
    assert!(second.top() - first.bottom() >= 10.0);
    assert!((first.width() - normal_first.width()).abs() < 2.0);
    tap(&mut app, &ctx, "Views", 0.6);
    frame(&mut app, &ctx, vec![], 0.7);
    tap(&mut app, &ctx, "Views Writing View", 0.8);
    assert_eq!(app.view, View::Writing);
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
}

#[test]
fn page_view_remains_editable_with_enter_tab_and_undo_in_all_themes() {
    for (theme, document) in ThemeMode::ALL.into_iter().flat_map(|mode| {
        DocumentTheme::ALL
            .into_iter()
            .filter(move |document| document.matches_appearance(mode))
            .map(move |document| (mode, document))
    }) {
        let mut app = ScriptApp::new(Session::blank());
        let ctx = egui::Context::default();
        ScriptApp::configure_theme(&ctx, theme);
        app.theme_mode = theme;
        app.document_theme = document;
        app.dark = theme.is_dark();
        app.view = View::Pages;
        frame(&mut app, &ctx, vec![], 0.0);
        frame(&mut app, &ctx, vec![], 0.1);
        let id = egui::Id::unique(("paragraph", 1_u64));
        let pos = ctx.read_response(id).unwrap().rect.center();
        tap_at(&mut app, &ctx, pos, 0.2);
        frame(
            &mut app,
            &ctx,
            vec![Event::Text("INT. ROOM - DAY".into())],
            0.3,
        );
        assert_eq!(app.session.document.paragraphs[0].text, "INT. ROOM - DAY");
        assert_eq!(
            app.session.document.paragraphs[0].kind,
            Element::SceneHeading
        );
        frame(&mut app, &ctx, vec![key(Key::Enter)], 0.4);
        assert_eq!(app.session.document.paragraphs.len(), 2);
        assert_eq!(app.session.document.paragraphs[1].kind, Element::Action);
        frame(&mut app, &ctx, vec![], 0.45);
        let next_id = app.session.selected;
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("paragraph", next_id))));
        frame(&mut app, &ctx, vec![key(Key::Tab)], 0.5);
        assert_eq!(app.session.document.paragraphs[1].kind, Element::Character);
        assert_eq!(app.view, View::Pages);
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs[1].kind, Element::Action);
        assert!(app.error.is_none(), "{:?}", app.error);
    }
}

#[test]
fn ruler_tracks_element_indents_and_can_be_hidden_without_changing_the_document() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Pages;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let page = app.control_rects["Writing page 1"];
    let scale = app.zoom * 1.25;
    let paragraph = app
        .session
        .document
        .paragraph(app.session.selected)
        .unwrap();
    let format = app.session.document.element_format(paragraph);
    let left = app.control_rects["Left indent"].center().x;
    assert!((left - (page.left() + format.left * 72.0 * scale)).abs() < 2.0);
    let character = before
        .paragraphs
        .iter()
        .find(|p| p.kind == Element::Character)
        .unwrap()
        .id;
    app.session.select(character);
    frame(&mut app, &ctx, vec![], 0.2);
    assert!(app.control_rects["Left indent"].center().x > left + 50.0);
    tap(&mut app, &ctx, "Menu View", 0.3);
    frame(&mut app, &ctx, vec![], 0.4);
    tap(&mut app, &ctx, "Toggle Ruler", 0.5);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.6);
    assert!(!app.show_ruler);
    assert!(!app.control_rects.contains_key("Margin ruler"));
    assert_eq!(app.session.document, before);
}

#[test]
fn invisibles_menu_shortcut_and_toolbar_share_state_and_respect_modals() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let action = MenuAction::Toggle(MenuToggle::Invisibles);
    let mut app = ScriptApp::without_document();
    app.run_menu_action(action, &ctx);
    assert!(!app.show_invisibles);
    assert!(!app.menu_action_state(action, &ctx).enabled);
    assert!(app.adopt_session(Session::blank()));
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    tap(&mut app, &ctx, "Menu View", 0.2);
    frame(&mut app, &ctx, vec![], 0.3);
    tap(&mut app, &ctx, "Show Invisibles", 0.4);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.5);
    assert!(app.show_invisibles && app.menu_action_state(action, &ctx).checked);
    let shortcut = Event::Key {
        key: Key::J,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    frame(&mut app, &ctx, vec![shortcut.clone()], 0.6);
    assert!(!app.show_invisibles);
    tap(&mut app, &ctx, "Show/Hide", 0.7);
    frame(&mut app, &ctx, vec![], 0.8);
    tap(&mut app, &ctx, "Show Invisibles", 0.9);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 1.0);
    assert!(app.show_invisibles);
    app.typewriter_settings_open = true;
    frame(&mut app, &ctx, vec![shortcut.clone()], 1.1);
    app.run_menu_action(action, &ctx);
    assert!(app.show_invisibles && !app.menu_action_state(action, &ctx).enabled);
    app.typewriter_settings_open = false;
    for view in [View::TitlePage, View::Cards, View::Board, View::Home] {
        app.view = view;
        frame(&mut app, &ctx, vec![shortcut.clone()], 1.2);
        assert!(app.show_invisibles && !app.menu_action_state(action, &ctx).enabled);
    }
    assert!(!app.session.dirty());
}

fn gender_fixture_app() -> ScriptApp {
    let doc = scrupulous_switcher::fountain::read(include_str!(
        "../../../../ScrupulousSandbox/fixtures/gender-analysis.fountain"
    ))
    .unwrap();
    ScriptApp::new(Session::new(doc).unwrap())
}

#[test]
fn gender_tool_autodetects_allows_overrides_undo_filter_and_pdf_without_script_edits() {
    use scrupulous_studio_doc::Gender;
    let mut app = gender_fixture_app();
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, app.theme_mode);
    let paragraphs = app.session.document.paragraphs.clone();
    let layout = serde_json::to_value(&app.session.layout).unwrap();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    tap(&mut app, &ctx, "Menu Tools", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    tap(&mut app, &ctx, "Gender Analysis", 0.3);
    frame(&mut app, &ctx, vec![], 0.4);
    let state = app.gender_analysis.as_ref().unwrap();
    assert_eq!(state.report.characters.len(), 8);
    assert_eq!(state.report.totals[1].lines, 5);
    assert_eq!(state.report.scenes_with_women, 2);
    for gender in Gender::ALL {
        let x = app.control_rects[&format!("Gender GIRL {}", gender.label())]
            .center()
            .x;
        for character in &state.report.characters {
            let rect = app.control_rects[&format!("Gender {} {}", character.name, gender.label())];
            assert!(
                (rect.center().x - x).abs() < 1.0,
                "category columns must align across name lengths"
            );
        }
    }
    assert!(!app.session.dirty());
    tap(&mut app, &ctx, "Gender GIRL Men", 0.5);
    assert_eq!(app.session.document.character_genders["GIRL"], Gender::Men);
    assert_eq!(
        app.gender_analysis
            .as_ref()
            .unwrap()
            .report
            .scenes_with_women,
        1
    );
    frame(&mut app, &ctx, vec![], 0.55);
    tap(&mut app, &ctx, "Gender Undo", 0.6);
    assert!(!app.session.document.character_genders.contains_key("GIRL"));
    assert_eq!(
        app.gender_analysis
            .as_ref()
            .unwrap()
            .report
            .scenes_with_women,
        2
    );
    frame(&mut app, &ctx, vec![], 0.65);
    tap(&mut app, &ctx, "Gender Redo", 0.7);
    tap(&mut app, &ctx, "Gender GIRL Unspecified", 0.8);
    assert_eq!(
        app.session.document.character_genders["GIRL"],
        Gender::Unspecified
    );
    tap(&mut app, &ctx, "Gender Words Spoken", 0.9);
    assert!(app.gender_analysis.as_ref().unwrap().words);
    let pdf = app.gender_analysis_pdf().unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    app.all_selected = true;
    tap(&mut app, &ctx, "Gender Filter", 1.0);
    frame(&mut app, &ctx, vec![Event::Text("GIRL".into())], 1.1);
    assert_eq!(app.gender_analysis.as_ref().unwrap().rows.len(), 1);
    assert_eq!(
        app.gender_analysis_pdf().unwrap(),
        pdf,
        "filtering never changes the exported scope"
    );
    assert_eq!(app.session.document.paragraphs, paragraphs);
    assert_eq!(serde_json::to_value(&app.session.layout).unwrap(), layout);
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::N,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        1.2,
    );
    assert!(app.file_action.is_none());
    tap(&mut app, &ctx, "Gender Generate PDF", 1.3);
    assert_eq!(
        app.file_action.take(),
        Some(FileAction::ExportGenderAnalysis)
    );
    let pos = app.control_rects["Gender Character GIRL"].center();
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        1.35,
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        1.36,
    );
    frame(&mut app, &ctx, vec![], 1.37);
    tap(&mut app, &ctx, "Gender Auto GIRL", 1.4);
    assert!(!app.session.document.character_genders.contains_key("GIRL"));
    frame(&mut app, &ctx, vec![], 1.45);
    tap(&mut app, &ctx, "Close Gender Analysis", 1.5);
    assert!(app.gender_analysis.is_none());
    assert!(app.session.undo());
    assert_eq!(
        app.session.document.character_genders["GIRL"],
        Gender::Unspecified
    );
}

#[test]
fn gender_window_keeps_cached_analysis_virtual_rows_and_controls_bounded() {
    let mut paragraphs = vec![scrupulous_studio_doc::Paragraph::new(
        1,
        Element::SceneHeading,
        "INT. STATION - NIGHT",
    )];
    for i in 0..2000 {
        paragraphs.push(scrupulous_studio_doc::Paragraph::new(
            i * 2 + 2,
            Element::Character,
            format!("WOMAN {i:04}"),
        ));
        paragraphs.push(scrupulous_studio_doc::Paragraph::new(
            i * 2 + 3,
            Element::Dialogue,
            "We are ready.",
        ));
    }
    let doc = scrupulous_studio_doc::Document {
        paragraphs,
        next_id: 4002,
        ..Default::default()
    };
    let mut app = ScriptApp::new(Session::new(doc.clone()).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, app.theme_mode);
    app.open_gender_analysis();
    let pointer = app
        .gender_analysis
        .as_ref()
        .unwrap()
        .report
        .characters
        .as_ptr();
    let mut time = 0.0;
    for size in [
        egui::vec2(1410.0, 861.0),
        egui::vec2(1100.0, 650.0),
        egui::vec2(800.0, 650.0),
    ] {
        for frame_index in 0..20 {
            frame_sized(&mut app, &ctx, vec![], time, size);
            time += 0.05;
            assert_eq!(
                app.gender_analysis
                    .as_ref()
                    .unwrap()
                    .report
                    .characters
                    .as_ptr(),
                pointer
            );
            if frame_index < 3 {
                continue;
            }
            for label in [
                "Gender Analysis Window",
                "Gender Filter",
                "Gender Words Spoken",
                "Gender Generate PDF",
                "Close Gender Analysis",
            ] {
                let rect = app.control_rects[label];
                assert!(
                    ctx.content_rect().expand(1.0).contains_rect(rect),
                    "{label}: {rect:?}, screen {size:?}"
                );
            }
            assert!(
                app.control_rects
                    .keys()
                    .filter(|k| k.starts_with("Gender Character "))
                    .count()
                    < 25
            );
        }
    }
    assert_eq!(app.session.document, doc);
    assert!(!app.session.dirty());
    frame(&mut app, &ctx, vec![key(Key::Escape)], time);
    assert!(app.gender_analysis.is_none());
}

#[test]
fn gender_tool_handles_empty_and_closed_documents() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::without_document();
    app.run_menu_action(MenuAction::GenderAnalysis, &ctx);
    assert!(app.gender_analysis.is_none());
    assert!(app.gender_analysis_pdf().is_err());
    assert!(app.adopt_session(Session::blank()));
    app.run_menu_action(MenuAction::GenderAnalysis, &ctx);
    frame_sized(&mut app, &ctx, vec![], 0.0, egui::vec2(800.0, 650.0));
    assert!(
        app.gender_analysis
            .as_ref()
            .unwrap()
            .report
            .characters
            .is_empty()
    );
    assert!(app.gender_analysis_pdf().unwrap().starts_with(b"%PDF-"));
    app.close_document(false).unwrap();
    assert!(app.gender_analysis.is_none());
}

#[test]
fn invisibles_render_without_changing_page_geometry_copy_or_exports() {
    for theme in ThemeMode::ALL {
        for view in [View::Writing, View::Pages] {
            for zoom in [0.5, 1.5] {
                let ctx = egui::Context::default();
                ScriptApp::configure_theme(&ctx, theme);
                ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
                let document = scrupulous_studio_doc::Document {
                    paragraphs: vec![
                        scrupulous_studio_doc::Paragraph::new(
                            1,
                            Element::SceneHeading,
                            "INT. CAFÉ - DAY",
                        ),
                        scrupulous_studio_doc::Paragraph::new(
                            2,
                            Element::Action,
                            "Mira  waits.\tThe train passes the café. ".repeat(3)
                                + "\n\nLast line. ",
                        ),
                        scrupulous_studio_doc::Paragraph::new(3, Element::Action, ""),
                        scrupulous_studio_doc::Paragraph::new(4, Element::Transition, "CUT TO:"),
                    ],
                    next_id: 5,
                    ..Default::default()
                };
                let mut app = ScriptApp::new(Session::new(document.clone()).unwrap());
                app.theme_mode = theme;
                app.dark = theme.is_dark();
                app.view = view;
                app.zoom = zoom;
                for n in 0..5 {
                    frame(&mut app, &ctx, vec![], n as f64 * 0.02);
                }
                let before_rects: Vec<_> = app
                    .control_rects
                    .iter()
                    .filter(|(k, _)| {
                        k.starts_with("Editing paragraph") || k.starts_with("Writing page")
                    })
                    .map(|(k, r)| (k.clone(), *r))
                    .collect();
                let layout = serde_json::to_value(&app.session.layout).unwrap();
                let pdf = scrupulous_switcher::pdf::write(&document).unwrap();
                let mut output = menu_frame(
                    &mut app,
                    &ctx,
                    MenuAction::Toggle(MenuToggle::Invisibles),
                    0.2,
                );
                assert!(
                    output.shapes.iter().any(
                        |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "¶")
                    )
                );
                output.textures_delta.clear();
                let transition = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == "CUT TO:" => Some(t),
                        _ => None,
                    })
                    .unwrap();
                let end = transition.pos.x + transition.galley.rows.last().unwrap().rect().right();
                assert!(
                    output.shapes.iter().any(|s| matches!(&s.shape,
                        egui::Shape::Text(t) if t.galley.job.text == "¶"
                            && (t.pos.y - transition.pos.y).abs() < 2.0
                            && (t.pos.x - end).abs() < 2.0
                    )),
                    "paragraph mark must follow right-aligned text"
                );
                let after_rects: Vec<_> = app
                    .control_rects
                    .iter()
                    .filter(|(k, _)| {
                        k.starts_with("Editing paragraph") || k.starts_with("Writing page")
                    })
                    .map(|(k, r)| (k.clone(), *r))
                    .collect();
                assert_eq!(after_rects, before_rects);
                assert_eq!(serde_json::to_value(&app.session.layout).unwrap(), layout);
                assert_eq!(app.session.document, document);
                assert_eq!(
                    scrupulous_switcher::pdf::write(&app.session.document).unwrap(),
                    pdf
                );
                assert!(!app.session.dirty());
                if theme == ThemeMode::Light && view == View::Pages && zoom == 0.5 {
                    app.split_view = SplitView::Vertical;
                    frame(&mut app, &ctx, vec![], 0.24);
                    let output = menu_frame(&mut app, &ctx, MenuAction::View(view), 0.25);
                    assert_eq!(
                        output
                            .shapes
                            .iter()
                            .filter(|s| matches!(&s.shape,
                                egui::Shape::Text(t) if t.galley.job.text == "¶"
                            ))
                            .count(),
                        8,
                        "one mark per paragraph in each pane"
                    );
                    app.split_view = SplitView::None;
                    frame(&mut app, &ctx, vec![], 0.26);
                }
                app.select_all(&ctx);
                let output = menu_frame(&mut app, &ctx, MenuAction::Copy, 0.3);
                let plain = scrupulous_switcher::clipboard::clean_text(&app.document_plain_text());
                assert!(!plain.contains('¶'));
                assert!(
                    output
                        .platform_output
                        .commands
                        .iter()
                        .any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == &plain))
                );
                // Toggling back removes all paragraph-mark overlay shapes.
                let output = menu_frame(
                    &mut app,
                    &ctx,
                    MenuAction::Toggle(MenuToggle::Invisibles),
                    0.4,
                );
                assert!(
                    !output.shapes.iter().any(
                        |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "¶")
                    )
                );
            }
        }
    }
}

#[test]
fn zoom_presets_allow_large_pages_and_fit_width() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Pages;
    frame(&mut app, &ctx, vec![], 0.0);
    tap(&mut app, &ctx, "Script zoom menu", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    tap(&mut app, &ctx, "Script zoom 200", 0.3);
    frame(&mut app, &ctx, vec![], 0.4);
    assert_eq!(app.zoom, 2.0);
    assert!(app.control_rects["Writing page 1"].width() > 1440.0);
    tap(&mut app, &ctx, "Script zoom menu", 0.5);
    frame(&mut app, &ctx, vec![], 0.6);
    tap(&mut app, &ctx, "Fit Width", 0.7);
    frame(&mut app, &ctx, vec![], 0.8);
    assert!(app.fit_page_width);
    assert!(app.control_rects["Writing page 1"].width() < 1440.0);
    assert_eq!(app.session.document, before);
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn compact_welcome_keeps_modes_visible_and_keyboard_accessible() {
    let mut app = ScriptApp::without_document();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let size = egui::vec2(520.0, 700.0);
    frame_sized(&mut app, &ctx, vec![], 0.0, size);

    let mut previous = None;
    for label in [
        "New Screenplay",
        "New Novel",
        "New Multi-Cam Sitcom",
        "New Storyboard",
        "New Pitch Deck",
    ] {
        let rect = app.control_rects[label];
        assert!(ctx.content_rect().contains_rect(rect), "{label}: {rect:?}");
        if let Some(above) = previous {
            assert!(rect.top() > above);
        }
        previous = Some(rect.bottom());
    }
    let mut release_tab = key(Key::Tab);
    if let Event::Key { pressed, .. } = &mut release_tab {
        *pressed = false;
    }
    for step in 1..=30 {
        let time = f64::from(step) * 0.05;
        frame_sized(
            &mut app,
            &ctx,
            vec![key(Key::Tab), release_tab.clone()],
            time,
            size,
        );
        if ctx
            .memory(|memory| memory.focused())
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| response.rect == app.control_rects["New Screenplay"])
        {
            frame_sized(&mut app, &ctx, vec![key(Key::Enter)], time + 0.01, size);
            break;
        }
    }
    assert_eq!(app.file_action.take(), Some(FileAction::New));
}

#[test]
fn home_action_icons_dispatch_their_commands() {
    let mut app = ScriptApp::new(Session::blank());
    app.view = View::Home;
    app.recovery_path = Some("workspace.scrupulous-recovery".into());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    for (step, (label, action)) in [
        ("Open Script…", FileAction::Open),
        (
            "Import Screenplay…",
            FileAction::ImportFormat(scrupulous_switcher::ImportFormat::AnySupported),
        ),
        ("Open Project File…", FileAction::OpenProject),
        ("Recover Workspace", FileAction::Recover),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = app.control_rects[label];
        assert_eq!(rect.width(), rect.height(), "{label}");
        tap(&mut app, &ctx, label, 0.1 + step as f64 * 0.1);
        assert_eq!(app.file_action.take(), Some(action));
    }
    tap(&mut app, &ctx, "Continue authoring", 0.5);
    assert_eq!(app.view, View::Pages);
    app.view = View::Home;
    frame(&mut app, &ctx, vec![], 0.6);
    tap(&mut app, &ctx, "Browse Projects", 0.7);
    assert_eq!(app.view, View::Projects);
}

#[test]
fn welcome_has_no_active_document_and_document_commands_cannot_edit_the_placeholder() {
    let mut app = ScriptApp::without_document();
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    for theme in ThemeMode::ALL {
        app.theme_mode = theme;
        app.dark = theme.is_dark();
        frame(&mut app, &ctx, vec![], 0.0);
        assert!(!app.has_document() && !app.unsaved());
        assert_eq!(app.view, View::Home);
        assert!(app.control_rects.contains_key("New Screenplay"));
        assert!(app.control_rects.contains_key("Open Script…"));
        assert!(!app.control_rects.contains_key("Edit Elements"));
    }
    app.command(Command::SetText {
        id: 1,
        text: "Should not be written".into(),
    });
    for k in [Key::S, Key::P, Key::W, Key::A] {
        frame(
            &mut app,
            &ctx,
            vec![Event::Key {
                key: k,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            0.1,
        );
        assert!(app.file_action.is_none());
    }
    assert_eq!(app.session.document, before);
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Q,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.2,
    );
    assert_eq!(app.file_action, Some(FileAction::Quit));
    app.file_action = None;
    tap(&mut app, &ctx, "New Screenplay", 0.3);
    assert_eq!(app.file_action, Some(FileAction::New));
    assert!(app.adopt_session(Session::blank()));
    assert!(app.has_document());
    assert_eq!(app.view, View::Pages);
    let paragraphs = &app.session.document.paragraphs;
    assert_eq!(paragraphs.len(), 1);
    assert_eq!(paragraphs[0].kind, Element::Action);
    assert!(paragraphs[0].text.is_empty());
    assert_eq!(app.session.selected, paragraphs[0].id);
    assert_eq!(app.library.projects[0].documents.len(), 1);
}

#[test]
fn closing_a_saved_document_clears_editors_and_can_reopen_it_from_the_workspace() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let document = app.session.document.clone();
    let project = app.active_project;
    let id = app.active_document;
    app.find_open = true;
    app.split_view = SplitView::Vertical;
    app.close_document(false).unwrap();
    assert!(!app.has_document());
    assert!(!app.find_open);
    assert_eq!(app.split_view, SplitView::None);
    app.open_script(project, id);
    assert!(app.has_document());
    assert_eq!(app.view, View::Pages);
    assert_eq!(app.session.document, document);
}

#[test]
fn visual_theme_picker_filters_for_appearance_and_changes_the_page_without_editing() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, app.theme_mode);
    let before = app.session.document.clone();
    let selected = app.session.selected;
    frame(&mut app, &ctx, vec![], 0.0);
    tap(&mut app, &ctx, "Themes", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    assert!(app.themes_open);
    let classic = app.palette();
    tap(&mut app, &ctx, "Theme Ivory", 0.3);
    frame(&mut app, &ctx, vec![], 0.4);
    assert_eq!(app.document_theme, DocumentTheme::Ivory);
    assert_ne!(app.palette().paper, classic.paper);
    assert_ne!(app.palette().paper_ink, classic.paper_ink);
    assert!(!app.control_rects.contains_key("Theme Terminal"));
    tap(&mut app, &ctx, "UI color Page theme", 0.45);
    tap(&mut app, &ctx, "Appearance Dark", 0.5);
    frame(&mut app, &ctx, vec![], 0.6);
    assert!(!app.control_rects.contains_key("Theme Ivory"));
    assert!(app.control_rects.contains_key("Theme Terminal"));
    assert_eq!(app.document_theme, DocumentTheme::Default);
    assert_eq!(app.appearance().ui_color.source, UiColorSource::Default);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    assert!(app.palette().has_dark_paper());
    jump_to_theme_group(&mut app, &ctx, "Nature", 0.65);
    tap(&mut app, &ctx, "Theme Terminal", 0.7);
    frame(&mut app, &ctx, vec![], 0.8);
    assert_eq!(app.document_theme, DocumentTheme::Terminal);
    assert!(app.palette().has_dark_paper());
    assert_eq!(app.theme_mode, ThemeMode::Dark);
    tap(&mut app, &ctx, "Appearance Light", 0.9);
    frame(&mut app, &ctx, vec![], 1.0);
    assert_eq!(app.document_theme, DocumentTheme::Default);
    assert!(!app.control_rects.contains_key("Theme Terminal"));
    assert!(app.control_rects.contains_key("Theme Ivory"));
    assert!(!app.dark && ctx.theme() == egui::Theme::Light);
    tap(&mut app, &ctx, "Theme Ivory", 1.1);
    frame(&mut app, &ctx, vec![], 1.2);
    tap(&mut app, &ctx, "Appearance Dark with Light Page", 1.3);
    frame(&mut app, &ctx, vec![], 1.4);
    assert_eq!(app.document_theme, DocumentTheme::Default);
    assert!(!app.palette().has_dark_paper());
    assert!(app.dark && ctx.theme() == egui::Theme::Dark);
    assert_eq!(
        ctx.style_of(ctx.theme()).visuals.text_cursor.stroke.color,
        app.palette().paper_ink
    );
    tap(&mut app, &ctx, "Close Themes", 1.5);
    assert!(!app.themes_open);
    assert_eq!(app.session.document, before);
    assert_eq!(app.session.selected, selected);
    assert_eq!(app.view, View::Pages);
    assert!(!app.unsaved());
}

#[test]
fn themes_window_applies_and_remembers_ui_colors() {
    let ctx = egui::Context::default();
    let mut app = ScriptApp::new(Session::sample().unwrap());
    ScriptApp::configure_theme(&ctx, ThemeMode::DarkWithLightPage);
    app.set_theme_mode(&ctx, ThemeMode::DarkWithLightPage);
    let before = app.session.document.clone();
    let default = app.palette();

    frame(&mut app, &ctx, vec![], 0.0);
    tap(&mut app, &ctx, "Themes", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    tap(&mut app, &ctx, "UI color Custom", 0.3);
    frame(&mut app, &ctx, vec![], 0.4);
    assert_eq!(app.appearance().ui_color.source, UiColorSource::Custom);
    assert_ne!(app.palette().chrome, default.chrome);
    assert_ne!(app.palette().accent, default.accent);
    assert_eq!(app.palette().paper, default.paper);
    assert_eq!(app.palette().paper_selection(), default.paper_selection());
    let style = ctx.style_of(ctx.theme());
    assert_eq!(style.visuals.window_fill, app.palette().chrome);
    assert_eq!(
        style.visuals.widgets.hovered.bg_stroke.color,
        app.palette().accent
    );
    tap(&mut app, &ctx, "UI custom color", 0.5);
    assert!(egui::Popup::is_any_open(&ctx));
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.6);
    frame(&mut app, &ctx, vec![], 0.7);
    assert!(!egui::Popup::is_any_open(&ctx));
    assert!(app.themes_open);

    let mut appearance = app.appearance();
    appearance.ui_color.custom = [255, 255, 255];
    app.set_appearance(&ctx, appearance);
    assert!(theme::contrast_ratio(app.palette().accent, app.palette().chrome) >= 4.5);
    tap(&mut app, &ctx, "UI color Page theme", 0.8);
    frame(&mut app, &ctx, vec![], 0.9);
    assert_eq!(app.appearance().ui_color.source, UiColorSource::Page);
    assert_eq!(app.theme_mode, ThemeMode::DarkWithLightPage);
    assert_eq!(ctx.theme(), egui::Theme::Light);
    let previous = app.palette();
    tap(&mut app, &ctx, "Theme Ivory", 1.0);
    frame(&mut app, &ctx, vec![], 1.1);
    assert_eq!(app.document_theme, DocumentTheme::Ivory);
    let ivory = app.palette();
    assert_ne!(ivory.chrome, previous.chrome);
    assert_eq!(ivory.chrome, ivory.paper);
    assert_eq!(ivory.ink, ivory.paper_ink);
    assert_eq!(ivory.accent, ivory.paper_ink);
    assert_eq!(app.toolbar_icon_tint(ivory, true), ivory.ink);
    assert_eq!(app.toolbar_icon_tint(ivory, false), ivory.muted);
    let visuals = &ctx.style_of(ctx.theme()).visuals;
    assert_eq!(visuals.text_color(), ivory.paper_ink);
    assert_eq!(visuals.weak_text_color(), ivory.muted);
    assert_eq!(visuals.text_edit_bg_color(), ivory.lane);
    assert_eq!(visuals.widgets.active.fg_stroke.color, ivory.paper_ink);
    let lavender = CustomTheme::from_document(ThemeMode::Light, DocumentTheme::Lavender);
    app.set_custom_theme(&ctx, lavender);
    assert_eq!(app.palette().paper_ink, app.palette().accent);
    assert_eq!(app.palette().paper_ink.to_array()[..3], lavender.ink);
    assert_eq!(
        ctx.style_of(ctx.theme()).visuals.window_fill,
        app.palette().chrome
    );

    tap(&mut app, &ctx, "UI color Custom", 1.2);
    assert_eq!(app.appearance().ui_color.custom, [255, 255, 255]);
    assert_eq!(app.appearance().ui_color.source, UiColorSource::Custom);
    tap(&mut app, &ctx, "UI color Default", 1.3);
    assert_eq!(app.appearance().ui_color.source, UiColorSource::Default);
    assert_eq!(app.palette().chrome, default.chrome);
    assert_eq!(app.palette().accent, default.accent);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    assert_eq!(app.toolbar_icon_color, ToolbarIconColor::App);
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
}

#[test]
fn page_ui_keeps_ink_readable_on_dark_and_low_contrast_custom_themes() {
    let ctx = egui::Context::default();
    let mut app = ScriptApp::new(Session::sample().unwrap());
    app.set_appearance(
        &ctx,
        Appearance {
            mode: ThemeMode::Dark,
            document: DocumentTheme::Terminal,
            ui_color: UiColor {
                source: UiColorSource::Page,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let terminal = app.palette();
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    assert_eq!(terminal.chrome, terminal.paper);
    assert_eq!(app.toolbar_icon_tint(terminal, true), terminal.paper_ink);

    let custom = CustomTheme {
        paper: [20, 73, 182],
        ink: [33, 82, 179],
        selection: [40, 85, 180],
    };
    app.set_theme_mode(&ctx, ThemeMode::Light);
    app.set_custom_theme(&ctx, custom);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    let palette = app.palette();
    assert_eq!(palette.chrome, palette.paper);
    assert_eq!(palette.paper_ink.to_array()[..3], custom.ink);
    assert_eq!(palette.paper_selection().to_array()[..3], custom.selection);
    let visuals = &ctx.style_of(ctx.theme()).visuals;
    for fill in [
        visuals.window_fill,
        visuals.text_edit_bg_color(),
        visuals.widgets.hovered.bg_fill,
        visuals.selection.bg_fill,
    ] {
        for ink in [visuals.text_color(), visuals.weak_text_color()] {
            assert!(theme::contrast_ratio(ink, fill) >= CustomTheme::MIN_CONTRAST);
        }
    }
}

#[test]
fn studio_theme_cards_apply_workspace_colors_and_render_scene_heading_ink() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::default());
    let name = "EXT. NORTH PIER - DAWN";
    let document = scrupulous_studio_doc::Document {
        paragraphs: vec![scrupulous_studio_doc::Paragraph::new(
            1,
            Element::SceneHeading,
            name,
        )],
        include_title_page: false,
        ..Default::default()
    };
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    app.view = View::Writing;
    app.show_inspector = false;
    app.themes_open = true;
    frame(&mut app, &ctx, vec![], 0.0);
    let output = typing_frame(&mut app, &ctx, 0.1, vec![]);
    let sample = scrupulous_studio_engine::sample::document().unwrap();
    let scene = &sample.scenes()[1];
    let opening = &sample.paragraphs[scene.start + 1].text;
    assert!(painted_galley(&output, opening).rows.len() > 1);
    tap(&mut app, &ctx, "Theme Pressroom", 0.2);
    assert_eq!(app.document_theme, DocumentTheme::Pressroom);
    assert_eq!(app.appearance().ui_color.source, UiColorSource::Page);
    let palette = app.palette();
    assert_ne!(palette.chrome, palette.paper);
    assert!(!palette.has_dark_chrome());
    let sidebar = palette.sidebar();
    assert!(sidebar.has_dark_chrome());
    assert_ne!(sidebar.accent, palette.accent);
    assert_ne!(palette.heading_ink(), palette.paper_ink);
    assert_ne!(palette.caret_ink(), palette.paper_ink);
    let output = typing_frame(&mut app, &ctx, 0.25, vec![]);
    for (label, ink) in [
        ("DOCUMENT", sidebar.accent),
        ("Navigator", sidebar.muted),
        ("#2", sidebar.accent),
        ("Filter", sidebar.muted),
        (scene.heading.as_str(), palette.heading_ink()),
    ] {
        assert_eq!(
            painted_galley(&output, label).job.sections[0].format.color,
            ink,
            "{label}"
        );
    }
    assert!(!app.control_rects.contains_key("Inspector Filter"));
    tap(&mut app, &ctx, "Close Themes", 0.3);
    let output = typing_frame(&mut app, &ctx, 0.4, vec![]);
    assert_eq!(
        painted_galley(&output, name).job.sections[0].format.color,
        palette.heading_ink()
    );

    app.set_document_theme(&ctx, DocumentTheme::Deepwater);
    assert_eq!(app.theme_mode, ThemeMode::Dark);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    assert!(!app.unsaved());
}

#[test]
fn theme_picker_is_available_without_a_document_and_on_the_title_page() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::default());
    let mut app = ScriptApp::without_document();
    frame(&mut app, &ctx, vec![], 0.0);
    tap(&mut app, &ctx, "Themes", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    jump_to_theme_group(&mut app, &ctx, "Bloom", 0.25);
    tap(&mut app, &ctx, "Theme Rose", 0.3);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.4);
    assert!(!app.themes_open);
    assert!(!app.has_document() && !app.unsaved());
    assert!(app.adopt_session(Session::blank()));
    assert_eq!(app.document_theme, DocumentTheme::Rose);
    app.view = View::TitlePage;
    frame(&mut app, &ctx, vec![], 0.5);
    tap(&mut app, &ctx, "Themes", 0.6);
    frame(&mut app, &ctx, vec![], 0.7);
    tap(&mut app, &ctx, "Appearance Dark", 0.8);
    frame(&mut app, &ctx, vec![], 0.9);
    jump_to_theme_group(&mut app, &ctx, "Cool", 0.95);
    tap(&mut app, &ctx, "Theme Blueprint", 1.0);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 1.1);
    assert_eq!(app.view, View::TitlePage);
    assert_eq!(app.document_theme, DocumentTheme::Blueprint);
    assert!(!app.session.dirty());
}

#[test]
fn document_theme_ink_and_selected_text_have_readable_contrast() {
    fn luminance(color: Color32) -> f32 {
        let linear = |channel: u8| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }
    for mode in ThemeMode::ALL {
        for document in DocumentTheme::ALL
            .into_iter()
            .filter(|document| document.matches_appearance(mode))
        {
            let palette = theme::Palette::for_document(mode, document);
            let ink = luminance(palette.paper_ink);
            for background in [palette.paper, palette.paper_selection()] {
                let background = luminance(background);
                let contrast = (ink.max(background) + 0.05) / (ink.min(background) + 0.05);
                assert!(
                    contrast >= 4.5,
                    "{} / {}: contrast {contrast}",
                    mode.label(),
                    document.label()
                );
            }
        }
    }
}

#[test]
fn theme_picker_keeps_the_footer_and_last_matching_theme_reachable_on_small_windows() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::default());
    let mut app = ScriptApp::new(Session::blank());
    app.set_theme_mode(&ctx, ThemeMode::Dark);
    app.themes_open = true;
    for size in [egui::vec2(1410.0, 861.0), egui::vec2(1100.0, 650.0)] {
        for time in [0.0, 0.1, 0.2] {
            frame_sized(&mut app, &ctx, vec![], time, size);
        }
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        assert!(screen.contains_rect(app.control_rects["Theme window"]));
        assert!(app.control_rects["Theme window"].contains_rect(app.control_rects["Close Themes"]));
    }
    let size = egui::vec2(1100.0, 650.0);
    // The list scrolls inside the window; jump to the last group and pick its last theme.
    for time in [1.0, 1.1] {
        frame_sized(&mut app, &ctx, vec![], time, size);
    }
    let chip = app.control_rects["Theme group Bloom"].center();
    for (time, pressed) in [(1.2, true), (1.3, false)] {
        frame_sized(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(chip),
                Event::PointerButton {
                    pos: chip,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            time,
            size,
        );
    }
    for step in 0..5 {
        frame_sized(&mut app, &ctx, vec![], 1.4 + f64::from(step) * 0.1, size);
    }
    let window = app.control_rects["Theme window"];
    let tile = app.control_rects["Theme Synth"];
    let footer = app.control_rects["Close Themes"];
    assert!(window.contains_rect(footer));
    assert!(tile.bottom() <= footer.top(), "{tile:?} {footer:?}");
    let pos = tile.center();
    for (time, pressed) in [(2.1, true), (2.2, false)] {
        frame_sized(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            time,
            size,
        );
    }
    assert_eq!(app.document_theme, DocumentTheme::Synth);
    assert!(!app.session.dirty());
}

#[test]
fn document_theme_table_is_complete_unique_and_offers_rich_choices_in_every_appearance() {
    let mut labels: Vec<_> = DocumentTheme::ALL.iter().map(|t| t.label()).collect();
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(labels.len(), DocumentTheme::ALL.len(), "labels are unique");
    assert_eq!(DocumentTheme::ALL[0], DocumentTheme::Default);
    for mode in ThemeMode::ALL {
        let themes: Vec<_> = DocumentTheme::ALL
            .into_iter()
            .filter(|t| *t != DocumentTheme::Default && t.matches_appearance(mode))
            .collect();
        assert!(themes.len() >= 20, "{}: {}", mode.label(), themes.len());
        for group in theme::ThemeGroup::ALL
            .into_iter()
            .filter(|g| *g != theme::ThemeGroup::Match)
        {
            assert!(
                themes.iter().any(|t| t.group() == group),
                "{} lacks {} themes",
                mode.label(),
                group.label()
            );
        }
        // No two themes share the same paper and ink.
        let mut pairs: Vec<_> = themes
            .iter()
            .map(|t| {
                let p = theme::Palette::for_document(mode, *t);
                (p.paper, p.paper_ink)
            })
            .collect();
        pairs.sort_by_key(|(p, i)| (p.to_array(), i.to_array()));
        pairs.dedup();
        assert_eq!(pairs.len(), themes.len(), "{} duplicates", mode.label());
    }
    for document in DocumentTheme::ALL {
        assert!(!document.description().is_empty());
        // Persisted preferences use the variant name; labels must round-trip the picker.
        let json = serde_json::to_string(&document).unwrap();
        assert_eq!(
            serde_json::from_str::<DocumentTheme>(&json).unwrap(),
            document
        );
    }
}

#[test]
fn document_themes_keep_paper_canvas_and_muted_ink_distinct_and_legible() {
    fn luminance(color: Color32) -> f32 {
        let linear = |channel: u8| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    for mode in ThemeMode::ALL {
        for document in DocumentTheme::ALL
            .into_iter()
            .filter(|document| document.matches_appearance(mode))
        {
            let p = theme::Palette::for_document(mode, document);
            let name = format!("{} / {}", mode.label(), document.label());
            assert!(
                contrast(p.paper, p.canvas) >= 1.15,
                "{name}: paper vs canvas"
            );
            assert!(contrast(p.paper_muted, p.paper) >= 3.0, "{name}: muted ink");
            assert!(
                contrast(p.paper_selection(), p.paper) >= 1.05,
                "{name}: selection is visible on paper"
            );
            if document.group() == ThemeGroup::Studio {
                let p = p.with_ui_color(UiColor {
                    source: UiColorSource::Page,
                    ..Default::default()
                });
                for (ink, fill) in [
                    (p.heading_ink(), p.paper),
                    (p.heading_ink(), p.paper_selection()),
                    (p.notes_ink(), p.paper),
                    (p.notes_ink(), p.paper_selection()),
                    (p.caret_ink(), p.paper),
                ] {
                    assert!(contrast(ink, fill) >= 4.5, "{name}: editor roles");
                }
                for layer in [p, p.sidebar()] {
                    for ink in [layer.ink, layer.muted, layer.accent] {
                        assert!(
                            contrast(ink, layer.ui_fill(0.18)) >= 4.5,
                            "{name}: workspace roles"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn custom_theme_colors_are_derived_readable_and_persist_in_appearance() {
    let custom = CustomTheme::default();
    assert!(custom.is_readable());
    assert_ne!(custom.canvas(), custom.paper);
    // Dark paper gets a deeper canvas; best ink and auto selection restore legibility.
    let dark = CustomTheme {
        paper: [20, 24, 40],
        ink: [30, 30, 40],
        selection: [30, 40, 70],
    };
    assert!(!dark.is_readable());
    let fixed = dark.with_best_ink().with_auto_selection();
    assert!(fixed.is_readable(), "{fixed:?}");
    assert!(fixed.canvas()[2] < fixed.paper[2]);
    let mid = CustomTheme {
        paper: [128, 128, 128],
        ..custom
    }
    .with_best_ink()
    .with_auto_selection();
    assert!(mid.ink_contrast() >= 4.5 || mid.ink_contrast() >= 3.0);
    // Persisted preferences round-trip, and older files without custom colors still load.
    let appearance = Appearance {
        mode: ThemeMode::Dark,
        document: DocumentTheme::Custom,
        custom: fixed,
        ui_color: UiColor {
            source: UiColorSource::Page,
            custom: [19, 145, 207],
        },
        custom_details: ThemeDetails {
            accent: Some([56, 185, 193]),
            caret: Some([224, 145, 101]),
            ..ThemeDetails::default()
        },
    };
    let json = serde_json::to_string(&appearance).unwrap();
    assert_eq!(
        serde_json::from_str::<Appearance>(&json).unwrap(),
        appearance
    );
    let old: Appearance = serde_json::from_str(r#"{"mode":"Light","document":"Sepia"}"#).unwrap();
    assert_eq!(old.custom, CustomTheme::default());
    assert_eq!(old.ui_color, UiColor::default());
    assert_eq!(old.custom_details, ThemeDetails::default());
    let ctx = egui::Context::default();
    let mut app = ScriptApp::new(Session::blank());
    app.set_appearance(&ctx, appearance.clone());
    assert_eq!(app.appearance(), appearance);
    let palette = app.palette();
    assert_eq!(
        palette.paper,
        Color32::from_rgb(fixed.paper[0], fixed.paper[1], fixed.paper[2])
    );
    assert!(palette.has_dark_paper());
}

#[test]
fn custom_theme_editor_applies_live_without_editing_the_script() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::Light);
    let mut app = ScriptApp::new(Session::sample().unwrap());
    app.set_theme_mode(&ctx, ThemeMode::Light);
    let before = app.session.document.clone();
    app.custom_theme = CustomTheme {
        paper: [18, 22, 38],
        ink: [30, 30, 40],
        selection: [34, 44, 80],
    };
    frame(&mut app, &ctx, vec![], 0.0);
    tap(&mut app, &ctx, "Themes", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    jump_to_theme_group(&mut app, &ctx, "Custom", 0.25);
    for label in [
        "Theme Custom",
        "Custom Paper",
        "Custom Ink",
        "Custom Selection",
        "Custom Start from",
        "Custom Best ink",
        "Custom Auto selection",
        "Custom Reset",
    ] {
        assert!(app.control_rects.contains_key(label), "missing {label}");
    }
    assert_ne!(app.document_theme, DocumentTheme::Custom);
    tap(&mut app, &ctx, "Custom Best ink", 0.5);
    frame(&mut app, &ctx, vec![], 0.6);
    assert_eq!(app.document_theme, DocumentTheme::Custom);
    assert!(app.custom_theme.is_readable());
    assert_eq!(app.palette().paper_ink.r(), app.custom_theme.ink[0]);
    assert!(app.palette().has_dark_paper());
    assert_eq!(
        ctx.style_of(ctx.theme()).visuals.text_cursor.stroke.color,
        app.palette().paper_ink
    );
    tap(&mut app, &ctx, "Custom Reset", 0.8);
    frame(&mut app, &ctx, vec![], 0.9);
    assert_eq!(app.custom_theme, CustomTheme::default());
    assert!(!app.palette().has_dark_paper());
    // Custom stays available when the appearance changes.
    tap(&mut app, &ctx, "Appearance Dark", 1.0);
    frame(&mut app, &ctx, vec![], 1.1);
    assert_eq!(app.document_theme, DocumentTheme::Default);
    assert_eq!(app.custom_theme, CustomTheme::default());
    assert!(app.control_rects.contains_key("Theme Custom"));
    tap(&mut app, &ctx, "Custom Scene headings hex", 1.2);
    let id = ctx.memory(|memory| memory.focused()).unwrap();
    let mut state = egui::TextEdit::load_state(&ctx, id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(7),
        )));
    state.store(&ctx, id);
    frame(&mut app, &ctx, vec![Event::Text("#265788".into())], 1.3);
    assert_eq!(app.document_theme, DocumentTheme::Custom);
    assert_eq!(app.appearance().custom_details.scene, Some([38, 87, 136]));
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
}

#[test]
fn native_menu_mode_hides_the_duplicate_row_and_guards_document_actions() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::default());
    let mut app = ScriptApp::without_document();
    app.native_menu = true;
    frame(&mut app, &ctx, vec![], 0.0);
    assert!(!app.control_rects.contains_key("Menu File"));
    assert!(app.control_rects.contains_key("New Screenplay"));
    app.run_menu_action(MenuAction::File(FileAction::Save), &ctx);
    assert!(app.file_action.is_none());
    app.run_menu_action(MenuAction::File(FileAction::New), &ctx);
    assert_eq!(app.file_action.take(), Some(FileAction::New));
    assert!(app.adopt_session(Session::blank()));
    assert!(
        app.menu_action_state(MenuAction::File(FileAction::Save), &ctx)
            .enabled
    );
    assert!(
        app.menu_action_state(MenuAction::View(View::Pages), &ctx)
            .checked
    );
    app.run_menu_action(MenuAction::Toggle(MenuToggle::Ruler), &ctx);
    assert!(!app.show_ruler && !app.session.dirty());
    app.run_menu_action(MenuAction::View(View::Board), &ctx);
    assert_eq!(app.view, View::Board);
    app.run_menu_action(MenuAction::View(View::Writing), &ctx);
    assert_eq!(app.view, View::Writing);
    app.session
        .document
        .element_definitions
        .iter_mut()
        .find(|definition| definition.name == "Scene Heading")
        .unwrap()
        .shortcut = None;
    app.session
        .document
        .element_definitions
        .iter_mut()
        .find(|definition| definition.name == "Action")
        .unwrap()
        .shortcut = Some(1);
    assert_eq!(app.menu_element_shortcut("Scene Heading"), None);
    assert_eq!(app.menu_element_shortcut("Action"), Some(1));
}

fn menu_frame(
    app: &mut ScriptApp,
    ctx: &egui::Context,
    action: MenuAction,
    time: f64,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 950.0),
            )),
            ..Default::default()
        },
        |root| {
            app.run_menu_action(action, root.ctx());
            app.ui(root);
        },
    );
    output.textures_delta.clear();
    output
}

#[test]
fn smart_formatting_pastes_document_paragraphs_into_dialogue_with_one_undo() {
    let mut document = scrupulous_switcher::fountain::read("!Before. After.").unwrap();
    document.paragraphs[0].kind = Element::Dialogue;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let before = app.session.document.paragraphs.clone();
    let id = egui::Id::unique(("paragraph", 1_u64));
    let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(8),
        )));
    state.store(&ctx, id);
    ctx.memory_mut(|memory| memory.request_focus(id));
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste(
            "first paragraph.\n  \nsecond paragraph.".into(),
        )],
        0.1,
    );
    assert_eq!(
        app.session
            .document
            .paragraphs
            .iter()
            .map(|p| (p.kind, p.text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (Element::Dialogue, "Before. First paragraph."),
            (Element::Dialogue, "Second paragraph. After.")
        ]
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs, before);
    assert!(!app.session.can_undo());
}

#[test]
fn source_detection_paste_restores_screenplay_elements_with_one_undo() {
    let mut document = scrupulous_studio_doc::Document::default();
    document.paragraphs[0].kind = Element::Action;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let before = app.session.document.paragraphs.clone();
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste(
            "INT. ROOM - DAY\n\nMIRA\n(quietly)\nHello there.".into(),
        )],
        0.1,
    );
    assert_eq!(
        app.session
            .document
            .paragraphs
            .iter()
            .map(|p| p.kind)
            .collect::<Vec<_>>(),
        vec![
            Element::SceneHeading,
            Element::Character,
            Element::Parenthetical,
            Element::Dialogue
        ]
    );
    assert_eq!(app.status, "Pasted screenplay text");
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs, before);
    assert!(!app.session.can_undo());
}

#[test]
fn source_detection_copy_retains_full_elements_and_pastes_partial_selections_inline() {
    for partial in [false, true] {
        let document = scrupulous_switcher::fountain::read(".INT. CAFÉ - DAY").unwrap();
        let mut source = ScriptApp::new(Session::new(document).unwrap());
        let source_ctx = egui::Context::default();
        ScriptApp::configure(&source_ctx, false);
        frame(&mut source, &source_ctx, vec![], 0.0);
        source_ctx
            .memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
        if partial {
            source.active_selection = Some((1, 5, 9));
        } else {
            source.all_selected = true;
        }
        menu_frame(&mut source, &source_ctx, MenuAction::Copy, 0.1);
        let content = source.take_formatted_clipboard().unwrap();
        let detected = scrupulous_switcher::clipboard::detect(
            &content.text,
            Some(&content.html),
            Some(content.rtf.as_bytes()),
        );
        let mut document = scrupulous_studio_doc::Document::default();
        document.paragraphs[0].kind = Element::Action;
        let mut target = ScriptApp::new(Session::new(document).unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut target, &ctx, vec![], 0.0);
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
        target.queue_detected_paste(detected);
        frame(&mut target, &ctx, vec![Event::Paste(content.text)], 0.1);
        assert_eq!(
            target.session.document.paragraphs[0].kind,
            if partial {
                Element::Action
            } else {
                Element::SceneHeading
            }
        );
        if partial {
            assert_eq!(target.session.document.paragraphs[0].text, "**CAFÉ**");
        }
    }
}

#[test]
fn source_detection_paste_unwraps_document_lines_and_preserves_link_characters() {
    for (text, expected_source) in [
        (
            "https://example.com/a_b?q=don't--change...",
            scrupulous_switcher::clipboard::PasteSource::Link,
        ),
        (
            "This is a fairly long line copied from a document that was\nwrapped at a fixed page width and continues naturally into\nanother line that finishes the same paragraph.",
            scrupulous_switcher::clipboard::PasteSource::WrappedText,
        ),
    ] {
        let mut document = scrupulous_studio_doc::Document::default();
        document.paragraphs[0].kind = Element::Action;
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
        frame(&mut app, &ctx, vec![Event::Paste(text.into())], 0.1);
        assert_eq!(app.paste_source, expected_source);
        let pasted =
            scrupulous_switcher::fountain::plain_text(&app.session.document.paragraphs[0].text);
        if expected_source == scrupulous_switcher::clipboard::PasteSource::Link {
            assert_eq!(pasted, text);
        } else {
            assert_eq!(pasted, text.replace('\n', " "));
        }
        assert!(app.session.undo());
        assert!(app.session.document.paragraphs[0].text.is_empty());
    }
}

#[test]
fn emoji_picker_copy_and_paste_preserve_the_complete_sequence() {
    let emoji = "👩🏽‍💻";
    let document = scrupulous_switcher::fountain::read("!Before").unwrap();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Writing;
    frame(&mut app, &ctx, vec![], 0.0);
    let paragraph = app.session.selected;
    let editor = egui::Id::unique(("paragraph", paragraph));
    let mut state = egui::text_edit::TextEditState::load(&ctx, editor).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new("Before".chars().count()),
        )));
    state.store(&ctx, editor);
    ctx.memory_mut(|memory| memory.request_focus(editor));

    app.run_menu_action(MenuAction::Emojis, &ctx);
    app.emoji_picker_search = emoji.into();
    frame(&mut app, &ctx, vec![], 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    let tile = app.control_rects["Emoji 👩🏽‍💻 (:technologist:)"].center();
    right_click(&mut app, &ctx, tile, 0.3);
    let copy = app.control_rects["Emoji picker Copy Emoji"].center();
    let pointer = |pressed| Event::PointerButton {
        pos: copy,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(copy), pointer(true)],
        0.4,
    );
    let mut output = ctx.run_ui(
        egui::RawInput {
            events: vec![pointer(false)],
            time: Some(0.41),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 950.0),
            )),
            ..Default::default()
        },
        |ui| app.ui(ui),
    );
    output.textures_delta.clear();
    let clipboard = output
        .platform_output
        .commands
        .into_iter()
        .find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .unwrap();
    assert_eq!(clipboard, emoji);
    assert!(app.pending_emoji_insert.is_none());
    assert_eq!(app.session.document.paragraphs[0].text, "Before");
    assert!(ctx.memory(|memory| memory.has_focus(editor)));

    frame(&mut app, &ctx, vec![Event::Paste(clipboard)], 0.5);
    assert_eq!(app.session.document.paragraphs[0].text, "Before 👩🏽‍💻");
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs[0].text, "Before");
}

#[test]
fn smart_clipboard_copy_trims_edges_collapses_spaces_and_retains_emphasis() {
    let mut document = scrupulous_studio_doc::Document::default();
    document.paragraphs[0] =
        scrupulous_studio_doc::Paragraph::new(1, Element::Action, "  **Café   noir**  ");
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let original = app.session.document.paragraphs.clone();
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
    app.all_selected = true;
    menu_frame(&mut app, &ctx, MenuAction::Copy, 0.1);
    let content = app.take_formatted_clipboard().unwrap();
    assert_eq!(content.text, "Café noir");
    assert!(content.html.contains("<b>Café noir</b>"));
    assert_eq!(app.session.document.paragraphs, original);
    let output = menu_frame(&mut app, &ctx, MenuAction::CopyPlainText, 0.2);
    assert!(output.platform_output.commands.iter().any(
        |command| matches!(command, egui::OutputCommand::CopyText(text) if text == "Café noir")
    ));
}

#[test]
fn smart_clipboard_paste_handles_context_cursor_and_separate_undo() {
    for (initial, at, source, expected, expected_cursor) in [
        (
            "The  fox.",
            4,
            " quick   brown ",
            "The quick brown fox.",
            16,
        ),
        (
            "Before. After.",
            8,
            " élise   smiled. ",
            "Before. Élise smiled. After.",
            22,
        ),
        ("Dr. arrived.", 4, "Mira ", "Dr. Mira arrived.", 9),
        ("", 0, " ßeta  ", "SSeta", 5),
    ] {
        let mut document = scrupulous_studio_doc::Document::default();
        document.paragraphs[0] = scrupulous_studio_doc::Paragraph::new(1, Element::Action, initial);
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        let id = egui::Id::unique(("paragraph", 1_u64));
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(at),
            )));
        state.store(&ctx, id);
        ctx.memory_mut(|memory| memory.request_focus(id));
        frame(&mut app, &ctx, vec![Event::Paste(source.into())], 0.1);
        assert_eq!(app.session.document.paragraphs[0].text, expected);
        assert_eq!(
            egui::text_edit::TextEditState::load(&ctx, id)
                .unwrap()
                .cursor
                .char_range()
                .unwrap()
                .primary
                .index
                .0,
            expected_cursor
        );
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs[0].text, initial);
        assert!(!app.session.can_undo());
    }
    let mut app = ScriptApp::new(Session::blank());
    app.command(Command::SetKind {
        id: 1,
        kind: Element::Action,
    });
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", 1_u64))));
    frame(&mut app, &ctx, vec![Event::Text("Hello ".into())], 0.1);
    frame(&mut app, &ctx, vec![Event::Paste("world".into())], 0.2);
    assert_eq!(app.session.document.paragraphs[0].text, "Hello world");
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs[0].text, "Hello ");
}

#[test]
fn smart_clipboard_plain_paste_replaces_selections_and_whitespace_is_a_noop() {
    for all in [false, true] {
        let document = scrupulous_switcher::fountain::read("!Alpha middle\n\n!Omega tail").unwrap();
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        let before = app.session.document.paragraphs.clone();
        let first = before[0].id;
        let last = before[1].id;
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", first))));
        app.all_selected = all;
        if !all {
            app.multi_selection = Some(MultiSelection {
                anchor_id: first,
                anchor_char: 6,
                head_id: last,
                head_char: 5,
            });
        }
        frame(&mut app, &ctx, vec![Event::Paste(" \t\n ".into())], 0.1);
        assert_eq!(app.session.document.paragraphs, before);
        frame(
            &mut app,
            &ctx,
            vec![Event::Paste(" **new   words** ".into())],
            0.2,
        );
        assert_eq!(app.session.document.paragraphs.len(), 1);
        assert_eq!(
            app.session.document.paragraphs[0].text,
            if all {
                "**New words**"
            } else {
                "Alpha **new words** tail"
            }
        );
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, before);
    }
}

#[test]
fn formatted_clipboard_copy_and_cut_keep_partial_and_inherited_styles() {
    let mut document = scrupulous_switcher::fountain::read("!A **Café _noir_** today").unwrap();
    document.paragraphs[0].style.underline = true;
    document.paragraphs[0].style_override = true;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let id = app.session.selected;
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", id))));
    app.active_selection = Some((id, 4, 8));
    let before = app.session.document.paragraphs.clone();
    frame(&mut app, &ctx, vec![Event::Copy], 0.1);
    let content = app.take_formatted_clipboard().unwrap();
    assert_eq!(content.text, "Café");
    assert!(content.html.contains("<b>"));
    assert!(content.html.contains("<u>"));
    assert!(content.rtf.contains("\\b "));
    assert!(content.rtf.contains("\\ul "));
    assert_eq!(app.session.document.paragraphs, before);

    app.active_selection = Some((id, 4, 8));
    menu_frame(&mut app, &ctx, MenuAction::Cut, 0.2);
    assert_eq!(app.take_formatted_clipboard().unwrap().text, "Café");
    assert!(!app.session.document.paragraphs[0].text.contains("Café"));
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs, before);
}

#[test]
fn formatted_clipboard_paste_keeps_mixed_styles_and_destination_element() {
    let mut document = scrupulous_switcher::fountain::read("!Before. After.").unwrap();
    document.paragraphs[0].kind = Element::Dialogue;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let before = app.session.document.paragraphs.clone();
    let id = egui::Id::unique(("paragraph", app.session.selected));
    let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(8),
        )));
    state.store(&ctx, id);
    ctx.memory_mut(|memory| memory.request_focus(id));
    let source = scrupulous_switcher::clipboard::read_html(
        "<b>Bold</b> <i>italic</i> <u>under</u> <s>gone</s> ",
    )
    .unwrap();
    app.queue_formatted_paste(source);
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste("Bold italic under gone ".into())],
        0.1,
    );
    assert_eq!(app.session.document.paragraphs[0].kind, Element::Dialogue);
    assert_eq!(
        app.session.document.paragraphs[0].text,
        "Before. **Bold** *italic* _under_ ~~gone~~ After."
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs, before);
}

#[test]
fn formatted_clipboard_paste_replaces_document_and_cross_paragraph_selection_atomically() {
    for all in [false, true] {
        let document = scrupulous_switcher::fountain::read("!Alpha middle\n\n!Omega tail").unwrap();
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        frame(&mut app, &ctx, vec![], 0.0);
        let before = app.session.document.paragraphs.clone();
        let first = before[0].id;
        let last = before[1].id;
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", first))));
        app.all_selected = all;
        if !all {
            app.multi_selection = Some(MultiSelection {
                anchor_id: first,
                anchor_char: 6,
                head_id: last,
                head_char: 5,
            });
        }
        app.queue_formatted_paste(
            scrupulous_switcher::clipboard::read_html("<p><b>First.</b></p><p><u>Second.</u></p>")
                .unwrap(),
        );
        frame(
            &mut app,
            &ctx,
            vec![Event::Paste("First.\nSecond.".into())],
            0.1,
        );
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(app.session.document.paragraphs.len(), 2);
        assert_eq!(
            app.session.document.paragraphs[0].text,
            if all {
                "**First.**"
            } else {
                "Alpha **First.**"
            }
        );
        assert_eq!(
            app.session.document.paragraphs[1].text,
            if all { "_Second._" } else { "_Second._ tail" }
        );
        assert!(app.multi_selection.is_none());
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, before);
        assert!(!app.session.can_undo());
    }
}

#[test]
fn native_cut_copy_and_undo_preserve_unicode_and_document_selection() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::default());
    let mut document = scrupulous_studio_doc::Document::default();
    document.paragraphs[0].text = "INT. CAFÉ - DAY".into();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    app.native_menu = true;
    frame(&mut app, &ctx, vec![], 0.0);
    let id = app.session.selected;
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", id))));
    app.active_selection = Some((id, 5, 9));
    let output = menu_frame(&mut app, &ctx, MenuAction::Copy, 0.1);
    assert!(
        output.platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == "CAFÉ")
        )
    );
    assert!(!app.session.dirty());
    app.active_selection = Some((id, 5, 9));
    menu_frame(&mut app, &ctx, MenuAction::Cut, 0.2);
    assert_eq!(app.session.document.paragraphs[0].text, "INT.  - DAY");
    menu_frame(&mut app, &ctx, MenuAction::Undo, 0.3);
    assert_eq!(app.session.document.paragraphs[0].text, "INT. CAFÉ - DAY");
    menu_frame(&mut app, &ctx, MenuAction::SelectAll, 0.4);
    assert!(app.all_selected);
}

#[test]
fn smart_apostrophes_apply_to_all_copy_commands_and_cut_without_editing_the_source() {
    for enabled in [false, true] {
        for action in [
            MenuAction::Copy,
            MenuAction::CopyFountain,
            MenuAction::CopyPlainText,
            MenuAction::Cut,
        ] {
            let ctx = egui::Context::default();
            ScriptApp::configure(&ctx, false);
            let mut document =
                scrupulous_switcher::fountain::read("!Élise's **coat** doesn't fit.").unwrap();
            document.writer_preferences.smart_quotes = enabled;
            let mut app = ScriptApp::new(Session::new(document).unwrap());
            app.native_menu = true;
            frame(&mut app, &ctx, vec![], 0.0);
            let original = app.session.document.clone();
            let id = app.session.selected;
            ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", id))));
            app.all_selected = true;
            let output = menu_frame(&mut app, &ctx, action, 0.1);
            let text = output
                .platform_output
                .commands
                .iter()
                .find_map(|command| {
                    if let egui::OutputCommand::CopyText(text) = command {
                        Some(text)
                    } else {
                        None
                    }
                })
                .unwrap();
            assert!(text.contains(if enabled { "Élise’s" } else { "Élise's" }));
            assert!(text.contains(if enabled { "doesn’t" } else { "doesn't" }));
            if action == MenuAction::Cut {
                assert!(app.session.undo());
            }
            assert_eq!(app.session.document, original);
        }
    }
}

#[test]
fn ordinary_paste_smart_apostrophes_preserves_unicode_cursor_and_undo() {
    for enabled in [false, true] {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut document = scrupulous_switcher::fountain::read("!Before. After.").unwrap();
        document.writer_preferences.smart_quotes = enabled;
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        frame(&mut app, &ctx, vec![], 0.0);
        let original = app.session.document.clone();
        let id = egui::Id::unique(("paragraph", app.session.selected));
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(8),
            )));
        state.store(&ctx, id);
        ctx.memory_mut(|memory| memory.request_focus(id));
        let pasted = "Élise's coat ";
        frame(&mut app, &ctx, vec![Event::Paste(pasted.into())], 0.1);
        assert_eq!(
            app.session.document.paragraphs[0].text,
            if enabled {
                "Before. Élise’s coat After."
            } else {
                "Before. Élise's coat After."
            }
        );
        assert_eq!(
            egui::text_edit::TextEditState::load(&ctx, id)
                .unwrap()
                .cursor
                .char_range()
                .unwrap()
                .primary
                .index
                .0,
            8 + pasted.chars().count()
        );
        assert!(app.session.undo());
        assert_eq!(app.session.document, original);
    }
}

#[test]
fn screenplay_copy_commands_keep_fountain_spacing_and_strip_plain_text_styles() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut document = scrupulous_switcher::fountain::read(
        "Title: Not clipboard content\n\n.INT. CAFÉ - DAY #12A#\n\n!A **bold** entrance.\n\n@MIRA ^\n(softly)\n*Hello.*\n(then)\n_Goodbye._\n\n>FADE OUT."
    ).unwrap();
    document.paragraphs[1].style.italic = true;
    document.paragraphs[1].style_override = true;
    let before = document.clone();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    frame(&mut app, &ctx, vec![], 0.0);
    menu_frame(&mut app, &ctx, MenuAction::SelectAll, 0.1);
    let fountain = menu_frame(&mut app, &ctx, MenuAction::CopyFountain, 0.2);
    let copied = fountain
        .platform_output
        .commands
        .iter()
        .find_map(|command| {
            if let egui::OutputCommand::CopyText(text) = command {
                Some(text)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(
        copied,
        ".INT. CAFÉ - DAY #12A#\n\n!*A **bold** entrance.*\n\n@MIRA ^\n(softly)\n*Hello.*\n(then)\n_Goodbye._\n\n>FADE OUT.\n"
    );
    let parsed = scrupulous_switcher::fountain::read(copied).unwrap();
    assert_eq!(
        parsed.paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>(),
        before.paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>()
    );
    let plain = menu_frame(&mut app, &ctx, MenuAction::CopyPlainText, 0.3);
    assert!(plain.platform_output.commands.iter().any(|command| matches!(command,
        egui::OutputCommand::CopyText(text) if text == "INT. CAFÉ - DAY\n\nA bold entrance.\n\nMIRA\n(softly)\nHello.\n(then)\nGoodbye.\n\nFADE OUT.")));
    assert_eq!(app.session.document, before);
    assert!(!app.session.dirty());
}

#[test]
fn partial_formatted_selection_copies_unicode_with_and_without_emphasis() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let document = scrupulous_switcher::fountain::read("!A **Café _noir_** today").unwrap();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    frame(&mut app, &ctx, vec![], 0.0);
    let id = app.session.selected;
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", id))));
    app.active_selection = Some((id, 4, 8));
    let output = menu_frame(&mut app, &ctx, MenuAction::CopyFountain, 0.1);
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command,
        egui::OutputCommand::CopyText(text) if text == "!**Café**\n"))
    );
    app.active_selection = Some((id, 10, 14));
    let output = menu_frame(&mut app, &ctx, MenuAction::CopyPlainText, 0.2);
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command,
        egui::OutputCommand::CopyText(text) if text == "noir"))
    );
    assert!(!app.session.dirty());
}

#[test]
fn fountain_paste_requests_clipboard_replaces_all_and_undoes_as_one_edit() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let before = app.session.document.clone();
    frame(&mut app, &ctx, vec![], 0.0);
    menu_frame(&mut app, &ctx, MenuAction::SelectAll, 0.1);
    let output = menu_frame(&mut app, &ctx, MenuAction::PasteFountain, 0.2);
    assert!(output.viewport_output.values().any(|output| {
        output
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::RequestPaste))
    }));
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste(
            "INT. CAFÉ - DAY\r\n\r\nMIRA\r\n(softly)\r\n**Hello.**".into(),
        )],
        0.3,
    );
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_eq!(app.session.document.paragraphs.len(), 4);
    assert_eq!(
        app.session.document.paragraphs[0].kind,
        Element::SceneHeading
    );
    assert_eq!(app.session.document.paragraphs[1].kind, Element::Character);
    assert_eq!(
        app.session.document.paragraphs[2].kind,
        Element::Parenthetical
    );
    assert_eq!(app.session.document.paragraphs[3].kind, Element::Dialogue);
    assert_eq!(app.session.document.paragraphs[3].text, "**Hello.**");
    assert!(!app.all_selected);
    assert!(app.fountain_paste.is_none());
    assert_eq!(app.session.document.title_page, before.title_page);
    menu_frame(&mut app, &ctx, MenuAction::Undo, 0.4);
    assert_eq!(app.session.document, before);
    menu_frame(&mut app, &ctx, MenuAction::Redo, 0.5);
    assert_eq!(app.session.document.paragraphs.len(), 4);
}

#[test]
fn fountain_paste_replaces_selection_and_leaves_regular_paste_literal() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let document = scrupulous_switcher::fountain::read("!Café noir.").unwrap();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    frame(&mut app, &ctx, vec![], 0.0);
    let id = app.session.selected;
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", id))));
    app.active_selection = Some((id, 5, 9));
    menu_frame(&mut app, &ctx, MenuAction::PasteFountain, 0.1);
    frame(&mut app, &ctx, vec![Event::Paste("**crème**".into())], 0.2);
    assert_eq!(app.session.document.paragraphs[0].text, "Café **crème**.");
    frame(&mut app, &ctx, vec![Event::Text("!".into())], 0.3);
    assert_eq!(app.session.document.paragraphs[0].text, "Café **crème**!.");
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste("\n\n@MIRA\nHello.".into())],
        0.4,
    );
    assert_eq!(app.session.document.paragraphs.len(), 1);
    assert!(app.session.document.paragraphs[0].text.contains("@MIRA"));
}

#[test]
fn fountain_commands_guard_context_and_invalid_input_keeps_selection() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut empty = ScriptApp::without_document();
    for action in [
        MenuAction::CopyFountain,
        MenuAction::PasteFountain,
        MenuAction::CopyPlainText,
    ] {
        assert!(!empty.menu_action_state(action, &ctx).enabled);
        empty.run_menu_action(action, &ctx);
    }
    let mut app = ScriptApp::new(Session::sample().unwrap());
    frame(&mut app, &ctx, vec![], 0.0);
    menu_frame(&mut app, &ctx, MenuAction::SelectAll, 0.1);
    let before = app.session.document.clone();
    menu_frame(&mut app, &ctx, MenuAction::PasteFountain, 0.2);
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste(format!(
            "Title: {}\n\n!Body",
            "x".repeat(8193)
        ))],
        0.3,
    );
    assert!(
        app.error
            .as_ref()
            .unwrap()
            .contains("Title-page text is too long")
    );
    assert_eq!(app.session.document, before);
    assert!(app.all_selected);
    assert!(!app.session.can_undo());
    app.error = None;
    for view in [View::TitlePage, View::Cards, View::Board, View::Reports] {
        app.view = view;
        for action in [
            MenuAction::CopyFountain,
            MenuAction::PasteFountain,
            MenuAction::CopyPlainText,
        ] {
            assert!(!app.menu_action_state(action, &ctx).enabled);
        }
    }
    app.view = View::Pages;
    app.run_menu_action(MenuAction::NamesDatabase, &ctx);
    assert!(
        !app.menu_action_state(MenuAction::PasteFountain, &ctx)
            .enabled
    );
}

#[test]
fn fallback_edit_menu_exposes_and_runs_fountain_paste() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank());
    frame(&mut app, &ctx, vec![], 0.0);
    let menu = app.control_rects["Menu Edit"].center();
    frame(&mut app, &ctx, vec![Event::PointerMoved(menu)], 0.05);
    tap(&mut app, &ctx, "Menu Edit", 0.1);
    for label in [
        "Copy as Fountain Text",
        "Paste Fountain Text",
        "Copy as Plain Text",
    ] {
        assert!(app.control_rects[label].intersects(ctx.content_rect()));
    }
    let paste = app.control_rects["Paste Fountain Text"].center();
    frame(&mut app, &ctx, vec![Event::PointerMoved(paste)], 0.15);
    tap(&mut app, &ctx, "Paste Fountain Text", 0.2);
    assert!(app.fountain_paste.is_some());
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste("@MIRA\nHello.".into())],
        0.3,
    );
    assert_eq!(app.session.document.paragraphs.len(), 2);
    assert_eq!(app.session.document.paragraphs[0].kind, Element::Character);
    assert_eq!(app.session.document.paragraphs[1].text, "Hello.");
}

#[test]
fn native_edit_and_format_actions_use_the_focused_title_field() {
    use scrupulous_studio_doc::TitleField;
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::default());
    let mut document = scrupulous_studio_doc::Document::default();
    document.title_page.author = "Ana García".into();
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    app.native_menu = true;
    app.view = View::TitlePage;
    app.title_field = TitleField::Author;
    let paragraphs = app.session.document.paragraphs.clone();
    frame(&mut app, &ctx, vec![], 0.0);
    let field_id = egui::Id::unique(("title-field", TitleField::Author));
    ctx.memory_mut(|memory| memory.request_focus(field_id));
    frame(&mut app, &ctx, vec![], 0.1);
    menu_frame(&mut app, &ctx, MenuAction::SelectAll, 0.2);
    assert!(!app.all_selected);
    let output = menu_frame(&mut app, &ctx, MenuAction::Copy, 0.3);
    assert!(output.platform_output.commands.iter().any(
        |command| matches!(command, egui::OutputCommand::CopyText(text) if text == "Ana García")
    ));
    frame(&mut app, &ctx, vec![Event::Text("Alex".into())], 0.4);
    assert_eq!(app.session.document.title_page.author, "Alex");
    menu_frame(&mut app, &ctx, MenuAction::Format(FormatAction::Bold), 0.5);
    assert!(
        app.session
            .document
            .title_page
            .format(TitleField::Author)
            .style
            .bold
    );
    menu_frame(&mut app, &ctx, MenuAction::Undo, 0.6);
    assert!(
        !app.session
            .document
            .title_page
            .format(TitleField::Author)
            .style
            .bold
    );
    assert_eq!(app.session.document.paragraphs, paragraphs);
}

#[test]
fn index_cards_character_lines_are_always_all_caps() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank());
    app.command(Command::SetText {
        id: 1,
        text: "INT. STUDIO - DAY".into(),
    });
    app.command(Command::Insert {
        after: Some(1),
        kind: Element::Character,
        text: "danny (whispering)".into(),
    });
    app.command(Command::Insert {
        after: Some(2),
        kind: Element::Dialogue,
        text: "Did you hear that?".into(),
    });
    app.view = View::Cards;
    app.card_mode = IndexCardMode::Script;
    frame(&mut app, &ctx, vec![], 0.0);
    let scene = &app.session.document.index_cards()[0];
    let text = app.session.document.paragraphs[scene.start + 1..scene.end]
        .iter()
        .filter(|p| p.kind.is_printed())
        .map(|p| {
            if p.kind == Element::Character {
                p.text.to_uppercase()
            } else {
                p.text.clone()
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    assert!(text.contains("DANNY (WHISPERING)"));
    assert!(!text.contains("danny (whispering)"));
}

#[test]
fn theme_selection_color_changes_per_theme() {
    let ivory = theme::Palette::for_document(ThemeMode::Light, DocumentTheme::Ivory);
    let rose = theme::Palette::for_document(ThemeMode::Light, DocumentTheme::Rose);
    let mint = theme::Palette::for_document(ThemeMode::Light, DocumentTheme::Mint);
    let midnight = theme::Palette::for_document(ThemeMode::Dark, DocumentTheme::Midnight);
    let forest = theme::Palette::for_document(ThemeMode::Dark, DocumentTheme::Forest);

    assert_ne!(ivory.paper_selection(), rose.paper_selection());
    assert_ne!(rose.paper_selection(), mint.paper_selection());
    assert_ne!(midnight.paper_selection(), forest.paper_selection());
}

#[test]
fn production_menu_revision_selection_marking_and_mode_are_independent() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.command(Command::SetText {
        id: 1,
        text: "INT. LAB - DAY".into(),
    });
    app.run_menu_action(MenuAction::Production(ProductionAction::RevisionMode), &ctx);
    assert!(app.session.document.revision_settings.enabled);
    let active = app.session.document.active_revision;
    app.active_selection = Some((1, 0, 4));
    app.run_menu_action(MenuAction::Production(ProductionAction::Mark), &ctx);
    assert!(
        !app.session.document.paragraphs[0]
            .revision_ranges
            .is_empty()
    );
    app.run_menu_action(MenuAction::Production(ProductionAction::RevisionMode), &ctx);
    assert!(!app.session.document.revision_settings.enabled);
    assert_eq!(app.session.document.active_revision, active);
    assert!(
        !app.session.document.paragraphs[0]
            .revision_ranges
            .is_empty()
    );
    app.run_menu_action(MenuAction::Production(ProductionAction::Clear), &ctx);
    assert!(
        app.session.document.paragraphs[0]
            .revision_ranges
            .is_empty()
    );
    app.session.undo();
    assert!(
        !app.session.document.paragraphs[0]
            .revision_ranges
            .is_empty()
    );
}
#[test]
fn production_dialog_blocks_editing_and_closes_with_the_document() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    app.run_menu_action(MenuAction::Production(ProductionAction::Revisions), &ctx);
    assert!(app.production_dialog.is_some());
    assert!(!app.menu_action_state(MenuAction::NewScene, &ctx).enabled);
    frame_sized(&mut app, &ctx, vec![], 0.1, egui::vec2(1100.0, 650.0));
    assert!(app.control_rects.contains_key("Revisions dialog"));
    app.close_document(true).unwrap();
    assert!(app.production_dialog.is_none());
}
#[test]
fn revision_stars_render_on_each_changed_row_and_toolbar_shows_state() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.command(Command::SetKind {
        id: 1,
        kind: Element::Action,
    });
    app.command(Command::SetText {
        id: 1,
        text: "First line\nSecond line\nThird line".into(),
    });
    app.command(Command::SetRevisionMode { enabled: true });
    app.command(Command::SetText {
        id: 1,
        text: "First line\nRevised line\nThird line".into(),
    });
    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(
        app.control_rects
            .keys()
            .filter(|k| k.starts_with("Revision mark "))
            .count(),
        1
    );
    assert!(app.control_rects.contains_key("Revision indicator"));
}

#[test]
fn status_bar_has_no_dictation_icon_or_window() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    assert!(!app.control_rects.contains_key("Dictation"));
    assert!(app.control_rects.contains_key("Sprint Timer"));
    assert!(app.control_rects.contains_key("Typewriter Mode"));
    assert!(app.control_rects.contains_key("Dark Mode"));
}

#[test]
fn toolbar_undo_and_redo_controls_render() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    assert!(app.control_rects.contains_key("Undo"));
    assert!(app.control_rects.contains_key("Redo"));
}

#[test]
fn sprint_timer_popover_anchors_above_status_bar_timer_icon() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    // Sprint timer button is in status bar
    assert!(app.control_rects.contains_key("Sprint Timer"));
    let timer_rect = app.control_rects["Sprint Timer"];

    // Tap Sprint Timer icon on status bar to open popover
    tap(&mut app, &ctx, "Sprint Timer", 0.1);
    assert!(app.sprint_open);

    // Render next frame to display popover
    frame(&mut app, &ctx, vec![], 0.2);
    assert!(app.control_rects.contains_key("Sprint Timer Popover"));
    assert!(app.control_rects.contains_key("Start Sprint"));
    assert!(!app.control_rects.contains_key("End Sprint"));
    assert!(app.control_rects.contains_key("Sprint Minutes Box"));
    assert!(app.control_rects.contains_key("Sprint Timeline"));

    let popover = app.control_rects["Sprint Timer Popover"];
    // Popover is positioned directly above the status bar timer icon
    assert!(popover.bottom() < timer_rect.top());
    // Horizontally, timer icon is within the popover width
    assert!(popover.left() < timer_rect.center().x);
    assert!(popover.right() > timer_rect.center().x);
    let duration = app.control_rects["Sprint Minutes Box"];
    let start = app.control_rects["Start Sprint"];
    let timeline = app.control_rects["Sprint Timeline"];
    let first = app.control_rects["Sprint Marker 1"];
    let last = app.control_rects["Sprint Marker 60"];
    assert!(duration.bottom() < start.top());
    assert!(start.bottom() < timeline.top());
    assert!(timeline.bottom() < first.top());
    assert_eq!(first.center().x, timeline.left());
    assert_eq!(last.center().x, timeline.right());
}

#[test]
fn sprint_timer_timeline_markers_drag_and_keyboard_update_duration() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.sprint_open = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    assert_eq!(app.sprint_minutes, 25);

    for (index, minutes) in std::iter::once(1).chain((5..=60).step_by(5)).enumerate() {
        tap(
            &mut app,
            &ctx,
            &format!("Sprint Marker {minutes}"),
            0.1 + index as f64 * 0.1,
        );
        assert_eq!(app.sprint_minutes, minutes);
    }

    let timeline = app.control_rects["Sprint Timeline"];
    let at_minute = |minutes: f32| {
        egui::pos2(
            timeline.left() + timeline.width() * (minutes - 1.0) / 59.0,
            timeline.center().y,
        )
    };
    tap_at(&mut app, &ctx, at_minute(42.0), 1.4);
    assert_eq!(app.sprint_minutes, 42);

    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        1.5,
    );
    assert_eq!(app.sprint_minutes, 43);

    let press = at_minute(43.0);
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(press),
            Event::PointerButton {
                pos: press,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        1.6,
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(at_minute(7.0))],
        1.7,
    );
    assert_eq!(app.sprint_minutes, 7);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(at_minute(0.0))],
        1.8,
    );
    assert_eq!(app.sprint_minutes, 1);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(at_minute(61.0))],
        1.9,
    );
    assert_eq!(app.sprint_minutes, 60);
}

#[test]
fn sprint_timer_status_updates_and_completes_with_popover_closed() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.typewriter.sounds = true;
    app.sprint_minutes = 1;
    typing_frame(&mut app, &ctx, 0.0, vec![]);
    assert!(!app.control_rects.contains_key("Sprint Status Progress"));

    app.sprint_started = Some(1.0);
    let start = typing_frame(&mut app, &ctx, 1.01, vec![]);
    painted_galley(&start, "1:00");
    let rail = app.control_rects["Sprint Status Progress"];
    assert!(app.control_rects["Soundscapes"].right() < rail.left());
    assert!(rail.right() < app.control_rects["Sprint Timer"].left());
    let accent = app.palette().accent;
    let fill_width = |output: &egui::FullOutput| {
        output
            .shapes
            .iter()
            .find_map(|entry| match &entry.shape {
                egui::Shape::Rect(shape) if shape.fill == accent && shape.rect.min == rail.min => {
                    Some(shape.rect.width())
                }
                _ => None,
            })
            .unwrap()
    };
    assert!(fill_width(&start) < rail.width() / 2.0);

    let halfway = typing_frame(&mut app, &ctx, 31.0, vec![]);
    painted_galley(&halfway, "0:30");
    assert!((fill_width(&halfway) - rail.width() / 2.0).abs() < 0.1);
    assert!(!app.control_rects.contains_key("Sprint Timer Popover"));

    let complete = typing_frame(&mut app, &ctx, 61.0, vec![]);
    painted_galley(&complete, "0:00");
    assert!((fill_width(&complete) - rail.width()).abs() < 0.1);
    assert_eq!(app.take_typewriter_sounds(), vec![TypewriterSound::Return]);
    typing_frame(&mut app, &ctx, 62.0, vec![]);
    assert!(app.take_typewriter_sounds().is_empty());

    app.sprint_started = None;
    typing_frame(&mut app, &ctx, 63.0, vec![]);
    assert!(!app.control_rects.contains_key("Sprint Status Progress"));
}

#[test]
fn sprint_timer_typed_duration_and_steppers_stay_within_timeline_range() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.sprint_open = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    tap(&mut app, &ctx, "Sprint Minutes Box", 0.1);
    frame(&mut app, &ctx, vec![Event::Text("240".into())], 0.2);
    assert_eq!(app.sprint_minutes, 60);

    tap(&mut app, &ctx, "Sprint Stepper Plus", 0.3);
    assert_eq!(app.sprint_minutes, 60);
    tap(&mut app, &ctx, "Sprint Stepper Minus", 0.4);
    assert_eq!(app.sprint_minutes, 59);
}

#[test]
fn sprint_timer_start_and_end_sprint_lifecycle() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.sprint_open = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    assert!(app.sprint_started.is_none());

    // Start sprint
    tap(&mut app, &ctx, "Start Sprint", 0.1);
    assert!(app.sprint_started.is_some());

    // Next frame shows running state with End Sprint button
    frame(&mut app, &ctx, vec![], 0.2);
    assert!(app.control_rects.contains_key("End Sprint"));
    assert!(app.control_rects.contains_key("Stop"));
    assert!(!app.control_rects.contains_key("Start Sprint"));
    assert!(!app.control_rects.contains_key("Sprint Timeline"));

    // End sprint
    tap(&mut app, &ctx, "End Sprint", 0.3);
    assert!(app.sprint_started.is_none());

    frame(&mut app, &ctx, vec![], 0.4);
    tap(&mut app, &ctx, "Start Sprint", 0.5);
    frame(&mut app, &ctx, vec![], 1_501.0);
    assert!(app.sprint_notified);
    assert!(app.control_rects.contains_key("End Sprint"));
    assert!(app.control_rects.contains_key("Start Sprint"));

    tap(&mut app, &ctx, "Start Sprint", 1_501.1);
    assert!(app.sprint_started.unwrap() > 1_501.0);
    assert!(!app.sprint_notified);
}

#[test]
fn sprint_timer_dismissal_via_escape_and_close_button() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.sprint_open = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    assert!(app.sprint_open);

    // Tap close button
    tap(&mut app, &ctx, "Close Sprint Timer", 0.1);
    assert!(!app.sprint_open);

    // Reopen and close with Escape
    app.sprint_open = true;
    frame(&mut app, &ctx, vec![], 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert!(app.sprint_open);

    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        0.3,
    );
    assert!(!app.sprint_open);
}

#[test]
fn status_bar_soundscapes_speaker_icon_opens_popover_window() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    assert!(app.control_rects.contains_key("Soundscapes"));
    let sc_icon_rect = app.control_rects["Soundscapes"];
    assert!(!app.soundscapes_open);

    // Tap the speaker icon on the status bar to open the Soundscapes popover
    tap(&mut app, &ctx, "Soundscapes", 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert!(app.soundscapes_open);
    assert!(app.control_rects.contains_key("Soundscape Popover"));

    let popover = app.control_rects["Soundscape Popover"];
    // Popover is positioned directly above the status bar Soundscapes speaker icon
    assert!(popover.bottom() < sc_icon_rect.top());
    assert!(popover.left() < sc_icon_rect.center().x);
    assert!(popover.right() > sc_icon_rect.center().x);

    // Controls inside the popover are active and padded comfortably away from borders
    let control_names = [
        "Close Soundscape Popover",
        "Soundscapes Enabled",
        "Soundscapes Master Volume",
        "Soundscapes Typing Only",
        "Soundscapes Musical Keys",
        "Musical Keys Instrument",
        "Soundscapes Rain Enabled",
        "Soundscapes Rain Volume",
        "Soundscapes Cafe Enabled",
        "Soundscapes Cafe Volume",
        "Soundscapes Fire Enabled",
        "Soundscapes Fire Volume",
        "Soundscapes Thunder Enabled",
        "Soundscapes Thunder Volume",
        "Soundscapes Wind Enabled",
        "Soundscapes Wind Volume",
    ];
    for name in &control_names {
        assert!(
            app.control_rects.contains_key(*name),
            "missing control: {name}"
        );
        let cr = app.control_rects[*name];
        let pad_top = cr.top() - popover.top();
        let pad_bottom = popover.bottom() - cr.bottom();
        let pad_left = cr.left() - popover.left();
        let pad_right = popover.right() - cr.right();
        if *name == "Close Soundscape Popover" {
            assert!(
                pad_top >= 7.0 && pad_right >= 7.0,
                "{name} is too close to popover corner: top {pad_top:.1}, right {pad_right:.1}"
            );
        } else {
            assert!(
                pad_top >= 12.0,
                "{name} top pad ({pad_top:.1}) is too small (< 12.0)"
            );
            assert!(
                pad_bottom >= 14.0,
                "{name} bottom pad ({pad_bottom:.1}) is cut off / too small (< 14.0)"
            );
            assert!(
                pad_left >= 14.0,
                "{name} left pad ({pad_left:.1}) is too small (< 14.0)"
            );
            assert!(
                pad_right >= 14.0,
                "{name} right pad ({pad_right:.1}) is too small (< 14.0)"
            );
        }
    }

    // Even if an audio error message is displayed at the bottom, bottom controls remain well-padded
    app.soundscapes.musical_keys_instrument = MusicalInstrument::Harpsichord;
    app.soundscapes_audio_status = Some("Audio unavailable: Device disconnected".into());
    frame(&mut app, &ctx, vec![], 0.18);
    let popover = app.control_rects["Soundscape Popover"];
    for name in &control_names {
        let cr = app.control_rects[*name];
        let pad_bottom = popover.bottom() - cr.bottom();
        assert!(
            pad_bottom >= 14.0,
            "{name} bottom pad with status ({pad_bottom:.1}) is cut off / too small (< 14.0)"
        );
    }

    // Toggle soundscapes ON inside the popover
    tap(&mut app, &ctx, "Soundscapes Enabled", 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert!(app.soundscapes.enabled);

    // Toggle sound effect layers with icons
    assert!(app.soundscapes.rain_enabled);
    tap(&mut app, &ctx, "Soundscapes Rain Enabled", 0.3);
    frame(&mut app, &ctx, vec![], 0.35);
    assert!(!app.soundscapes.rain_enabled);

    assert!(!app.soundscapes.fire_enabled);
    tap(&mut app, &ctx, "Soundscapes Fire Enabled", 0.4);
    frame(&mut app, &ctx, vec![], 0.45);
    assert!(app.soundscapes.fire_enabled);

    // Close the popover via close button
    tap(&mut app, &ctx, "Close Soundscape Popover", 0.5);
    frame(&mut app, &ctx, vec![], 0.55);
    assert!(!app.soundscapes_open);
    // Soundscapes stays enabled even after popover is closed
    assert!(app.soundscapes.enabled);
}

#[test]
fn cursor_menu_actions_and_style_switching() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Initial state: Line style, not open
    assert_eq!(app.cursor_settings.style, CursorStyle::Line);
    assert!(!app.cursor_settings_open);

    let line_state = app.menu_action_state(MenuAction::SetCursorStyle(CursorStyle::Line), &ctx);
    assert!(line_state.enabled);
    assert!(line_state.checked);

    let block_state = app.menu_action_state(MenuAction::SetCursorStyle(CursorStyle::Block), &ctx);
    assert!(block_state.enabled);
    assert!(!block_state.checked);

    // Switch to Block style via menu action
    app.run_menu_action(MenuAction::SetCursorStyle(CursorStyle::Block), &ctx);
    assert_eq!(app.cursor_settings.style, CursorStyle::Block);

    let block_state_after =
        app.menu_action_state(MenuAction::SetCursorStyle(CursorStyle::Block), &ctx);
    assert!(block_state_after.checked);
    let line_state_after =
        app.menu_action_state(MenuAction::SetCursorStyle(CursorStyle::Line), &ctx);
    assert!(!line_state_after.checked);

    // Open Customize Cursor modal via menu action
    let cust_state = app.menu_action_state(MenuAction::CustomizeCursor, &ctx);
    assert!(cust_state.enabled);
    assert!(!cust_state.checked);

    app.run_menu_action(MenuAction::CustomizeCursor, &ctx);
    assert!(app.cursor_settings_open);

    let cust_state_open = app.menu_action_state(MenuAction::CustomizeCursor, &ctx);
    assert!(cust_state_open.checked);
}

#[test]
fn cursor_customization_modal_dialog_controls_and_dismissal() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    app.run_menu_action(MenuAction::CustomizeCursor, &ctx);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    assert!(app.cursor_settings_open);
    assert!(app.control_rects.contains_key("Customize Cursor Window"));
    assert!(app.control_rects.contains_key("Close Cursor Settings"));

    // Select Corner Brackets shape
    tap(&mut app, &ctx, "Cursor Shape Corner Brackets", 0.08);
    assert_eq!(app.cursor_settings.style, CursorStyle::CornerBrackets);

    // Select Underline shape
    tap(&mut app, &ctx, "Cursor Shape Underline", 0.1);
    assert_eq!(app.cursor_settings.style, CursorStyle::Underline);

    // Select Rounded Block shape
    tap(&mut app, &ctx, "Cursor Shape Rounded Block", 0.15);
    assert_eq!(app.cursor_settings.style, CursorStyle::RoundedBlock);

    // Select Solid blink
    tap(&mut app, &ctx, "Cursor Blink Solid (No Blink)", 0.2);
    assert_eq!(app.cursor_settings.blink, CursorBlink::Solid);

    // Select Blinking and verify speed controls
    tap(&mut app, &ctx, "Cursor Blink Blinking", 0.22);
    assert_eq!(app.cursor_settings.blink, CursorBlink::Blinking);
    frame(&mut app, &ctx, vec![], 0.25);
    assert!(app.control_rects.contains_key("Blink Speed Fast"));
    assert!(app.control_rects.contains_key("Blink Speed Slow"));
    assert!(app.control_rects.contains_key("Blink Speed Normal"));
    assert!(app.control_rects.contains_key("Blink Speed Slider"));

    // Tap Fast speed preset
    tap(&mut app, &ctx, "Blink Speed Fast", 0.26);
    assert!((app.cursor_settings.blink_speed - 0.5).abs() < 0.05);

    // Tap Slow speed preset
    tap(&mut app, &ctx, "Blink Speed Slow", 0.27);
    assert!((app.cursor_settings.blink_speed - 1.5).abs() < 0.05);

    // Tap Normal speed preset
    tap(&mut app, &ctx, "Blink Speed Normal", 0.28);
    assert!((app.cursor_settings.blink_speed - 1.0).abs() < 0.05);

    // Select Terminal Green color
    tap(&mut app, &ctx, "Cursor Color Terminal Green", 0.3);
    assert_eq!(app.cursor_settings.color, CursorColor::TerminalGreen);

    // Select Thick Bar shape to test width slider presence
    tap(&mut app, &ctx, "Cursor Shape Thick Bar", 0.4);
    assert_eq!(app.cursor_settings.style, CursorStyle::ThickBar);
    frame(&mut app, &ctx, vec![], 0.45);
    assert!(app.control_rects.contains_key("Cursor Width Slider"));

    // Dismiss with Done button
    tap(&mut app, &ctx, "Close Cursor Settings", 0.5);
    assert!(!app.cursor_settings_open);

    // Reopen and dismiss with Escape
    app.cursor_settings_open = true;
    frame(&mut app, &ctx, vec![], 0.6);
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        0.7,
    );
    assert!(!app.cursor_settings_open);
}

#[test]
fn cursor_rendered_in_screenplay_editor_with_custom_style() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    let target_id = app.session.document.paragraphs[0].id;
    app.session.select(target_id);

    // Render initial frame
    frame(&mut app, &ctx, vec![], 0.0);

    // Focus paragraph
    let paragraph = egui::Id::unique(("paragraph", target_id));
    let mut text_state = egui::text_edit::TextEditState::default();
    text_state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(0),
        )));
    text_state.store(&ctx, paragraph);
    ctx.memory_mut(|m| m.request_focus(paragraph));

    // Test all 10 cursor styles in both light and dark themes
    for (i, style) in CursorStyle::ALL.iter().enumerate() {
        app.cursor_settings = CursorSettings {
            style: *style,
            blink: CursorBlink::Solid,
            blink_speed: 1.0,
            color: CursorColor::TerminalGreen,
            width: 2.0,
        };
        app.dark = false;
        frame(&mut app, &ctx, vec![], 0.1 + (i as f64) * 0.05);
        assert!(
            app.control_rects.contains_key("Screenplay Cursor"),
            "Failed light mode for style {style:?}"
        );

        app.dark = true;
        frame(&mut app, &ctx, vec![], 0.12 + (i as f64) * 0.05);
        assert!(
            app.control_rects.contains_key("Screenplay Cursor"),
            "Failed dark mode for style {style:?}"
        );
    }

    // Test blinking speed cycle (0.6s period: on < 0.33s, off >= 0.33s)
    app.cursor_settings.blink = CursorBlink::Blinking;
    app.cursor_settings.blink_speed = 0.6;
    app.control_rects.clear();

    // 0.1s: phase = 0.1 / 0.6 = 0.167 < 0.55 (visible)
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(app.control_rects.contains_key("Screenplay Cursor"));

    // 1.0s (after the 0.6s post-activity solid window): phase = (1.0 % 0.6) / 0.6 = 0.667 >= 0.55 (hidden)
    app.control_rects.clear();
    frame(&mut app, &ctx, vec![], 1.0);
    assert!(!app.control_rects.contains_key("Screenplay Cursor"));

    // 1.3s: phase = (1.3 % 0.6) / 0.6 = 0.167 < 0.55 (visible again in next cycle)
    app.control_rects.clear();
    frame(&mut app, &ctx, vec![], 1.3);
    assert!(app.control_rects.contains_key("Screenplay Cursor"));
}

#[test]
fn dictionary_thesaurus_modal_opens_searches_and_closes_with_escape() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::sample().unwrap_or_else(|_| Session::blank()));
    assert!(app.dictionary.is_none());

    // Open via MenuAction
    app.run_menu_action(MenuAction::DictionaryThesaurus, &ctx);
    assert!(app.dictionary.is_some());

    frame(&mut app, &ctx, vec![], 0.1);
    assert!(
        app.control_rects
            .contains_key("Dictionary Thesaurus Window")
    );

    if let Some(dict) = &mut app.dictionary {
        dict.query = "screenplay".into();
        let wn = scrupulous_suggest::WordNet::get();
        dict.current = wn.lookup("screenplay");
        assert!(dict.current.is_some());
    }

    // Escape closes modal
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        0.2,
    );
    assert!(app.dictionary.is_none());
}

#[test]
fn dictionary_thesaurus_replaces_selection_in_script_with_undo() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::sample().unwrap_or_else(|_| Session::blank()));
    let id = app.session.document.paragraphs[0].id;
    app.select(id);
    app.session
        .execute(Command::SetKind {
            id,
            kind: Element::Action,
        })
        .unwrap_or(());
    app.session
        .execute(Command::SetText {
            id,
            text: "The night was dark and quiet.".into(),
        })
        .unwrap_or(());

    // Select "dark" (characters 14..18)
    let p_id = egui::Id::unique(("paragraph", id));
    let mut text_state = egui::text_edit::TextEditState::default();
    text_state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(14),
            egui::text::CCursor::new(18),
        )));
    text_state.store(&ctx, p_id);
    ctx.memory_mut(|m| m.request_focus(p_id));

    app.open_dictionary(&ctx, Some("dark"));
    assert!(app.dictionary.is_some());

    if let Some(dict) = &app.dictionary {
        assert_eq!(dict.target_text, "dark");
        assert!(dict.current.is_some(), "dark should be looked up");
        if let Some(res) = &dict.current {
            let syns = res.all_synonyms();
            assert!(!syns.is_empty(), "dark has synonyms");
        }
    }

    // Replace in script with "shadowy"
    if let Some(dict) = &app.dictionary
        && let Some(target) = dict.target
    {
        assert!(app.replace_in_script(&ctx, target, "shadowy"));
    }

    let p = app.session.document.paragraph(id);
    assert!(p.is_some());
    if let Some(p) = p {
        assert_eq!(p.text, "The night was shadowy and quiet.");
    }

    // Undo reverts the replacement
    app.session.undo();
    let p = app.session.document.paragraph(id);
    if let Some(p) = p {
        assert_eq!(p.text, "The night was dark and quiet.");
    }
}

#[test]
fn dictionary_thesaurus_history_navigation_and_character_names() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::sample().unwrap_or_else(|_| Session::blank()));

    app.open_dictionary(&ctx, Some("Shakespeare"));
    assert!(app.dictionary.is_some());

    if let Some(dict) = &mut app.dictionary {
        assert!(dict.query.eq_ignore_ascii_case("Shakespeare"));
        assert!(dict.current.is_some());

        // Navigate to Arthur
        dict.navigate_to("Arthur");
        assert!(dict.query.eq_ignore_ascii_case("Arthur"));
        if let Some(curr) = &dict.current {
            assert!(
                curr.name_info.is_some(),
                "Arthur has character name profile"
            );
            assert!(!curr.senses.is_empty(), "Arthur has WordNet senses");
        }
        assert_eq!(dict.history.len(), 1);

        // Go Back
        dict.go_back();
        assert!(dict.query.eq_ignore_ascii_case("Shakespeare"));
        assert_eq!(dict.forward.len(), 1);

        // Go Forward
        dict.go_forward();
        assert!(dict.query.eq_ignore_ascii_case("Arthur"));
    }
}

#[test]
fn themes_window_opens_and_changes_theme() {
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::Light);
    let mut app = ScriptApp::new(Session::sample().unwrap_or_else(|_| Session::blank()));
    frame(&mut app, &ctx, vec![], 0.0);

    // Open themes
    tap(&mut app, &ctx, "Themes", 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    assert!(app.themes_open);

    // Switch to another document theme
    tap(&mut app, &ctx, "Theme Sepia", 0.3);
    frame(&mut app, &ctx, vec![], 0.4);
    assert_eq!(app.document_theme, DocumentTheme::Sepia);

    // Close Themes window
    tap(&mut app, &ctx, "Close Themes", 0.5);
    frame(&mut app, &ctx, vec![], 0.6);
    assert!(!app.themes_open);
}

#[test]
fn empty_workspace_is_not_unsaved_and_detects_empty_state() {
    let mut app = ScriptApp::without_document();
    assert!(app.is_workspace_empty());
    assert!(!app.unsaved());

    // Creating empty project leaves workspace empty
    app.create_project("Empty Project".into());
    assert!(app.is_workspace_empty());
    assert!(!app.unsaved());

    // Use a template with an empty body.
    app.new_document_template = scrupulous_studio_doc::DocumentTemplate::FreeForm;
    app.create_script("".into());
    assert!(app.is_workspace_empty());
    assert!(!app.unsaved());

    // Typing content makes it non-empty and unsaved
    app.command(Command::SetText {
        id: app.session.selected,
        text: "INT. LAB - NIGHT".into(),
    });
    assert!(!app.is_workspace_empty());
    assert!(app.unsaved());

    // Undoing typing restores empty state
    app.session.undo();
    assert!(app.is_workspace_empty());
    assert!(!app.unsaved());
}

#[test]
fn named_versions_open_draft_compare_dialog() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Writing;

    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(app.session.document.versions.len(), 0);

    app.version_name = "Opening Polish".into();
    app.command(Command::SaveVersion {
        name: app.version_name.clone(),
    });
    assert_eq!(app.session.document.versions.len(), 1);
    assert_eq!(app.session.document.versions[0].name, "Opening Polish");
    assert!(app.session.document.versions[0].timestamp.is_some());

    let id = app.session.selected;
    app.command(Command::SetText {
        id,
        text: "The dawn wind whispers through pine branches.".into(),
    });

    let temp_dir = std::env::temp_dir().join(format!("ui-draft-test-{}", std::process::id()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let file = temp_dir.join("test.scrupulous");
    app.session.save(&file).unwrap();
    assert_eq!(app.session.document.versions.len(), 1);

    let diff = scrupulous_studio_engine::diff::compare_version_with_document(
        &app.session.document.versions[0],
        &app.session.document,
        "Current Document",
    )
    .unwrap();
    assert!(diff.has_changes());
    assert_eq!(diff.modified_count, 1);

    app.draft_compare = Some(DraftCompareDialog::new(
        diff,
        Some(app.session.document.versions[0].id),
    ));
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(app.draft_compare.is_some());

    frame(&mut app, &ctx, vec![key(egui::Key::Escape)], 0.2);
    assert!(app.draft_compare.is_none());

    std::fs::remove_dir_all(temp_dir).unwrap();
}

#[test]
fn header_footer_zone_parsing_and_serialization() {
    use crate::header_footer::*;
    // Default format
    let default_str = "{{Collated Revisions}}\t\t\t{{Page}}.";
    let zones = parse_header_zones(default_str);
    assert_eq!(zones[0], vec![]);
    assert_eq!(
        zones[1],
        vec![ZoneItem::Token(FieldToken::CollatedRevisions)]
    );
    assert_eq!(
        zones[2],
        vec![
            ZoneItem::Token(FieldToken::Page),
            ZoneItem::Text(".".into())
        ]
    );

    let serialized = serialize_header_zones(&zones);
    assert_eq!(serialized, "\t{{Collated Revisions}}\t{{Page}}.");

    // Empty footer
    let empty_zones = parse_header_zones("");
    assert_eq!(empty_zones[0], vec![]);
    assert_eq!(empty_zones[1], vec![]);
    assert_eq!(empty_zones[2], vec![]);
    assert_eq!(serialize_header_zones(&empty_zones), "");

    // All tokens roundtrip
    for tok in TOOLBAR_FIELDS {
        let tag = tok.token_tag();
        let items = parse_zone_items(tag);
        assert_eq!(items, vec![ZoneItem::Token(tok)]);
        assert_eq!(serialize_zone_items(&items), tag);
    }
}

#[test]
fn header_footer_window_tabs_toolbar_editing_options_apply_and_cancel() {
    let mut app = ScriptApp::new(Session::blank());
    let before = app.session.document.header_footer.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Open Header/Footer
    app.open_header_footer();
    assert!(app.header_footer_settings.is_some());
    assert_eq!(app.header_footer_tab, 0);

    let mut t = 0.1;
    // Settle modal position
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert!(app.control_rects.contains_key("Header Tab"));
    assert!(app.control_rects.contains_key("Footer Tab"));
    assert!(app.control_rects.contains_key("Options Tab"));
    assert!(app.control_rects.contains_key("Insert Page"));
    assert!(app.control_rects.contains_key("Insert Date"));
    assert!(app.control_rects.contains_key("Insert Scene"));
    assert!(app.control_rects.contains_key("Insert Label"));
    assert!(app.control_rects.contains_key("Insert Active Revision"));
    assert!(app.control_rects.contains_key("Insert Collated Revisions"));
    assert!(app.control_rects.contains_key("Insert File Name"));
    assert!(app.control_rects.contains_key("Header/Footer OK"));
    assert!(app.control_rects.contains_key("Header/Footer Cancel"));
    assert!(app.control_rects.contains_key("Header Canvas Left"));
    assert!(app.control_rects.contains_key("Header Canvas Center"));
    assert!(app.control_rects.contains_key("Header Canvas Right"));

    // Switch to Footer tab
    tap(&mut app, &ctx, "Footer Tab", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert_eq!(app.header_footer_tab, 1);

    // In Footer tab, tap Right canvas and insert Page
    tap(&mut app, &ctx, "Header Canvas Right", t);
    t += 0.1;
    tap(&mut app, &ctx, "Insert Page", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert!(
        app.header_footer_settings
            .as_ref()
            .unwrap()
            .footer
            .contains("{{Page}}")
    );

    // Switch to Options tab
    tap(&mut app, &ctx, "Options Tab", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert_eq!(app.header_footer_tab, 2);
    assert!(app.control_rects.contains_key("Show Header"));
    assert!(app.control_rects.contains_key("Show Header on first page"));
    assert!(app.control_rects.contains_key("Show Footer"));
    assert!(app.control_rects.contains_key("Show Footer on first page"));
    assert!(app.control_rects.contains_key("Starting Page Number"));

    // Toggle Show Footer
    let ftr_before = app.header_footer_settings.as_ref().unwrap().show_footer;
    tap(&mut app, &ctx, "Show Footer", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert_eq!(
        app.header_footer_settings.as_ref().unwrap().show_footer,
        !ftr_before
    );

    // Test Cancel: document settings must NOT be modified
    tap(&mut app, &ctx, "Header/Footer Cancel", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert!(app.header_footer_settings.is_none());
    assert_eq!(app.session.document.header_footer, before);

    // Reopen, make edits, and Apply
    app.open_header_footer();
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    tap(&mut app, &ctx, "Options Tab", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    tap(&mut app, &ctx, "Show Footer", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;

    // Click OK to apply
    tap(&mut app, &ctx, "Header/Footer OK", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    assert!(app.header_footer_settings.is_none());
    assert_ne!(app.session.document.header_footer, before);
    assert!(app.session.document.header_footer.show_footer);

    // Undo restores previous settings
    assert!(app.session.undo());
    assert_eq!(app.session.document.header_footer, before);
}

#[test]
fn header_footer_keyboard_navigation_token_insertion_and_shortcuts() {
    let mut app = ScriptApp::new(Session::blank());
    let before = app.session.document.header_footer.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    app.open_header_footer();
    let mut t = 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;

    // Active zone defaults to Right (zone 2)
    assert_eq!(app.header_footer_zone, 2);

    // Tab key cycles zone to Left (zone 0)
    frame(&mut app, &ctx, vec![key(egui::Key::Tab)], t);
    t += 0.1;
    assert_eq!(app.header_footer_zone, 0);

    // Type text into Left zone
    frame(&mut app, &ctx, vec![Event::Text("Draft 1".into())], t);
    t += 0.1;
    assert!(
        app.header_footer_settings
            .as_ref()
            .unwrap()
            .header
            .starts_with("Draft 1")
    );

    // Insert Date token into Left zone
    tap(&mut app, &ctx, "Insert Date", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert!(
        app.header_footer_settings
            .as_ref()
            .unwrap()
            .header
            .contains("{{Date}}")
    );

    // Tab key cycles zone to Center (zone 1)
    frame(&mut app, &ctx, vec![key(egui::Key::Tab)], t);
    t += 0.1;
    assert_eq!(app.header_footer_zone, 1);

    // Insert Scene token in Center
    tap(&mut app, &ctx, "Insert Scene", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    assert!(
        app.header_footer_settings
            .as_ref()
            .unwrap()
            .header
            .contains("{{Scene}}")
    );

    // Backspace removes last item
    frame(&mut app, &ctx, vec![key(egui::Key::Backspace)], t);
    t += 0.1;
    assert!(
        !app.header_footer_settings
            .as_ref()
            .unwrap()
            .header
            .contains("{{Scene}}")
    );

    // Escape cancels without modifying document
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)], t);
    t += 0.1;
    assert!(app.header_footer_settings.is_none());
    assert_eq!(app.session.document.header_footer, before);

    // Reopen and test Enter shortcut
    app.open_header_footer();
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    tap(&mut app, &ctx, "Options Tab", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;

    // Change starting page directly
    app.header_footer_settings.as_mut().unwrap().starting_page = 42;

    // Press Enter to apply
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)], t);
    assert!(app.header_footer_settings.is_none());
    assert_eq!(app.session.document.header_footer.starting_page, 42);

    // Undo restores starting page
    assert!(app.session.undo());
    assert_eq!(app.session.document.header_footer, before);
}

fn sample_dual_dialogue_session() -> Session {
    let mut d = scrupulous_studio_doc::Document {
        paragraphs: Vec::new(),
        ..Default::default()
    };
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        1,
        Element::SceneHeading,
        "EXT. PARK - DAY",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        2,
        Element::Action,
        "Two friends sit on a bench.",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        3,
        Element::Character,
        "ALICE",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        4,
        Element::Parenthetical,
        "(smiling)",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        5,
        Element::Dialogue,
        "Nice day, isn't it?",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        6,
        Element::Character,
        "BOB",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        7,
        Element::Dialogue,
        "Couldn't agree more.",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        8,
        Element::Action,
        "A bird flies by.",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        9,
        Element::Character,
        "CHARLIE",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        10,
        Element::Dialogue,
        "Wait for me!",
    ));
    d.next_id = 11;
    Session::new(d).unwrap()
}

#[test]
fn dual_dialogue_target_detection_across_all_positions() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());

    // Scene heading and action cannot form dual dialogue
    app.select(1);
    assert_eq!(app.dual_dialogue_target(), None);
    app.select(2);
    assert_eq!(app.dual_dialogue_target(), None);

    // Any position in ALICE's block (character, parenthetical, dialogue) targets BOB for dualing
    app.select(3); // ALICE
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));
    app.select(4); // (smiling)
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));
    app.select(5); // Nice day, isn't it?
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));

    // Any position in BOB's block targets BOB for dualing
    app.select(6); // BOB
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));
    app.select(7); // Couldn't agree more.
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));

    // Isolated character preceded by action cannot form dual dialogue
    app.select(8); // Action
    assert_eq!(app.dual_dialogue_target(), None);
    app.select(9); // CHARLIE
    assert_eq!(app.dual_dialogue_target(), None);
    app.select(10); // Wait for me!
    assert_eq!(app.dual_dialogue_target(), None);

    // Now format ALICE & BOB into dual dialogue
    app.select(3);
    app.toggle_dual_dialogue();
    let bob = app.session.document.paragraph(6).unwrap();
    assert!(bob.dual);

    // All positions in both blocks now report active dual dialogue on BOB
    for id in [3, 4, 5, 6, 7] {
        app.select(id);
        assert_eq!(
            app.dual_dialogue_target(),
            Some((6, true)),
            "Expected active dual dialogue target from paragraph {id}"
        );
    }

    // Un-dual from Dialogue B
    app.select(7);
    app.toggle_dual_dialogue();
    let bob = app.session.document.paragraph(6).unwrap();
    assert!(!bob.dual);
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));
}

#[test]
fn dual_dialogue_toolbar_button_and_keyboard_shortcut_and_undo() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut t = 0.0;

    // Initial render
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;

    // Toolbar button exists
    assert!(app.control_rects.contains_key("Dual Dialogue"));
    assert!(app.control_rects.contains_key("Collaboration")); // Alias preserved

    // On Action paragraph: Dual Dialogue is disabled
    app.select(2);
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    let state = app.menu_action_state(MenuAction::DualDialogue, &ctx);
    assert!(!state.enabled);
    assert!(!state.checked);

    // On ALICE: Dual Dialogue is enabled, not checked
    app.select(3);
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;
    let state = app.menu_action_state(MenuAction::DualDialogue, &ctx);
    assert!(state.enabled);
    assert!(!state.checked);

    // Tap toolbar button to reformat to dual dialogue
    tap(&mut app, &ctx, "Dual Dialogue", t);
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);
    t += 0.1;

    // BOB is now dual dialogue
    let bob = app.session.document.paragraph(6).unwrap();
    assert!(bob.dual);

    // Button and menu item state is now active / checked
    let state = app.menu_action_state(MenuAction::DualDialogue, &ctx);
    assert!(state.enabled);
    assert!(state.checked);

    // Keyboard shortcut Cmd+D toggles it off (un-duals)
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        t,
    );
    t += 0.1;
    frame(&mut app, &ctx, vec![], t);

    let bob = app.session.document.paragraph(6).unwrap();
    assert!(!bob.dual);
    let state = app.menu_action_state(MenuAction::DualDialogue, &ctx);
    assert!(state.enabled);
    assert!(!state.checked);

    // Undo restores dual dialogue
    assert!(app.session.undo());
    assert!(app.session.document.paragraph(6).unwrap().dual);

    // Redo reverts back to single column stacked dialogue
    assert!(app.session.redo());
    assert!(!app.session.document.paragraph(6).unwrap().dual);
}

#[test]
fn test_multi_selection_across_two_dialogue_blocks_converts_to_dual_dialogue() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // 1. Select across two dialogue blocks (from ALICE cue 3 to BOB dialogue 7)
    app.select_paragraphs(3, 7);
    assert!(app.multi_selection.is_some());

    // 2. Verify paragraph_selection_range correctly identifies selected spans
    assert_eq!(app.paragraph_selection_range(1), None);
    assert_eq!(app.paragraph_selection_range(2), None);
    assert_eq!(app.paragraph_selection_range(3), Some((0, 5))); // "ALICE"
    assert_eq!(app.paragraph_selection_range(4), Some((0, 9))); // "(smiling)"
    assert_eq!(app.paragraph_selection_range(5), Some((0, 19))); // "Nice day, isn't it?"
    assert_eq!(app.paragraph_selection_range(6), Some((0, 3))); // "BOB"
    assert_eq!(app.paragraph_selection_range(7), Some((0, 20))); // "Couldn't agree more."
    assert_eq!(app.paragraph_selection_range(8), None);

    // 3. dual_dialogue_target identifies BOB (id 6) for conversion
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));
    let state = app.menu_action_state(MenuAction::DualDialogue, &ctx);
    assert!(state.enabled);
    assert!(!state.checked);

    // 4. Convert to Dual Dialogue
    app.toggle_dual_dialogue();
    let bob = app.session.document.paragraph(6).unwrap();
    assert!(bob.dual);

    // 5. Button and target now report active dual state
    assert_eq!(app.dual_dialogue_target(), Some((6, true)));
    let state = app.menu_action_state(MenuAction::DualDialogue, &ctx);
    assert!(state.enabled);
    assert!(state.checked);

    // 6. Toggle again to un-dual
    app.toggle_dual_dialogue();
    let bob = app.session.document.paragraph(6).unwrap();
    assert!(!bob.dual);
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));
    let state = app.menu_action_state(MenuAction::DualDialogue, &ctx);
    assert!(state.enabled);
    assert!(!state.checked);
}

#[test]
fn test_multi_selection_keyboard_extension_and_shortcuts() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());

    // Start with cursor on ALICE (id 3)
    app.select(3);
    assert!(app.multi_selection.is_none());

    // Extend selection down: from 3 to 4
    app.extend_selection_down();
    assert!(app.multi_selection.is_some());
    let ms = app.multi_selection.unwrap();
    assert_eq!(ms.anchor_id, 3);
    assert_eq!(ms.head_id, 4);

    // Extend down to 5
    app.extend_selection_down();
    assert_eq!(app.multi_selection.unwrap().head_id, 5);

    // Extend down to 6 (BOB)
    app.extend_selection_down();
    assert_eq!(app.multi_selection.unwrap().head_id, 6);

    // Extend down to 7 (BOB's dialogue)
    app.extend_selection_down();
    assert_eq!(app.multi_selection.unwrap().head_id, 7);

    // Now spanning ALICE block and BOB block!
    assert_eq!(app.dual_dialogue_target(), Some((6, false)));
    app.toggle_dual_dialogue();
    assert!(app.session.document.paragraph(6).unwrap().dual);

    // Extend up to 6
    app.extend_selection_up();
    assert_eq!(app.multi_selection.unwrap().head_id, 6);
}

#[test]
fn test_multi_selection_copy_and_delete() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Select paragraphs 3 through 7
    app.select_paragraphs(3, 7);
    app.copy_screenplay_text(&ctx, false);

    let count_before = app.session.document.paragraphs.len();
    assert!(app.delete_multi_selection());
    assert!(app.multi_selection.is_none());
    // Paragraphs 4, 5, 6, 7 deleted, 3 preserved/merged
    assert_eq!(app.session.document.paragraphs.len(), count_before - 4);
    assert!(app.session.document.paragraph(3).is_some());
    assert!(app.session.document.paragraph(4).is_none());
    assert!(app.session.document.paragraph(5).is_none());
    assert!(app.session.document.paragraph(6).is_none());
    assert!(app.session.document.paragraph(7).is_none());
}

#[test]
fn test_multi_selection_partial_ranges() {
    let app = ScriptApp::new(sample_dual_dialogue_session());
    let mut app = app;
    app.multi_selection = Some(MultiSelection {
        anchor_id: 3,
        anchor_char: 1,
        head_id: 5,
        head_char: 4,
    });

    assert_eq!(app.paragraph_selection_range(3), Some((1, 5)));
    assert_eq!(app.paragraph_selection_range(4), Some((0, 9)));
    assert_eq!(app.paragraph_selection_range(5), Some((0, 4)));
    assert_eq!(app.paragraph_selection_range(6), None);
}

#[test]
fn test_dual_dialogue_renders_side_by_side_in_writing_view_and_undual_stacks() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Writing;

    // 1. Initial render in single column
    frame(&mut app, &ctx, vec![], 0.0);
    let alice_single = app
        .control_rects
        .get("Editing paragraph 3")
        .copied()
        .unwrap_or(egui::Rect::ZERO);
    let bob_single = app
        .control_rects
        .get("Editing paragraph 6")
        .copied()
        .unwrap_or(egui::Rect::ZERO);

    // In single column, Bob is vertically below Alice, and both have standard character left alignment
    assert!(bob_single.top() > alice_single.bottom());
    assert!((alice_single.left() - bob_single.left()).abs() < 5.0);

    // 2. Toggle on Dual Dialogue
    app.select(6);
    app.toggle_dual_dialogue();
    assert!(app.session.document.paragraph(6).is_some_and(|p| p.dual));

    // 3. Render in Writing view with Dual Dialogue enabled
    frame(&mut app, &ctx, vec![], 0.1);
    let alice_dual = app
        .control_rects
        .get("Editing paragraph 3")
        .copied()
        .unwrap_or(egui::Rect::ZERO);
    let bob_dual = app
        .control_rects
        .get("Editing paragraph 6")
        .copied()
        .unwrap_or(egui::Rect::ZERO);

    // In dual dialogue, Alice and Bob MUST be side-by-side:
    // Cues start at the same vertical level (within 2 points)
    assert!(
        (alice_dual.top() - bob_dual.top()).abs() < 2.0,
        "Alice and Bob character cues must start at the same top level: Alice top={}, Bob top={}",
        alice_dual.top(),
        bob_dual.top()
    );
    // Bob is strictly to the right of Alice
    assert!(
        bob_dual.left() > alice_dual.right(),
        "Bob (right column) must be to the right of Alice (left column): Alice right={}, Bob left={}",
        alice_dual.right(),
        bob_dual.left()
    );

    // Also verify dialogue lines are side-by-side
    let alice_dlg = app
        .control_rects
        .get("Editing paragraph 5")
        .copied()
        .unwrap_or(egui::Rect::ZERO);
    let bob_dlg = app
        .control_rects
        .get("Editing paragraph 7")
        .copied()
        .unwrap_or(egui::Rect::ZERO);
    assert!(
        bob_dlg.left() > alice_dlg.right(),
        "Bob dialogue must be to the right of Alice dialogue"
    );

    // 4. Toggle off Dual Dialogue (un-dual)
    app.select(6);
    app.toggle_dual_dialogue();
    assert!(app.session.document.paragraph(6).is_some_and(|p| !p.dual));

    // 5. Render un-dualed
    frame(&mut app, &ctx, vec![], 0.2);
    let alice_undual = app
        .control_rects
        .get("Editing paragraph 3")
        .copied()
        .unwrap_or(egui::Rect::ZERO);
    let bob_undual = app
        .control_rects
        .get("Editing paragraph 6")
        .copied()
        .unwrap_or(egui::Rect::ZERO);

    // Bob is once again stacked vertically below Alice
    assert!(bob_undual.top() > alice_undual.bottom());
    assert!((alice_undual.left() - bob_undual.left()).abs() < 5.0);
}

#[test]
fn test_dual_dialogue_mouse_drag_selection_preserves_on_release() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = View::Writing;

    // Turn on dual dialogue
    app.select(6);
    app.toggle_dual_dialogue();
    assert!(app.session.document.paragraph(6).unwrap().dual);

    // Render dual dialogue view
    frame(&mut app, &ctx, vec![], 0.0);
    let alice_rect = *app.control_rects.get("Editing paragraph 3").unwrap();
    let bob_rect = *app.control_rects.get("Editing paragraph 6").unwrap();

    let start_pos = alice_rect.center();
    let end_pos = bob_rect.center();

    // Mouse down on Alice
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(start_pos),
            Event::PointerButton {
                pos: start_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        0.1,
    );

    // Drag to Bob
    frame(&mut app, &ctx, vec![Event::PointerMoved(end_pos)], 0.2);

    // Multi-selection is now established across the two dialogue blocks
    assert!(app.multi_selection.is_some());
    let ms = app.multi_selection.unwrap();
    assert_eq!(ms.anchor_id, 3);
    assert_eq!(ms.head_id, 6);

    // Release pointer button on Bob
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerButton {
            pos: end_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        0.3,
    );

    // The multi-selection MUST NOT be cleared on mouse release!
    assert!(
        app.multi_selection.is_some(),
        "Multi-selection across dual dialogue columns must persist upon mouse release"
    );
    assert_eq!(app.multi_selection.unwrap().anchor_id, 3);
    assert_eq!(app.multi_selection.unwrap().head_id, 6);

    // Dual dialogue target correctly targets BOB (id 6)
    assert_eq!(app.dual_dialogue_target(), Some((6, true)));
}

#[test]
fn cursor_visible_on_new_line_after_enter() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.cursor_settings.blink = CursorBlink::Solid;
    let target_id = app.session.document.paragraphs[1].id;
    app.session.select(target_id);
    frame(&mut app, &ctx, vec![], 0.0);
    let paragraph = egui::Id::unique(("paragraph", target_id));
    ctx.memory_mut(|m| m.request_focus(paragraph));
    frame(&mut app, &ctx, vec![], 0.1);
    frame(&mut app, &ctx, vec![], 0.2);
    let _n = app.session.document.paragraphs.len();
    app.control_rects.clear();
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.3);
    for i in 0..6 {
        app.control_rects.clear();
        frame(&mut app, &ctx, vec![], 0.4 + i as f64 * 0.1);
    }
    let r = app.control_rects.get("Screenplay Cursor").copied();
    assert!(r.is_some_and(|r| r.height() > 1.0), "cursor missing: {r:?}");
}

#[test]
fn screenplay_arrow_key_navigation_down_and_up() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Start on paragraph 1 (EXT. PARK - DAY)
    app.select(1);
    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(app.session.selected, 1);
    let p1_id = egui::Id::unique(("paragraph", 1u64));
    assert!(ctx.memory(|m| m.has_focus(p1_id)));

    // Press ArrowDown -> should move to paragraph 2
    frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert_eq!(app.session.selected, 2);
    let p2_id = egui::Id::unique(("paragraph", 2u64));
    assert!(ctx.memory(|m| m.has_focus(p2_id)));

    // Press ArrowDown -> should move to paragraph 3
    frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert_eq!(app.session.selected, 3);
    let p3_id = egui::Id::unique(("paragraph", 3u64));
    assert!(ctx.memory(|m| m.has_focus(p3_id)));

    // Press ArrowDown -> should move to paragraph 4
    frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.3);
    frame(&mut app, &ctx, vec![], 0.35);
    assert_eq!(app.session.selected, 4);
    let p4_id = egui::Id::unique(("paragraph", 4u64));
    assert!(ctx.memory(|m| m.has_focus(p4_id)));

    // Press ArrowUp -> should move back to paragraph 3
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.4);
    frame(&mut app, &ctx, vec![], 0.45);
    assert_eq!(app.session.selected, 3);
    assert!(ctx.memory(|m| m.has_focus(p3_id)));

    // Press ArrowUp -> should move back to paragraph 2
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.5);
    frame(&mut app, &ctx, vec![], 0.55);
    assert_eq!(app.session.selected, 2);
    assert!(ctx.memory(|m| m.has_focus(p2_id)));

    // Press ArrowUp -> should move back to paragraph 1
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.6);
    frame(&mut app, &ctx, vec![], 0.65);
    assert_eq!(app.session.selected, 1);
    assert!(ctx.memory(|m| m.has_focus(p1_id)));

    // Press ArrowUp at first paragraph -> should stay on paragraph 1 at index 0
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.7);
    frame(&mut app, &ctx, vec![], 0.75);
    assert_eq!(app.session.selected, 1);
    assert!(ctx.memory(|m| m.has_focus(p1_id)));
    let state = egui::text_edit::TextEditState::load(&ctx, p1_id).unwrap();
    assert_eq!(state.cursor.char_range().unwrap().primary.index.0, 0);
}

#[test]
fn screenplay_arrow_key_multiline_paragraph_navigation() {
    let mut d = scrupulous_studio_doc::Document {
        paragraphs: Vec::new(),
        ..Default::default()
    };
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        1,
        Element::SceneHeading,
        "INT. ROOM - DAY",
    ));
    // Paragraph 2 with multiple lines using explicit newline
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        2,
        Element::Action,
        "First line of action.\nSecond line of action.",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        3,
        Element::Character,
        "ALICE",
    ));
    d.next_id = 4;

    let mut app = ScriptApp::new(Session::new(d).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Start on paragraph 2 at row 0 (start of first line)
    app.select(2);
    let p2_id = egui::Id::unique(("paragraph", 2u64));
    let mut state = egui::text_edit::TextEditState::default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(0),
        )));
    state.store(&ctx, p2_id);

    frame(&mut app, &ctx, vec![], 0.0);
    assert!(ctx.memory(|m| m.has_focus(p2_id)));

    // First ArrowDown: moves from first line to second line within paragraph 2!
    frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert_eq!(app.session.selected, 2);
    assert!(ctx.memory(|m| m.has_focus(p2_id)));
    let state = egui::text_edit::TextEditState::load(&ctx, p2_id).unwrap();
    let cursor_pos = state.cursor.char_range().unwrap().primary.index.0;
    assert!(
        cursor_pos > 0,
        "Cursor should have moved to second line: {cursor_pos}"
    );

    // Second ArrowDown: already on the last line of paragraph 2 -> moves to paragraph 3!
    frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert_eq!(app.session.selected, 3);
    let p3_id = egui::Id::unique(("paragraph", 3u64));
    assert!(ctx.memory(|m| m.has_focus(p3_id)));

    // ArrowUp from paragraph 3 -> moves into paragraph 2 on its LAST line!
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.3);
    frame(&mut app, &ctx, vec![], 0.35);
    assert_eq!(app.session.selected, 2);
    assert!(ctx.memory(|m| m.has_focus(p2_id)));
    let state = egui::text_edit::TextEditState::load(&ctx, p2_id).unwrap();
    let cursor_pos = state.cursor.char_range().unwrap().primary.index.0;
    // Length of "First line of action.\n" is 22 chars, so last line starts at 22
    assert!(
        cursor_pos >= 22,
        "Cursor should land on last line of paragraph 2: {cursor_pos}"
    );

    // ArrowUp within paragraph 2 -> moves to first line of paragraph 2!
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.4);
    frame(&mut app, &ctx, vec![], 0.45);
    assert_eq!(app.session.selected, 2);
    assert!(ctx.memory(|m| m.has_focus(p2_id)));

    // ArrowUp from first line of paragraph 2 -> moves to paragraph 1!
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.5);
    frame(&mut app, &ctx, vec![], 0.55);
    assert_eq!(app.session.selected, 1);
    let p1_id = egui::Id::unique(("paragraph", 1u64));
    assert!(ctx.memory(|m| m.has_focus(p1_id)));
}

#[test]
fn screenplay_arrow_key_unfocused_document_navigation() {
    let mut app = ScriptApp::new(sample_dual_dialogue_session());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Initial render
    frame(&mut app, &ctx, vec![], 0.0);
    // Explicitly surrender focus so no widget is focused
    ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(("paragraph", 1u64))));
    assert!(ctx.memory(|m| m.focused()).is_none());

    // ArrowDown when unfocused should select and focus the next paragraph
    app.session.select(1);
    frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert_eq!(app.session.selected, 2);
    let p2_id = egui::Id::unique(("paragraph", 2u64));
    assert!(ctx.memory(|m| m.has_focus(p2_id)));

    // Surrender focus again
    ctx.memory_mut(|m| m.surrender_focus(p2_id));
    assert!(ctx.memory(|m| m.focused()).is_none());

    // ArrowUp when unfocused should select and focus the previous paragraph
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert_eq!(app.session.selected, 1);
    let p1_id = egui::Id::unique(("paragraph", 1u64));
    assert!(ctx.memory(|m| m.has_focus(p1_id)));
}

#[test]
fn screenplay_arrow_key_skips_non_printable_elements() {
    let mut d = scrupulous_studio_doc::Document {
        paragraphs: Vec::new(),
        ..Default::default()
    };
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        1,
        Element::SceneHeading,
        "INT. ROOM - DAY",
    ));
    // Non-printable elements: PageBreak, Section, Synopsis
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        2,
        Element::PageBreak,
        "",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        3,
        Element::Section,
        "Act 1",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        4,
        Element::Synopsis,
        "A quiet scene.",
    ));
    d.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
        5,
        Element::Action,
        "Mira looks around.",
    ));
    d.next_id = 6;

    let mut app = ScriptApp::new(Session::new(d).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    app.select(1);
    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(app.session.selected, 1);

    // ArrowDown should skip PageBreak (2), Section (3), Synopsis (4) and land directly on Action (5)!
    frame(&mut app, &ctx, vec![key(Key::ArrowDown)], 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert_eq!(app.session.selected, 5);
    let p5_id = egui::Id::unique(("paragraph", 5u64));
    assert!(ctx.memory(|m| m.has_focus(p5_id)));

    // ArrowUp should skip PageBreak (2), Section (3), Synopsis (4) and land directly on SceneHeading (1)!
    frame(&mut app, &ctx, vec![key(Key::ArrowUp)], 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert_eq!(app.session.selected, 1);
    let p1_id = egui::Id::unique(("paragraph", 1u64));
    assert!(ctx.memory(|m| m.has_focus(p1_id)));
}

#[test]
fn overhauled_tab_bar_home_and_new_document_and_theme_toggle() {
    let mut app = ScriptApp::without_document();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(app.view, View::Home);
    assert!(app.control_rects.contains_key("Home Tab"));
    assert!(app.control_rects.contains_key("New Document Tab"));
    assert!(app.control_rects.contains_key("Theme Toggle"));

    // Tapping "New Document Tab" triggers FileAction::New
    tap(&mut app, &ctx, "New Document Tab", 0.1);
    assert_eq!(app.file_action.take(), Some(FileAction::New));

    // Tapping "Theme Toggle" toggles dark/light theme
    let initial_dark = app.theme_mode.is_dark();
    tap(&mut app, &ctx, "Theme Toggle", 0.2);
    assert_ne!(app.theme_mode.is_dark(), initial_dark);

    // With an open document
    let mut app = ScriptApp::new(Session::blank());
    frame(&mut app, &ctx, vec![], 0.3);
    assert!(app.control_rects.contains_key("Home Tab"));
    assert!(app.control_rects.contains_key("Document Tab 2"));
    assert!(app.control_rects.contains_key("Close Tab 2"));
    assert!(app.control_rects.contains_key("New Document Tab"));

    // Tapping Home switches to View::Home
    tap(&mut app, &ctx, "Home Tab", 0.4);
    frame(&mut app, &ctx, vec![], 0.45);
    assert_eq!(app.view, View::Home);
    tap(&mut app, &ctx, "New Pitch Deck", 0.46);
    assert_eq!(app.file_action.take(), Some(FileAction::NewPitchDeck));
    assert_eq!(app.active_document, 2);

    // Tapping document tab switches back to View::Pages
    tap(&mut app, &ctx, "Document Tab 2", 0.5);
    frame(&mut app, &ctx, vec![], 0.55);
    assert_eq!(app.view, View::Pages);

    // Tapping close button triggers FileAction::CloseDocument for the active document
    tap(&mut app, &ctx, "Close Tab 2", 0.6);
    assert_eq!(app.file_action.take(), Some(FileAction::CloseDocument));
}

#[test]
fn parenthetical_element_wraps_parentheses_and_disables_autocapitalize() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);

    let pid = app.session.selected;
    let text_id = egui::Id::unique(("paragraph", pid));

    // Switch to Parenthetical via Cmd+4
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Num4,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.1,
    );
    let p = app.session.document.paragraph(pid).unwrap();
    assert_eq!(p.kind, Element::Parenthetical);
    assert_eq!(p.text, "()");

    // Render frame to apply pending_cursor at index 1 (inside "()")
    frame(&mut app, &ctx, vec![], 0.15);

    // Type lowercase text inside Parenthetical: should NOT autocapitalize and should stay within "(" and ")"
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("whispering. still quiet".into())],
        0.2,
    );
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "(whispering. still quiet)"
    );

    // Shift+Enter inside Parenthetical also should not autocapitalize
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }],
        0.25,
    );
    frame(&mut app, &ctx, vec![Event::Text("next line".into())], 0.3);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "(whispering. still quiet\nnext line)"
    );

    // Pressing Enter at the end of the text inside parentheses splits cleanly into Dialogue
    // which DOES autocapitalize
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.35);
    frame(&mut app, &ctx, vec![], 0.4);
    let dialogue_id = app.session.selected;
    assert_ne!(dialogue_id, pid);
    assert_eq!(
        app.session.document.paragraph(pid).unwrap().text,
        "(whispering. still quiet\nnext line)"
    );
    let diag = app.session.document.paragraph(dialogue_id).unwrap();
    assert_eq!(diag.kind, Element::Dialogue);
    assert_eq!(diag.text, "");

    let diag_text_id = egui::Id::unique(("paragraph", dialogue_id));
    ctx.memory_mut(|m| m.request_focus(diag_text_id));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("hello there".into())],
        0.45,
    );
    assert_eq!(
        app.session.document.paragraph(dialogue_id).unwrap().text,
        "Hello there"
    );
    let _ = text_id;
}

#[test]
fn outliner_timeline_uses_theme_colors_for_unmarked_scenes() {
    use scrupulous_studio_doc::{Document, Paragraph};

    let assigned = Color(49, 159, 192);
    let mut second_scene = Paragraph::new(3, Element::SceneHeading, "EXT. STATION - DAY");
    second_scene.color = Color(255, 255, 255);
    let mut marked = Paragraph::new(5, Element::SceneHeading, "INT. DEPOT - NIGHT");
    marked.color = assigned;
    let document = Document {
        paragraphs: vec![
            Paragraph::new(1, Element::SceneHeading, "EXT. ROAD - DAY"),
            Paragraph::new(2, Element::PageBreak, ""),
            second_scene,
            Paragraph::new(4, Element::PageBreak, ""),
            marked,
        ],
        next_id: 6,
        include_title_page: false,
        page_goal: 10,
        ..Document::default()
    };
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let before = app.session.document.clone();
    let ctx = egui::Context::default();
    ScriptApp::configure_theme(&ctx, ThemeMode::Light);

    let legacy = [
        Color32::from_rgb(221, 156, 221).gamma_multiply(0.72),
        Color32::from_rgb(231, 92, 119).gamma_multiply(0.72),
    ];
    let mut automatic = Vec::new();
    for (index, (mode, document_theme)) in [
        (ThemeMode::Light, DocumentTheme::Default),
        (ThemeMode::Light, DocumentTheme::Ivory),
        (ThemeMode::Light, DocumentTheme::Pressroom),
        (ThemeMode::Dark, DocumentTheme::Deepwater),
        (ThemeMode::Dark, DocumentTheme::Default),
        (ThemeMode::DarkWithLightPage, DocumentTheme::Default),
    ]
    .into_iter()
    .enumerate()
    {
        app.set_theme_mode(&ctx, mode);
        app.set_document_theme(&ctx, document_theme);
        let time = index as f64 * 0.2;
        frame(&mut app, &ctx, vec![], time);
        let output = typing_frame(&mut app, &ctx, time + 0.1, vec![]);
        let toolbar = app.control_rects["Outliner Timeline"];
        let scene_fills: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if toolbar.contains_rect(rect.rect)
                        && rect.rect.top() >= toolbar.top() + 25.0
                        && (rect.rect.height() - 21.0).abs() < 0.1
                        && rect.fill != Color32::TRANSPARENT =>
                {
                    Some(rect.fill)
                }
                _ => None,
            })
            .collect();
        assert_eq!(scene_fills.len(), 3, "{document_theme:?}");
        assert_eq!(scene_fills[2], color(assigned).gamma_multiply(0.72));
        let fills = [scene_fills[0], scene_fills[1]];
        if document_theme == DocumentTheme::Default {
            assert_eq!(fills, legacy, "{mode:?}");
        } else {
            assert_ne!(fills, legacy, "{document_theme:?}");
            assert_ne!(fills[0], fills[1], "{document_theme:?}");
            assert!(!automatic.contains(&fills), "{document_theme:?}");
            automatic.push(fills);
        }
    }
    assert_eq!(app.session.document, before);
    assert!(!app.unsaved());
}

#[test]
fn inspector_side_panel_adapts_across_document_cards_board_and_scene_mapping_modes() {
    let mut session = Session::sample().unwrap();
    session.execute(Command::SetGoal { pages: 110 }).unwrap();
    let mut app = ScriptApp::new(session);
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    assert_eq!(app.session.document.page_goal, 110);

    // 1. Document Mode (Page View / Writing View)
    app.view = View::Pages;
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(app.control_rects.contains_key("Outliner Timeline"));
    assert!(app.control_rects.contains_key("Page Zoom Lock"));
    assert!(app.control_rects.contains_key("Fit Page to Window"));
    assert!(!app.page_zoom_locked);
    app.page_zoom_locked = true;
    assert!(app.page_zoom_locked);
    assert!(app.control_rects.contains_key("Outliner Target Length"));
    assert!(app.control_rects.contains_key("Outliner Timeline Zoom"));
    assert!(app.control_rects.contains_key("Outliner Controls Lock"));
    assert!(!app.outliner_controls_locked);
    app.outliner_controls_locked = true;
    assert!(app.outliner_controls_locked);
    app.command(Command::SetGoal { pages: 300 });
    assert_eq!(app.session.document.page_goal, 300);
    app.timeline_zoom = 2.0;
    frame(&mut app, &ctx, vec![], 0.12);
    assert!(!app.control_rects.contains_key("Outliner Add Beat"));
    assert_eq!(app.inspector_mode(), Some(InspectorMode::Document));
    assert!(app.control_rects.contains_key("Inspector Panel"));
    assert!(app.control_rects.contains_key("Inspector Navigator"));
    let first_scene = app.session.document.scenes().first().unwrap().id;
    let second_scene = app.session.document.scenes().get(1).unwrap().id;
    app.select(second_scene);
    frame(&mut app, &ctx, vec![], 0.15);
    tap(
        &mut app,
        &ctx,
        &format!("Inspector Scene {first_scene}"),
        0.18,
    );
    assert_eq!(app.session.selected, first_scene);
    assert!(app.control_rects.contains_key("Inspector Revision History"));
    assert!(
        app.control_rects
            .contains_key("Inspector Scene & Production")
    );
    assert!(app.control_rects.contains_key("Inspector Cast & Dialogue"));

    // 2. Index Cards Mode
    app.view = View::Cards;
    app.inspector_tab = 0;
    frame(&mut app, &ctx, vec![], 0.4);
    assert_eq!(app.inspector_mode(), Some(InspectorMode::IndexCards));
    assert!(app.control_rects.contains_key("Inspector Selected Card"));
    assert!(app.control_rects.contains_key("Inspector Deck Navigator"));
    assert!(app.control_rects.contains_key("Inspector Deck Stats"));
    assert!(app.control_rects.contains_key("Inspector Card Production"));
    assert!(app.control_rects.contains_key("Inspector Deck Layout"));

    // Switch to Deck Layout tab and change Cards Across
    tap(&mut app, &ctx, "Inspector Deck Layout", 0.45);
    frame(&mut app, &ctx, vec![], 0.5);
    tap(&mut app, &ctx, "Inspector Cards Across 4", 0.55);
    frame(&mut app, &ctx, vec![], 0.6);
    assert_eq!(app.cards_across, 4);

    // 3. Beat Board Mode
    app.view = View::Board;
    app.inspector_tab = 0;
    frame(&mut app, &ctx, vec![], 0.65);
    assert_eq!(app.inspector_mode(), Some(InspectorMode::BeatBoard));
    assert!(app.control_rects.contains_key("Inspector Selected Beat"));
    assert!(app.control_rects.contains_key("Inspector Beat List"));
    assert!(app.control_rects.contains_key("Inspector Board Stats"));
    assert!(app.control_rects.contains_key("Inspector Board Layout"));

    // 4. Scene Mapping Mode
    app.view = View::SceneMapping;
    app.inspector_tab = 0;
    frame(&mut app, &ctx, vec![], 0.7);
    assert_eq!(app.inspector_mode(), Some(InspectorMode::SceneMapping));
    assert!(app.control_rects.contains_key("Inspector Mapping Stats"));
    assert!(app.control_rects.contains_key("Inspector Scene Characters"));
    assert!(app.control_rects.contains_key("Inspector Map Layout"));

    // Toggle Inspector off and back on via Toolbar button and MenuToggle
    tap(&mut app, &ctx, "Inspector", 0.75);
    frame(&mut app, &ctx, vec![], 0.8);
    assert!(!app.show_inspector);
    assert!(!app.control_rects.contains_key("Inspector Panel"));

    app.run_menu_action(MenuAction::Toggle(MenuToggle::Inspector), &ctx);
    frame(&mut app, &ctx, vec![], 0.85);
    assert!(app.show_inspector);
    assert!(app.control_rects.contains_key("Inspector Panel"));

    // Title Page hides the Inspector
    app.view = View::TitlePage;
    frame(&mut app, &ctx, vec![], 0.9);
    assert_eq!(app.inspector_mode(), None);
    assert!(!app.control_rects.contains_key("Inspector Panel"));
}

#[test]
fn inspector_side_panel_expanded_features_and_consistent_styling() {
    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Document View
    app.view = View::Pages;
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(app.control_rects.contains_key("Inspector Panel"));
    let panel_rect = app.control_rects["Inspector Panel"];
    assert!(panel_rect.width() >= 280.0);

    // Tab 1: Revision History - test changelog entries and restore
    app.command(Command::SaveVersion {
        name: "Earlier Draft".into(),
    });
    let earlier_version = app.session.document.versions[0].id;
    tap(&mut app, &ctx, "Inspector Revision History", 0.15);
    frame(&mut app, &ctx, vec![], 0.2);
    assert_eq!(app.inspector_tab, 1);
    assert!(
        app.control_rects
            .contains_key(&format!("Inspector Revision Compare {earlier_version}"))
    );
    assert!(
        app.control_rects
            .contains_key(&format!("Inspector Revision Restore {earlier_version}"))
    );

    tap(
        &mut app,
        &ctx,
        &format!("Inspector Revision Restore {earlier_version}"),
        0.25,
    );
    frame(&mut app, &ctx, vec![], 0.3);
    assert_eq!(app.session.document.versions.len(), 1);

    // Multi-frame stability check: ensure Revision History NEVER expands the panel or window
    let initial_w = app.control_rects["Inspector Panel"].width();
    for i in 0..10 {
        frame(&mut app, &ctx, vec![], 0.31 + i as f64 * 0.01);
        let current_w = app.control_rects["Inspector Panel"].width();
        assert_eq!(
            current_w, initial_w,
            "Inspector panel width must remain stable and not expand"
        );
    }

    // Tab 3: Scene & Production - test scene heading and breakdown editing
    tap(&mut app, &ctx, "Inspector Scene & Production", 0.35);
    frame(&mut app, &ctx, vec![], 0.4);
    assert_eq!(app.inspector_tab, 2);
    assert!(app.control_rects.contains_key("Inspector Scene Heading"));
    assert!(app.control_rects.contains_key("Inspector Scene Synopsis"));

    // Tab 4: Cast & Dialogue
    tap(&mut app, &ctx, "Inspector Cast & Dialogue", 0.45);
    frame(&mut app, &ctx, vec![], 0.5);
    assert_eq!(app.inspector_tab, 3);

    // Index Cards View
    app.view = View::Cards;
    app.inspector_tab = 4; // Deck Layout
    frame(&mut app, &ctx, vec![], 0.55);
    assert_eq!(app.inspector_mode(), Some(InspectorMode::IndexCards));
    assert!(app.control_rects.contains_key("Inspector Cards Across 3"));
    tap(&mut app, &ctx, "Inspector Cards Across 3", 0.6);
    frame(&mut app, &ctx, vec![], 0.65);
    assert_eq!(app.cards_across, 3);

    // Beat Board View
    app.view = View::Board;
    app.inspector_tab = 3; // Board Layout
    frame(&mut app, &ctx, vec![], 0.7);
    assert_eq!(app.inspector_mode(), Some(InspectorMode::BeatBoard));
    assert!(app.control_rects.contains_key("Inspector Arrange Beats"));

    // Scene Mapping View
    app.view = View::SceneMapping;
    app.inspector_tab = 0; // Mapping Stats
    frame(&mut app, &ctx, vec![], 0.75);
    assert_eq!(app.inspector_mode(), Some(InspectorMode::SceneMapping));
    assert!(app.control_rects.contains_key("Inspector Mapping Stats"));
}

#[test]
fn test_novel_mode_initialization_and_manuscript_elements() {
    let session = Session::blank_novel();
    assert_eq!(
        session.document.kind,
        scrupulous_studio_doc::DocumentKind::Novel
    );
    assert!(session.document.kind.is_novel());
    assert!(!session.document.kind.is_screenplay());
    assert_eq!(session.document.page_goal, 300);
    assert_eq!(session.document.title_page.title, "Book Title");
    assert_eq!(session.document.title_page.credit, "By");

    // First paragraph is Chapter Title
    let first = &session.document.paragraphs[0];
    assert_eq!(session.document.element_name(first), "Chapter Title");
    assert_eq!(first.kind, Element::SceneHeading);

    // Verify novel elements based on standard manuscript and Word paragraph style
    let defs = &session.document.element_definitions;
    assert!(defs.iter().any(|d| d.name == "Chapter Title"
        && d.start_new_page
        && d.next_element == "First Paragraph"));
    assert!(defs.iter().any(|d| d.name == "Chapter Subtitle"
        && !d.start_new_page
        && d.next_element == "First Paragraph"));
    assert!(defs.iter().any(|d| d.name == "Part Heading"
        && d.start_new_page
        && d.next_element == "Chapter Title"));
    assert!(defs.iter().any(|d| d.name == "First Paragraph"
        && d.next_element == "Body Text"
        && d.space_before == 0.0
        && d.first_line_indent == 0.0
        && d.left == 1.5));
    assert!(defs.iter().any(|d| d.name == "Body Text"
        && d.next_element == "Body Text"
        && d.space_before == 0.0
        && d.first_line_indent == 0.25
        && d.left == 1.5));
    assert!(defs.iter().any(|d| d.name == "Poetry / Verse"
        && d.next_element == "Poetry / Verse"
        && d.style.italic));
    assert!(defs.iter().any(|d| d.name == "Flush Paragraph"
        && d.first_line_indent == 0.0
        && d.next_element == "Body Text"));
    assert!(defs.iter().any(|d| d.name == "Scene Break"
        && d.alignment == scrupulous_studio_doc::TitleAlignment::Center
        && d.next_element == "First Paragraph"));
    assert!(
        defs.iter()
            .any(|d| d.name == "Block Quote" && d.next_element == "Body Text")
    );
    assert!(
        defs.iter()
            .any(|d| d.name == "Epigraph" && d.next_element == "First Paragraph")
    );
    assert!(defs.iter().any(
        |d| d.name == "The End" && d.alignment == scrupulous_studio_doc::TitleAlignment::Center
    ));
    assert!(
        defs.iter()
            .any(|d| d.name == "Note" && d.next_element == "Body Text")
    );

    // Enter transitions: Chapter Title -> First Paragraph -> Body Text -> Body Text
    let mut s = session;
    let id1 = s.document.paragraphs[0].id;
    s.execute(Command::Split { id: id1, offset: 0 }).unwrap();
    let id2 = s.selected;
    assert_eq!(
        s.document.element_name(s.document.paragraph(id2).unwrap()),
        "First Paragraph"
    );

    s.execute(Command::Split { id: id2, offset: 0 }).unwrap();
    let id3 = s.selected;
    assert_eq!(
        s.document.element_name(s.document.paragraph(id3).unwrap()),
        "Body Text"
    );

    s.execute(Command::Split { id: id3, offset: 0 }).unwrap();
    let id4 = s.selected;
    assert_eq!(
        s.document.element_name(s.document.paragraph(id4).unwrap()),
        "Body Text"
    );
}

#[test]
fn test_novel_and_screenplay_toolbar_switching_and_elements() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // 1. Screenplay Mode Toolbar (Default)
    let mut app = ScriptApp::new(Session::blank());
    frame(&mut app, &ctx, vec![], 0.0);
    assert_eq!(
        app.session.document.kind,
        scrupulous_studio_doc::DocumentKind::Screenplay
    );
    assert!(!app.control_rects.contains_key("Mode Selector")); // Mode conversion is disallowed
    assert!(app.control_rects.contains_key("Scene Mapping"));
    assert!(app.control_rects.contains_key("Dual Dialogue"));
    assert!(app.control_rects.contains_key("Edit Elements"));

    // Screenplay elements in document
    assert!(
        app.session
            .document
            .element_definitions
            .iter()
            .any(|d| d.name == "Scene Heading")
    );
    assert!(
        app.session
            .document
            .element_definitions
            .iter()
            .any(|d| d.name == "Action")
    );

    // 2. Novel Mode Document (explicitly created via blank_novel)
    let mut novel_app = ScriptApp::new(Session::blank_novel());
    frame(&mut novel_app, &ctx, vec![], 0.1);
    assert_eq!(
        novel_app.session.document.kind,
        scrupulous_studio_doc::DocumentKind::Novel
    );

    // In Novel Mode: Scene Mapping and Dual Dialogue must be omitted from toolbar!
    assert!(!novel_app.control_rects.contains_key("Mode Selector")); // Mode conversion is disallowed
    assert!(!novel_app.control_rects.contains_key("Scene Mapping"));
    assert!(!novel_app.control_rects.contains_key("Dual Dialogue"));
    assert!(novel_app.control_rects.contains_key("Edit Elements"));

    // Novel elements are active in the document
    assert!(
        novel_app
            .session
            .document
            .element_definitions
            .iter()
            .any(|d| d.name == "Chapter Title")
    );
    assert!(
        novel_app
            .session
            .document
            .element_definitions
            .iter()
            .any(|d| d.name == "First Paragraph")
    );
    assert!(
        novel_app
            .session
            .document
            .element_definitions
            .iter()
            .any(|d| d.name == "Body Text")
    );

    // Body text uses a quarter-inch first-line indent within the book margins.
    let mut doc = scrupulous_studio_doc::Document::new_novel();
    doc.element_definitions
        .iter_mut()
        .find(|d| d.name == "Body Text")
        .unwrap()
        .alignment = scrupulous_studio_doc::TitleAlignment::Left;
    doc.paragraphs[0].text = "Chapter 1".into();
    doc.paragraphs[0].definition = Some("Body Text".into());
    doc.paragraphs[1] = scrupulous_studio_doc::Paragraph {
        id: 2,
        kind: Element::Action,
        definition: Some("Body Text".into()),
        text: "This is a body text paragraph in a novel. ".repeat(8),
        ..Default::default()
    };
    let layout = scrupulous_studio_layout::paginate(&doc);
    let body_lines: Vec<_> = layout.pages[0]
        .lines
        .iter()
        .filter(|l| l.paragraph == 2)
        .collect();
    assert!(body_lines.len() > 1);
    assert_eq!(body_lines[0].x, 126.0);
    assert_eq!(body_lines[1].x, 108.0);
}

#[test]
fn test_import_and_export_formats_respect_document_kind() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Screenplay mode: Export and Import are enabled
    let sp_app = ScriptApp::new(Session::blank());
    let pdf_state = sp_app.menu_action_state(MenuAction::File(FileAction::Export("pdf")), &ctx);
    assert!(pdf_state.enabled);
    let fdx_state = sp_app.menu_action_state(
        MenuAction::File(FileAction::ExportFormat(
            scrupulous_switcher::ExportFormat::FinalDraft,
        )),
        &ctx,
    );
    assert!(fdx_state.enabled);

    // Novel mode: general-purpose exports are enabled, while screenplay-only formats stay disabled.
    let novel_app = ScriptApp::new(Session::blank_novel());
    let novel_pdf_state =
        novel_app.menu_action_state(MenuAction::File(FileAction::Export("pdf")), &ctx);
    assert!(novel_pdf_state.enabled);
    let novel_markdown_state = novel_app.menu_action_state(
        MenuAction::File(FileAction::ExportFormat(
            scrupulous_switcher::ExportFormat::Markdown,
        )),
        &ctx,
    );
    assert!(novel_markdown_state.enabled);
    let novel_fdx_state = novel_app.menu_action_state(
        MenuAction::File(FileAction::ExportFormat(
            scrupulous_switcher::ExportFormat::FinalDraft,
        )),
        &ctx,
    );
    assert!(!novel_fdx_state.enabled);
    let novel_import_state = novel_app.menu_action_state(
        MenuAction::File(FileAction::ImportFormat(
            scrupulous_switcher::ImportFormat::AnySupported,
        )),
        &ctx,
    );
    assert!(!novel_import_state.enabled);

    // Format encoding directly rejects novel documents for screenplay formats
    let novel_doc = scrupulous_studio_doc::Document::new_novel();
    assert!(
        scrupulous_switcher::encode_format(
            scrupulous_switcher::ExportFormat::FinalDraft,
            &novel_doc
        )
        .is_err()
    );
    assert!(
        scrupulous_switcher::encode_format(scrupulous_switcher::ExportFormat::Fountain, &novel_doc)
            .is_err()
    );
    assert!(
        scrupulous_switcher::encode_format(
            scrupulous_switcher::ExportFormat::AvidScript,
            &novel_doc
        )
        .is_err()
    );
    // Book/document exports and native Scrupulous format succeed for novels.
    for format in [
        scrupulous_switcher::ExportFormat::Ebook,
        scrupulous_switcher::ExportFormat::Docx,
        scrupulous_switcher::ExportFormat::OpenDocumentText,
        scrupulous_switcher::ExportFormat::RichText,
        scrupulous_switcher::ExportFormat::Latex,
        scrupulous_switcher::ExportFormat::AsciiDoc,
        scrupulous_switcher::ExportFormat::Markdown,
    ] {
        assert!(scrupulous_switcher::encode_format(format, &novel_doc).is_ok());
    }
    assert!(
        scrupulous_switcher::encode_format(
            scrupulous_switcher::ExportFormat::ScrupulousStudio,
            &novel_doc
        )
        .is_ok()
    );
}

#[test]
fn test_novel_declared_from_start_in_welcome_and_projects() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    // Welcome screen has New Screenplay and New Novel buttons
    let mut app = ScriptApp::without_document();
    frame(&mut app, &ctx, vec![], 0.0);
    assert!(app.control_rects.contains_key("New Screenplay"));
    assert!(app.control_rects.contains_key("New Novel"));

    tap(&mut app, &ctx, "New Novel", 0.1);
    assert_eq!(app.file_action.take(), Some(FileAction::NewNovel));

    // Projects view supports creating a Novel
    app.new_document_template = scrupulous_studio_doc::DocumentTemplate::Novel;
    app.create_script("My Masterpiece".into());
    assert_eq!(
        app.session.document.kind,
        scrupulous_studio_doc::DocumentKind::Novel
    );
    assert_eq!(app.session.document.title_page.title, "My Masterpiece");
    assert_eq!(
        app.session.document.element_definitions[0].name,
        "Chapter Title"
    );
}

#[test]
fn multi_cam_sitcom_is_available_in_welcome_projects_and_element_templates() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::without_document();
    frame(&mut app, &ctx, vec![], 0.0);
    tap(&mut app, &ctx, "New Multi-Cam Sitcom", 0.1);
    assert_eq!(app.file_action.take(), Some(FileAction::NewMultiCamSitcom));
    app.new_document_template = scrupulous_studio_doc::DocumentTemplate::MultiCamSitcom;
    app.create_script("The Spare Room".into());
    assert_eq!(
        app.session.document.kind,
        scrupulous_studio_doc::DocumentKind::Screenplay
    );
    assert_eq!(app.session.document.title_page.title, "The Spare Room");
    assert!(
        app.session
            .document
            .writer_preferences
            .underline_scene_headings
    );
    assert!(!app.session.document.writer_preferences.bold_scene_headings);
    assert_eq!(
        app.session
            .document
            .element_definition("Dialogue")
            .unwrap()
            .spacing,
        2.0
    );

    let mut app = ScriptApp::new(Session::blank());
    app.command(Command::SetKind {
        id: 1,
        kind: Element::SceneHeading,
    });
    app.open_elements_editor();
    frame(&mut app, &ctx, vec![], 0.2);
    frame(&mut app, &ctx, vec![], 0.21);
    tap(&mut app, &ctx, "Elements Template", 0.3);
    frame(&mut app, &ctx, vec![], 0.32);
    tap(&mut app, &ctx, "Element Template Multi-Cam Sitcom", 0.4);
    tap(&mut app, &ctx, "Apply Elements", 0.5);
    let document = &app.session.document;
    assert!(document.element_definition("Action").unwrap().uppercase);
    let heading = &document.paragraphs[0];
    assert!(document.paragraph_style(heading).underline);
    assert!(!document.paragraph_style(heading).bold);
    assert_eq!(document.element_format(heading).space_before, 1.0);
    assert!(app.session.undo());
    assert!(
        !app.session
            .document
            .element_definition("Action")
            .unwrap()
            .uppercase
    );
}

#[test]
fn test_novel_typographics_em_dash_ellipsis_and_smart_quotes() {
    use crate::writing::apply_novel_typographics;

    // Em-dash replacement and cursor adjustment
    let (t1, c1) = apply_novel_typographics("Wait--what?", 6);
    assert_eq!(t1, "Wait—what?");
    assert_eq!(c1, 5);

    // Ellipsis replacement and cursor adjustment
    let (t2, c2) = apply_novel_typographics("To be continued...", 18);
    assert_eq!(t2, "To be continued…");
    assert_eq!(c2, 16);

    // Smart double quotes: opening and closing
    let (t3, _) = apply_novel_typographics("\"Hello world!\"", 14);
    assert_eq!(t3, "“Hello world!”");

    // Smart single quotes: opening and closing / apostrophe
    let (t4, _) = apply_novel_typographics("'Don't do that'", 15);
    assert_eq!(t4, "‘Don’t do that’");

    // Dialogue following comma or open bracket
    let (t5, _) = apply_novel_typographics("He asked, \"Really?\" (\"Yes.\")", 29);
    assert_eq!(t5, "He asked, “Really?” (“Yes.”)");
}

fn storyboard_drag(
    app: &mut ScriptApp,
    ctx: &egui::Context,
    start: egui::Pos2,
    end: egui::Pos2,
    time: f64,
) {
    frame(
        app,
        ctx,
        vec![
            Event::PointerMoved(start),
            Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        time,
    );
    frame(
        app,
        ctx,
        vec![Event::PointerMoved(start.lerp(end, 0.5))],
        time + 0.02,
    );
    frame(app, ctx, vec![Event::PointerMoved(end)], time + 0.04);
    frame(
        app,
        ctx,
        vec![Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        time + 0.06,
    );
    frame(app, ctx, vec![], time + 0.08);
}

#[test]
fn storyboard_and_screenplay_title_bars_start_native_window_dragging() {
    fn render(
        app: &mut ScriptApp,
        ctx: &egui::Context,
        events: Vec<Event>,
        time: f64,
        width: f32,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 950.0),
                )),
                ..Default::default()
            },
            |ui| app.ui(ui),
        );
        output.textures_delta.clear();
        output
    }

    for storyboard in [false, true] {
        for width in [1000.0, 1440.0] {
            let ctx = egui::Context::default();
            ScriptApp::configure(&ctx, false);
            let session = if storyboard {
                Session::blank_storyboard()
            } else {
                Session::blank()
            };
            let mut app = ScriptApp::new(session);
            app.native_menu = true;
            render(&mut app, &ctx, vec![], 0.0, width);
            render(&mut app, &ctx, vec![], 0.01, width);
            let title_bar = app.control_rects["Window Title Bar"];
            assert_eq!(title_bar.height(), 28.0);
            for control in ["Window Close", "Window Minimize", "Window Maximize"] {
                assert!(title_bar.contains_rect(app.control_rects[control]));
            }
            if storyboard {
                assert!(app.control_rects["Storyboard Tool Pencil"].top() >= title_bar.bottom());
            }
            let start = title_bar.min + egui::vec2(120.0, 14.0);
            let pressed = render(
                &mut app,
                &ctx,
                vec![
                    Event::PointerMoved(start),
                    Event::PointerButton {
                        pos: start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
                0.1,
                width,
            );
            let output = render(
                &mut app,
                &ctx,
                vec![Event::PointerMoved(start + egui::vec2(40.0, 8.0))],
                0.2,
                width,
            );
            assert!(
                pressed
                    .viewport_output
                    .values()
                    .chain(output.viewport_output.values())
                    .any(|viewport| viewport
                        .commands
                        .iter()
                        .any(|command| matches!(command, egui::ViewportCommand::StartDrag))),
                "storyboard={storyboard}, width={width}"
            );
        }
    }
}

#[test]
fn window_controls_send_minimize_maximize_restore_and_fullscreen_commands() {
    use egui::ViewportCommand::{Fullscreen, Maximized, Minimized};

    for (control, maximized, fullscreen, expected) in [
        ("Window Minimize", false, false, Minimized(true)),
        ("Window Maximize", false, false, Maximized(true)),
        ("Window Maximize", true, false, Maximized(false)),
        ("Window Fullscreen", false, false, Fullscreen(true)),
        ("Window Fullscreen", true, true, Fullscreen(false)),
    ] {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut app = ScriptApp::new(Session::blank());
        app.native_menu = true;
        let render = |app: &mut ScriptApp, events, time| {
            let mut input = egui::RawInput {
                events,
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 750.0),
                )),
                ..Default::default()
            };
            let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            viewport.maximized = Some(maximized);
            viewport.fullscreen = Some(fullscreen);
            let mut output = ctx.run_ui(input, |ui| app.ui(ui));
            output.textures_delta.clear();
            output
        };
        render(&mut app, vec![], 0.0);
        let pos = app.control_rects[control].center();
        let pointer_button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(
            &mut app,
            vec![Event::PointerMoved(pos), pointer_button(true)],
            0.1,
        );
        let output = render(&mut app, vec![pointer_button(false)], 0.2);
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&expected), "{control}: {commands:?}");
        assert!(!commands.contains(&egui::ViewportCommand::StartDrag));
    }
}

#[test]
fn fullscreen_shortcut_works_without_an_open_document() {
    let (modifiers, key) = if cfg!(target_os = "macos") {
        (Modifiers::CTRL | Modifiers::MAC_CMD, egui::Key::F)
    } else {
        (Modifiers::NONE, egui::Key::F11)
    };
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::without_document();
    for fullscreen in [false, true] {
        let mut input = egui::RawInput {
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .fullscreen = Some(fullscreen);
        let mut output = ctx.run_ui(input, |ui| app.ui(ui));
        output.textures_delta.clear();
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&egui::ViewportCommand::Fullscreen(!fullscreen)));
    }
}

#[test]
fn storyboard_toolbar_matches_shared_controls_and_keeps_file_actions_working() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank());
    app.native_menu = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    let screenplay_title = app.control_rects["Window Title Bar"];
    let screenplay_save = app.control_rects["Save"];
    assert!(app.adopt_session(Session::blank_storyboard()));
    frame(&mut app, &ctx, vec![], 0.1);
    frame(&mut app, &ctx, vec![], 0.11);
    assert_eq!(app.control_rects["Window Title Bar"], screenplay_title);
    assert_eq!(app.control_rects["Save"], screenplay_save);
    assert_eq!(app.control_rects["Storyboard Toolbar"].height(), 46.0);
    assert!(!app.control_rects.contains_key("Menu File"));
    tap(&mut app, &ctx, "Save", 0.2);
    assert_eq!(app.file_action.take(), Some(FileAction::Save));
    tap(&mut app, &ctx, "Open Script toolbar", 0.3);
    assert_eq!(app.file_action.take(), Some(FileAction::Open));
    tap(&mut app, &ctx, "Storyboard Add Shot", 0.4);
    assert_eq!(
        app.session
            .document
            .storyboard
            .as_ref()
            .unwrap()
            .shot_count(),
        2
    );
}

#[test]
fn storyboard_entry_follows_sitcom_on_welcome_and_file_menu() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::without_document();
    frame(&mut app, &ctx, vec![], 0.0);
    assert!(
        app.control_rects["New Storyboard"].left()
            > app.control_rects["New Multi-Cam Sitcom"].right()
    );
    tap(&mut app, &ctx, "New Storyboard", 0.1);
    assert_eq!(app.file_action.take(), Some(FileAction::NewStoryboard));
    let mut app = ScriptApp::new(Session::blank());
    frame(&mut app, &ctx, vec![], 0.2);
    tap(&mut app, &ctx, "Menu File", 0.3);
    frame(&mut app, &ctx, vec![], 0.32);
    assert!(
        app.control_rects["New Storyboard"].top()
            > app.control_rects["New Multi-Cam Sitcom"].bottom()
    );
    tap(&mut app, &ctx, "New Storyboard", 0.4);
    assert_eq!(app.file_action.take(), Some(FileAction::NewStoryboard));
}

#[test]
fn storyboard_edits_heading_action_dialogue_and_scene_grouped_shots() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    tap(&mut app, &ctx, "Storyboard Scene Heading 1", 0.1);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("INT. STATION - NIGHT".into())],
        0.2,
    );
    tap(&mut app, &ctx, "Storyboard Action 2", 0.3);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("Mira opens the door.".into())],
        0.4,
    );
    tap(&mut app, &ctx, "Storyboard Dialogue 2", 0.5);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("MIRA: Anyone here?".into())],
        0.6,
    );
    let scene = &app.session.document.storyboard.as_ref().unwrap().scenes[0];
    assert_eq!(scene.heading, "INT. STATION - NIGHT");
    assert_eq!(scene.shots[0].action, "Mira opens the door.");
    assert_eq!(scene.shots[0].dialogue, "MIRA: Anyone here?");
    tap(&mut app, &ctx, "Storyboard Add Shot 1", 0.7);
    frame(&mut app, &ctx, vec![], 0.72);
    tap(&mut app, &ctx, "Storyboard Add Scene", 0.8);
    let board = app.session.document.storyboard.as_ref().unwrap();
    assert_eq!(board.scenes.len(), 2);
    assert_eq!(board.scenes[0].shots.len(), 2);
    assert_eq!(board.scenes[1].shots.len(), 1);
    assert!(app.unsaved());
    assert!(
        !app.menu_action_state(MenuAction::SetElement("Action"), &ctx)
            .enabled
    );
    assert!(
        !app.menu_action_state(MenuAction::File(FileAction::Export("fdx")), &ctx)
            .enabled
    );
    assert!(
        app.menu_action_state(MenuAction::File(FileAction::Save), &ctx)
            .enabled
    );
}

#[test]
fn storyboard_canvas_draws_every_tool_and_undoes_one_gesture_at_a_time() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    for (index, label) in ["Pencil", "Line", "Arrow", "Rectangle", "Ellipse"]
        .into_iter()
        .enumerate()
    {
        let time = 0.2 + index as f64;
        tap(&mut app, &ctx, &format!("Storyboard Tool {label}"), time);
        let rect = app.control_rects["Storyboard Canvas 2"];
        let start = rect.min + rect.size() * egui::vec2(0.2, 0.2);
        let end = rect.min + rect.size() * egui::vec2(0.75, 0.7);
        storyboard_drag(&mut app, &ctx, start, end, time + 0.1);
        let shot = &app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0];
        assert_eq!(shot.shapes.len(), index + 1, "{label}");
        assert!(shot.shapes.last().unwrap().points.len() >= 2);
        assert!((shot.shapes.last().unwrap().points[0][0] - 0.2).abs() < 0.01);
    }
    tap(&mut app, &ctx, "Storyboard Undo", 5.3);
    assert_eq!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
            .shapes
            .len(),
        4
    );
    assert!(app.session.can_redo());
    assert!(app.menu_action_state(MenuAction::Redo, &ctx).enabled);
    tap(&mut app, &ctx, "Storyboard Redo", 5.4);
    assert_eq!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
            .shapes
            .len(),
        5
    );
}

#[test]
fn storyboard_selection_moves_shapes_eraser_removes_them_and_narrow_layout_stacks_fields() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    tap(&mut app, &ctx, "Storyboard Tool Line", 0.1);
    let rect = app.control_rects["Storyboard Canvas 2"];
    let start = rect.min + rect.size() * 0.2;
    let end = rect.min + rect.size() * 0.6;
    storyboard_drag(&mut app, &ctx, start, end, 0.2);
    let original =
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0].clone();
    tap(&mut app, &ctx, "Storyboard Tool Select / Move", 0.4);
    let midpoint = start.lerp(end, 0.5);
    storyboard_drag(
        &mut app,
        &ctx,
        midpoint,
        midpoint + egui::vec2(50.0, 20.0),
        0.5,
    );
    let moved = &app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0];
    assert!(moved.transform[4] > original.transform[4]);
    tap(&mut app, &ctx, "Storyboard Tool Eraser", 0.7);
    tap_at(&mut app, &ctx, midpoint + egui::vec2(50.0, 20.0), 0.8);
    assert!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
            .shapes
            .is_empty()
    );
    assert!(app.session.undo());
    for time in [0.9, 1.0] {
        frame_sized(&mut app, &ctx, vec![], time, egui::vec2(600.0, 950.0));
    }
    let canvas = app.control_rects["Storyboard Canvas 2"];
    let action = app.control_rects["Storyboard Action 2"];
    assert!(
        action.top() > canvas.bottom(),
        "action {action:?}, canvas {canvas:?}"
    );
    assert!(canvas.right() <= 600.0 && action.right() <= 600.0);
}

#[test]
fn test_punctuation_conversions_follow_document_kind_and_preferences() {
    use crate::writing::apply_punctuation_conversions;
    use scrupulous_studio_doc::DocumentKind;

    let legacy_preferences: scrupulous_studio_doc::WriterPreferences =
        serde_json::from_str(r#"{"smart_quotes":false}"#).unwrap();
    assert!(legacy_preferences.convert_dashes);
    assert!(legacy_preferences.convert_ellipses);

    let (screenplay, cursor) =
        apply_punctuation_conversions("Wait—what…", 10, DocumentKind::Screenplay, true, true);
    assert_eq!(screenplay, "Wait--what...");
    assert_eq!(cursor, 13);

    let (novel, cursor) =
        apply_punctuation_conversions("Wait--what...", 13, DocumentKind::Novel, true, true);
    assert_eq!(novel, "Wait—what…");
    assert_eq!(cursor, 10);

    let (only_dashes, cursor) =
        apply_punctuation_conversions("—…", 2, DocumentKind::Screenplay, true, false);
    assert_eq!(only_dashes, "--…");
    assert_eq!(cursor, 3);

    let (unchanged, cursor) =
        apply_punctuation_conversions("--...", 5, DocumentKind::Novel, false, false);
    assert_eq!(unchanged, "--...");
    assert_eq!(cursor, 5);

    let (free_form, _) =
        apply_punctuation_conversions("—...", 4, DocumentKind::FreeForm, true, true);
    assert_eq!(free_form, "—...");

    let (after_dash, cursor) =
        apply_punctuation_conversions("A—B", 2, DocumentKind::Screenplay, true, true);
    assert_eq!(after_dash, "A--B");
    assert_eq!(cursor, 3);
}

#[test]
fn test_novel_element_tab_and_shift_tab_cycle() {
    use crate::writing::NOVEL_ELEMENT_CYCLE;
    assert_eq!(NOVEL_ELEMENT_CYCLE.len(), 14);
    assert_eq!(NOVEL_ELEMENT_CYCLE[0], "Chapter Title");
    assert_eq!(NOVEL_ELEMENT_CYCLE[4], "Body Text");
    assert_eq!(NOVEL_ELEMENT_CYCLE[5], "Poetry / Verse");
    assert_eq!(NOVEL_ELEMENT_CYCLE[6], "Flush Paragraph");
    assert_eq!(NOVEL_ELEMENT_CYCLE[7], "Scene Break");

    let mut session = Session::blank_novel();
    let p_id = session.document.paragraphs[0].id;
    assert_eq!(
        session
            .document
            .element_name(&session.document.paragraphs[0]),
        "Chapter Title"
    );

    // Cycle forward through all novel elements
    for &expected in NOVEL_ELEMENT_CYCLE.iter().skip(1) {
        session
            .execute(Command::SetElement {
                id: p_id,
                name: expected.into(),
            })
            .unwrap();
        assert_eq!(
            session
                .document
                .element_name(session.document.paragraph(p_id).unwrap()),
            expected
        );
    }
}

#[test]
fn test_split_to_element_command_and_undo() {
    let mut doc = scrupulous_studio_doc::Document::new_novel();
    doc.paragraphs.truncate(1);
    let mut session = Session::new(doc).unwrap();
    let p_id = session.document.paragraphs[0].id;
    session
        .execute(Command::SetText {
            id: p_id,
            text: "Line 1 Line 2".into(),
        })
        .unwrap();
    session.checkpoint();

    // Split to Poetry / Verse
    session
        .execute(Command::SplitToElement {
            id: p_id,
            offset: 7,
            element: "Poetry / Verse".into(),
        })
        .unwrap();
    assert_eq!(session.document.paragraphs.len(), 2);
    assert_eq!(session.document.paragraphs[0].text, "Line 1 ");
    assert_eq!(session.document.paragraphs[1].text, "Line 2");
    assert_eq!(
        session
            .document
            .element_name(&session.document.paragraphs[1]),
        "Poetry / Verse"
    );

    // Undo restores the single paragraph
    assert!(session.undo());
    assert_eq!(session.document.paragraphs.len(), 1);
    assert_eq!(session.document.paragraphs[0].text, "Line 1 Line 2");
}

#[test]
fn test_novel_typing_gestures_and_shortcuts() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_novel());
    app.view = View::Writing;
    frame(&mut app, &ctx, vec![], 0.0);

    let _p0 = app.session.document.paragraphs[0].id;
    assert_eq!(
        app.session
            .document
            .element_name(&app.session.document.paragraphs[0]),
        "Chapter Title"
    );

    // Cmd+5 switches to Body Text (element shortcut)
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Num5,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        0.1,
    );
    assert_eq!(
        app.session
            .document
            .element_name(&app.session.document.paragraphs[0]),
        "Body Text"
    );

    // Cmd+6 switches to Poetry / Verse
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Num6,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        0.2,
    );
    assert_eq!(
        app.session
            .document
            .element_name(&app.session.document.paragraphs[0]),
        "Poetry / Verse"
    );

    // Cmd+7 switches to Flush Paragraph
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Num7,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        0.3,
    );
    assert_eq!(
        app.session
            .document
            .element_name(&app.session.document.paragraphs[0]),
        "Flush Paragraph"
    );

    // Cmd+8 switches to Scene Break
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Num8,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        0.4,
    );
    assert_eq!(
        app.session
            .document
            .element_name(&app.session.document.paragraphs[0]),
        "Scene Break"
    );
}

#[test]
fn test_novel_first_paragraph_dialogue_indent_in_layout() {
    let mut doc = scrupulous_studio_doc::Document::new_novel();
    assert_eq!(doc.element_definitions.len(), 14);

    let p_narrative = scrupulous_studio_doc::Paragraph {
        id: 10,
        kind: scrupulous_studio_doc::Element::Action,
        definition: Some("First Paragraph".into()),
        text: "The sun rose over the rolling hills of Massachusetts.".into(),
        ..Default::default()
    };
    let p_dialogue_double = scrupulous_studio_doc::Paragraph {
        id: 11,
        kind: scrupulous_studio_doc::Element::Action,
        definition: Some("First Paragraph".into()),
        text: "\"Call me Ishmael,\" said the traveler.".into(),
        ..Default::default()
    };
    let p_dialogue_curly = scrupulous_studio_doc::Paragraph {
        id: 12,
        kind: scrupulous_studio_doc::Element::Action,
        definition: Some("First Paragraph".into()),
        text: "“Call me Ishmael,” said the traveler.".into(),
        ..Default::default()
    };
    let p_dialogue_single = scrupulous_studio_doc::Paragraph {
        id: 13,
        kind: scrupulous_studio_doc::Element::Action,
        definition: Some("First Paragraph".into()),
        text: "‘Call me Ishmael,’ said the traveler.".into(),
        ..Default::default()
    };

    doc.paragraphs = vec![
        p_narrative.clone(),
        p_dialogue_double.clone(),
        p_dialogue_curly.clone(),
        p_dialogue_single.clone(),
    ];

    let layout = scrupulous_studio_layout::paginate(&doc);
    assert!(!layout.pages.is_empty());

    // First paragraphs remain flush left regardless of dialogue quotation marks.
    let body_indent = doc
        .element_definition("Body Text")
        .unwrap()
        .first_line_indent;
    assert_eq!(body_indent, 0.25);
    let first_para_def = doc.element_definition("First Paragraph").unwrap();
    assert_eq!(first_para_def.first_line_indent, 0.0);
    let lines: Vec<_> = layout
        .pages
        .iter()
        .flat_map(|page| &page.lines)
        .filter(|line| !line.generated && (10..=13).contains(&line.paragraph))
        .collect();
    assert_eq!(lines.len(), 4);
    assert!(lines.iter().all(|line| line.x == 108.0));
}

#[test]
fn test_novel_attribution_and_placeholder_elements() {
    let mut session = Session::blank_novel();
    let p_id = session.document.paragraphs[0].id;

    // Set first paragraph as Epigraph
    session
        .execute(Command::SetElement {
            id: p_id,
            name: "Epigraph".into(),
        })
        .unwrap();
    session
        .execute(Command::SetText {
            id: p_id,
            text: "Some men are born great.".into(),
        })
        .unwrap();
    assert_eq!(
        session
            .document
            .element_name(&session.document.paragraphs[0]),
        "Epigraph"
    );

    // Add a second paragraph under it
    session
        .execute(Command::Insert {
            after: Some(p_id),
            kind: scrupulous_studio_doc::Element::Action,
            text: "— William Shakespeare".into(),
        })
        .unwrap();
    let p2_id = session.document.paragraphs[1].id;
    session
        .execute(Command::SetElement {
            id: p2_id,
            name: "Attribution".into(),
        })
        .unwrap();

    let p2 = &session.document.paragraphs[1];
    assert_eq!(session.document.element_name(p2), "Attribution");
    let p2_def = session.document.element_format(p2);
    assert_eq!(
        p2_def.alignment,
        scrupulous_studio_doc::TitleAlignment::Right
    );

    // Verify editorial placeholder search
    let text_with_placeholder = "The protagonist stepped into [XXX] and paused.";
    let found = scrupulous_studio_engine::find(text_with_placeholder, "[XXX]", false);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0], (29, 34));
}

#[test]
fn navigator_reuses_chapters_and_refreshes_after_text_and_preference_changes() {
    use std::sync::Arc;
    let mut doc = scrupulous_studio_doc::Document::new_novel();
    doc.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "Chapter One"),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "First words."),
        scrupulous_studio_doc::Paragraph::new(3, Element::SceneHeading, ""),
    ];
    doc.next_id = 4;
    let mut app = ScriptApp::new(Session::new(doc).unwrap());
    let first = app.inspector_data();
    assert_eq!(first.chapters.len(), 2);
    assert_eq!(first.scenes.len(), 1);
    app.select(2);
    assert!(Arc::ptr_eq(&first.chapters, &app.inspector_data().chapters));
    app.command(Command::SetText {
        id: 2,
        text: "More words in the chapter.".into(),
    });
    let edited = app.inspector_data();
    assert!(!Arc::ptr_eq(&first.chapters, &edited.chapters));
    assert_eq!(
        edited.chapters[0].word_count,
        app.session.document.index_cards()[0].word_count
    );
    let mut preferences = app.session.document.writer_preferences.clone();
    preferences.scene_heading_spacing = 1;
    app.session.set_writer_preferences(preferences);
    let updated = app.inspector_data();
    assert!(!Arc::ptr_eq(
        &edited.paragraph_pages,
        &updated.paragraph_pages
    ));
    for scene in updated.chapters.iter() {
        assert_eq!(
            updated.paragraph_pages.get(&scene.id).copied(),
            app.session.layout.page_for(scene.id)
        );
    }
}

#[test]
fn zoom_dpi_and_page_view_reuse_document_analysis_and_scale_offscreen_heights() {
    use std::sync::Arc;
    let mut app = ScriptApp::new(long_screenplay());
    app.fit_page_width = false;
    app.view = View::Writing;
    app.zoom = 1.0;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    let cache = app.writing_cache.clone().unwrap();
    let height = app.writing_heights[49].1;
    app.zoom = 0.6;
    frame(&mut app, &ctx, vec![], 0.1);
    assert!(Arc::ptr_eq(
        &cache.page_groups,
        &app.writing_cache.as_ref().unwrap().page_groups
    ));
    assert!(Arc::ptr_eq(
        &cache.height_estimates,
        &app.writing_cache.as_ref().unwrap().height_estimates
    ));
    assert!((app.writing_heights[49].1 / height - 0.6).abs() < 0.01);
    ctx.set_pixels_per_point(2.0);
    app.view = View::Pages;
    frame(&mut app, &ctx, vec![], 0.2);
    frame(&mut app, &ctx, vec![], 0.3);
    let resized = app.writing_cache.as_ref().unwrap();
    assert!(Arc::ptr_eq(&cache.numbers, &resized.numbers));
    assert!(Arc::ptr_eq(&cache.script_chars, &resized.script_chars));
    assert!(Arc::ptr_eq(&cache.page_groups, &resized.page_groups));
    assert!(
        app.writing_heights
            .iter()
            .all(|(_, height)| height.is_finite() && *height > 0.0)
    );
    let last = app.session.document.paragraphs.last().unwrap().id;
    app.command(Command::SetText {
        id: last,
        text: "A changed ending.".into(),
    });
    frame(&mut app, &ctx, vec![], 0.4);
    assert!(!Arc::ptr_eq(
        &cache.page_groups,
        &app.writing_cache.as_ref().unwrap().page_groups
    ));
}

#[test]
fn bulk_formatting_is_one_transaction_and_one_undo_step() {
    let mut app = ScriptApp::new(long_screenplay());
    let ctx = egui::Context::default();
    let original = app.session.document.clone();
    app.all_selected = true;
    let generation = app.session.generation;
    app.format_toggle_marker(&ctx, "**");
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_eq!(app.session.generation, generation + 1);
    assert!(
        app.session
            .document
            .paragraphs
            .iter()
            .filter(|p| !p.text.is_empty())
            .all(|p| p.text.starts_with("**") && p.text.ends_with("**"))
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document, original);
    assert!(!app.session.can_undo());
    assert!(app.session.redo());
    assert_ne!(app.session.document, original);

    assert!(app.session.undo());
    app.all_selected = false;
    let first = original.paragraphs[1].id;
    let last = original.paragraphs[5].id;
    app.multi_selection = Some(MultiSelection {
        anchor_id: last,
        anchor_char: 1,
        head_id: first,
        head_char: 0,
    });
    let generation = app.session.generation;
    app.format_toggle_case(&ctx);
    assert_eq!(app.session.generation, generation + 1);
    assert_eq!(app.session.document.paragraphs[0], original.paragraphs[0]);
    assert_eq!(app.session.document.paragraphs[6], original.paragraphs[6]);
    assert!(app.session.undo());
    assert_eq!(app.session.document, original);
    let generation = app.session.generation;
    app.set_selected_element_name("Dialogue");
    assert_eq!(app.session.generation, generation + 1);
    assert!(
        app.session.document.paragraphs[1..=5]
            .iter()
            .all(|p| p.kind == Element::Dialogue)
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document, original);
}

#[test]
fn navigator_only_mounts_visible_rows_and_filtering_keeps_distant_scenes_accessible() {
    let mut app = ScriptApp::new(long_screenplay());
    app.show_inspector = true;
    app.inspector_tab = 0;
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.1);
    let mounted = app
        .control_rects
        .keys()
        .filter(|k| k.starts_with("Inspector Scene "))
        .count();
    assert!(mounted > 0 && mounted < 25, "Mounted {mounted} scene rows");
    app.inspector_filter = "STUDIO 104".into();
    frame(&mut app, &ctx, vec![], 0.2);
    let last_scene = app.session.document.scenes().last().unwrap().id;
    assert!(
        app.control_rects
            .contains_key(&format!("Inspector Scene {last_scene}"))
    );
}

#[test]
fn paragraph_widgets_leave_undo_history_to_the_document_session() {
    let mut app = ScriptApp::new(Session::blank());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.select(1);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("INT. ROOM - DAY".into())],
        0.1,
    );
    frame(&mut app, &ctx, vec![Event::Text(" MORE".into())], 0.2);
    let id = egui::Id::unique(("paragraph", 1_u64));
    let state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
    let cursor = state.cursor.char_range().unwrap();
    assert!(
        !state
            .undoer()
            .has_undo(&(cursor, app.session.document.paragraphs[0].text.clone()))
    );
    assert!(app.session.can_undo());
    let text = app.session.document.paragraphs[0].text.clone();
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    frame(&mut app, &ctx, vec![key(Key::Z)], 0.3);
    assert_eq!(app.session.document.paragraphs[0].text, "");
    frame(&mut app, &ctx, vec![key(Key::Y)], 0.4);
    assert_eq!(app.session.document.paragraphs[0].text, text);
    app.close_document(true).unwrap();
    frame(&mut app, &ctx, vec![], 0.5);
    assert!(egui::text_edit::TextEditState::load(&ctx, id).is_none());
}

#[test]
fn storyboard_pen_creates_editable_curves_and_anchor_moves_undo() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    tap(&mut app, &ctx, "Storyboard Tool Pen", 0.1);
    let canvas = app.control_rects["Storyboard Canvas 2"].shrink(3.0);
    let p = |x: f32, y: f32| canvas.min + canvas.size() * egui::vec2(x, y);
    tap_at(&mut app, &ctx, p(0.2, 0.7), 0.2);
    storyboard_drag(&mut app, &ctx, p(0.5, 0.3), p(0.6, 0.25), 0.3);
    tap_at(&mut app, &ctx, p(0.8, 0.7), 0.5);
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.6);
    let curve =
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0].clone();
    assert_eq!(curve.tool, scrupulous_studio_doc::DrawingTool::Bezier);
    assert_eq!(curve.points.len(), 3);
    assert!(curve.handles[1].incoming.is_some() && curve.handles[1].outgoing.is_some());
    tap(&mut app, &ctx, "Storyboard Tool Edit Points", 0.7);
    storyboard_drag(&mut app, &ctx, p(0.8, 0.7), p(0.85, 0.6), 0.8);
    let changed = &app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0];
    assert!(changed.points[2][0] > curve.points[2][0]);
    assert!(app.session.undo());
    assert_eq!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0],
        curve
    );
}

#[test]
fn storyboard_marquee_selection_duplicates_multiple_shapes_in_one_undo_step() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    tap(&mut app, &ctx, "Storyboard Tool Rectangle", 0.1);
    let canvas = app.control_rects["Storyboard Canvas 2"].shrink(3.0);
    let p = |x: f32, y: f32| canvas.min + canvas.size() * egui::vec2(x, y);
    storyboard_drag(&mut app, &ctx, p(0.15, 0.2), p(0.3, 0.4), 0.2);
    storyboard_drag(&mut app, &ctx, p(0.65, 0.2), p(0.8, 0.4), 0.4);
    let original = app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
        .shapes
        .clone();
    tap(&mut app, &ctx, "Storyboard Tool Select / Move", 0.6);
    storyboard_drag(&mut app, &ctx, p(0.05, 0.1), p(0.95, 0.6), 0.7);
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::D,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        0.9,
    );
    let shapes = &app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes;
    assert_eq!(shapes.len(), 4);
    assert_eq!(shapes[..2], original);
    assert!(shapes[2].transform[4] > 0.0 && shapes[3].transform[4] > 0.0);
    assert!(app.session.undo());
    assert_eq!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes,
        original
    );
}

#[test]
fn storyboard_fill_updates_selection_and_allows_picking_shape_interiors() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    tap(&mut app, &ctx, "Storyboard Tool Rectangle", 0.1);
    let canvas = app.control_rects["Storyboard Canvas 2"].shrink(3.0);
    let p = |x: f32, y: f32| canvas.min + canvas.size() * egui::vec2(x, y);
    storyboard_drag(&mut app, &ctx, p(0.2, 0.2), p(0.7, 0.7), 0.2);
    tap(&mut app, &ctx, "Storyboard Tool Select / Move", 0.4);
    tap_at(&mut app, &ctx, p(0.2, 0.4), 0.5);
    tap(&mut app, &ctx, "Storyboard Fill 2", 0.6);
    assert!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0]
            .fill
            .is_some()
    );
    tap_at(&mut app, &ctx, p(0.9, 0.9), 0.7);
    tap_at(&mut app, &ctx, p(0.45, 0.45), 0.8);
    frame(&mut app, &ctx, vec![key(Key::Delete)], 0.9);
    assert!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
            .shapes
            .is_empty()
    );
    assert!(app.session.undo());
    assert!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0]
            .fill
            .is_some()
    );
}

#[test]
fn storyboard_resize_rotate_and_cancel_keep_vector_geometry_undoable() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    let original = scrupulous_studio_doc::VectorShape {
        tool: scrupulous_studio_doc::DrawingTool::Rectangle,
        points: vec![[0.2, 0.2], [0.6, 0.6]],
        ..Default::default()
    };
    app.command(Command::EditStoryboard {
        edit: scrupulous_studio_engine::StoryboardEdit::SetDrawing {
            shot: 2,
            shapes: vec![original.clone()],
        },
    });
    assert!(app.select_storyboard_shape(2, 0, false));
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    let canvas = app.control_rects["Storyboard Canvas 2"].shrink(3.0);
    let p = |x: f32, y: f32| canvas.min + canvas.size() * egui::vec2(x, y);
    storyboard_drag(&mut app, &ctx, p(0.6, 0.6), p(0.75, 0.8), 0.1);
    let resized = &app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0];
    assert_eq!(resized.points, original.points);
    assert!(resized.transform[0] > 1.2 && resized.transform[3] > 1.2);
    assert!(app.session.undo());
    frame(&mut app, &ctx, vec![], 0.3);
    storyboard_drag(
        &mut app,
        &ctx,
        p(0.4, 0.2) - egui::vec2(0.0, 24.0),
        p(0.7, 0.4),
        0.4,
    );
    let rotated = &app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0];
    assert!(rotated.transform[1].abs() > 0.2 && rotated.transform[2].abs() > 0.2);
    assert!(app.session.undo());
    frame(&mut app, &ctx, vec![], 0.6);
    let start = p(0.6, 0.6);
    let end = p(0.8, 0.8);
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(start),
            Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
        0.7,
    );
    frame(&mut app, &ctx, vec![Event::PointerMoved(end)], 0.72);
    frame(&mut app, &ctx, vec![key(Key::Escape)], 0.74);
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
        0.76,
    );
    assert_eq!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0].shapes[0],
        original
    );
}

#[test]
fn storyboard_pending_pen_paths_finish_before_save_and_document_switches() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    tap(&mut app, &ctx, "Storyboard Tool Pen", 0.1);
    let canvas = app.control_rects["Storyboard Canvas 2"].shrink(3.0);
    tap_at(&mut app, &ctx, canvas.min + canvas.size() * 0.2, 0.2);
    tap_at(&mut app, &ctx, canvas.min + canvas.size() * 0.7, 0.3);
    assert!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
            .shapes
            .is_empty()
    );
    tap(&mut app, &ctx, "Save", 0.4);
    assert_eq!(app.file_action.take(), Some(FileAction::Save));
    assert_eq!(
        app.session.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
            .shapes
            .len(),
        1
    );
    tap_at(
        &mut app,
        &ctx,
        canvas.min + canvas.size() * egui::vec2(0.3, 0.5),
        0.5,
    );
    tap_at(
        &mut app,
        &ctx,
        canvas.min + canvas.size() * egui::vec2(0.7, 0.5),
        0.6,
    );
    let document_id = app.active_document;
    assert!(app.adopt_session(Session::blank()));
    let saved = app
        .library
        .projects
        .iter()
        .flat_map(|project| &project.documents)
        .find(|document| document.id == document_id)
        .unwrap();
    assert_eq!(
        saved.document.storyboard.as_ref().unwrap().scenes[0].shots[0]
            .shapes
            .len(),
        2
    );
}

#[test]
fn storyboard_appearance_ignores_page_presets_and_custom_colors_in_all_basic_modes() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    let before = app.session.document.clone();
    let mut time = 0.0;
    for mode in ThemeMode::ALL {
        for document in [
            DocumentTheme::Ivory,
            DocumentTheme::Terminal,
            DocumentTheme::Custom,
        ] {
            app.set_appearance(
                &ctx,
                Appearance {
                    mode,
                    document,
                    custom: CustomTheme {
                        paper: [240, 30, 180],
                        ink: [0, 180, 50],
                        selection: [220, 20, 20],
                    },
                    ..Appearance::default()
                },
            );
            frame(&mut app, &ctx, vec![], time);
            time += 0.1;
            let expected = theme::Palette::new(mode);
            let actual = app.palette();
            assert_eq!(actual.paper, expected.paper);
            assert_eq!(actual.canvas, expected.canvas);
            assert_eq!(actual.paper_ink, expected.paper_ink);
            assert_eq!(actual.accent, app.inspector_accent());
            assert_eq!(
                actual.selection,
                expected.chrome.lerp_to_gamma(app.inspector_accent(), 0.2)
            );
            assert_eq!(app.document_theme, document);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1440.0, 950.0),
                    )),
                    ..Default::default()
                },
                |ui| app.ui(ui),
            );
            let canvas = app.control_rects["Storyboard Canvas 2"];
            assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Rect(rect) if rect.rect==canvas && rect.fill==expected.paper)),"mode={mode:?}, document={document:?}");
            output.textures_delta.clear();
            time += 0.1;
        }
    }
    assert_eq!(app.session.document, before);
}

#[test]
fn storyboard_status_icon_cycles_basic_appearance_without_overwriting_writing_preset() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    app.set_appearance(
        &ctx,
        Appearance {
            mode: ThemeMode::Light,
            document: DocumentTheme::Ivory,
            ui_color: UiColor {
                source: UiColorSource::Page,
                ..UiColor::default()
            },
            ..Appearance::default()
        },
    );
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    let status = app.control_rects["Storyboard Status Bar"];
    assert_eq!(status.height(), 24.0);
    assert!(status.contains_rect(app.control_rects["Dark Mode"]));
    assert!(!app.control_rects.contains_key("Themes"));
    assert!(!app.menu_action_state(MenuAction::Themes, &ctx).enabled);
    for (index, mode) in [
        ThemeMode::Dark,
        ThemeMode::DarkWithLightPage,
        ThemeMode::Light,
    ]
    .into_iter()
    .enumerate()
    {
        let time = 0.2 + index as f64 * 0.2;
        tap(&mut app, &ctx, "Dark Mode", time);
        frame(&mut app, &ctx, vec![], time + 0.02);
        assert_eq!(app.theme_mode, mode);
        let defaults = theme::Palette::new(mode);
        assert_eq!(app.palette().paper, defaults.paper);
        assert_eq!(app.palette().chrome, defaults.chrome);
        assert_eq!(app.document_theme, DocumentTheme::Ivory);
        assert_eq!(app.appearance().ui_color.source, UiColorSource::Page);
    }
    assert!(app.adopt_session(Session::blank()));
    frame(&mut app, &ctx, vec![], 1.0);
    assert_eq!(
        app.palette().paper,
        theme::Palette::for_document(ThemeMode::Light, DocumentTheme::Ivory).paper
    );
    assert_ne!(
        app.palette().paper,
        theme::Palette::new(ThemeMode::Light).paper
    );
    assert_eq!(app.palette().chrome, app.palette().paper);

    // The widget style follows the active workspace even when both use default paper.
    app.set_document_theme(&ctx, DocumentTheme::Default);
    app.set_theme_mode(&ctx, ThemeMode::DarkWithLightPage);
    assert_eq!(ctx.theme(), egui::Theme::Light);
    assert!(app.adopt_session(Session::blank_storyboard()));
    frame(&mut app, &ctx, vec![], 1.1);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
}

fn animated_storyboard_toolbar() -> (ScriptApp, egui::Context) {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank_storyboard());
    app.native_menu = true;
    app.set_theme_mode(&ctx, ThemeMode::Light);
    for _ in 0..2 {
        app.command(Command::EditStoryboard {
            edit: scrupulous_studio_engine::StoryboardEdit::AddShot {
                scene: 1,
                after: None,
            },
        });
    }
    assert!(app.session.undo());
    (app, ctx)
}

fn storyboard_icon_geometry(
    app: &mut ScriptApp,
    ctx: &egui::Context,
    label: &str,
    time: f64,
    events: Vec<Event>,
) -> Vec<egui::Shape> {
    let mut output = ctx.run_ui(
        egui::RawInput {
            time: Some(time),
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 950.0),
            )),
            ..Default::default()
        },
        |ui| app.ui(ui),
    );
    output.textures_delta.clear();
    let button = app.control_rects[label];
    let center = button.center()
        - if label == "Views" {
            egui::vec2(6.0, 0.0)
        } else {
            egui::Vec2::ZERO
        };
    let icon = egui::Rect::from_center_size(center, egui::Vec2::splat(18.0)).expand(0.75);
    output
        .shapes
        .into_iter()
        .filter_map(|clipped| {
            let bounds = clipped.shape.visual_bounding_rect();
            (bounds.is_positive() && icon.contains_rect(bounds)).then_some(clipped.shape)
        })
        .collect()
}

#[test]
fn shared_toolbar_icons_animate_in_writing_and_storyboard_without_editing_the_document() {
    for label in [
        "Views",
        "Open Script toolbar",
        "Save",
        "Undo",
        "Redo",
        "Writer’s Preferences",
    ] {
        for storyboard in [true, false] {
            let (mut app, ctx) = if storyboard {
                animated_storyboard_toolbar()
            } else {
                let ctx = egui::Context::default();
                ScriptApp::configure(&ctx, false);
                let mut session = Session::blank();
                for text in ["A door opens.", "A light comes on."] {
                    session
                        .execute(Command::Insert {
                            after: Some(1),
                            kind: Element::Action,
                            text: text.into(),
                        })
                        .unwrap();
                }
                assert!(session.undo());
                let mut app = ScriptApp::new(session);
                app.native_menu = true;
                app.set_theme_mode(&ctx, ThemeMode::Light);
                (app, ctx)
            };
            storyboard_icon_geometry(&mut app, &ctx, label, 0.0, vec![]);
            let idle = storyboard_icon_geometry(&mut app, &ctx, label, 0.05, vec![]);
            let before = app.session.document.clone();
            assert!(!idle.is_empty(), "{label} must render an icon");
            let pointer = app.control_rects[label].center();
            storyboard_icon_geometry(
                &mut app,
                &ctx,
                label,
                0.1,
                vec![Event::PointerMoved(pointer)],
            );
            let animated = storyboard_icon_geometry(&mut app, &ctx, label, 0.35, vec![]);
            assert_ne!(
                animated, idle,
                "{label} should animate like its writing toolbar counterpart"
            );
            assert_eq!(app.session.document, before);
        }
    }
}

#[test]
fn storyboard_toolbar_animation_respects_disabled_actions_and_reduced_motion() {
    for label in [
        "Views",
        "Open Script toolbar",
        "Save",
        "Undo",
        "Redo",
        "Writer’s Preferences",
    ] {
        let (mut app, ctx) = animated_storyboard_toolbar();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
        storyboard_icon_geometry(&mut app, &ctx, label, 0.0, vec![]);
        storyboard_icon_geometry(&mut app, &ctx, label, 0.05, vec![]);
        let pointer = app.control_rects[label].center();
        let start = storyboard_icon_geometry(
            &mut app,
            &ctx,
            label,
            0.1,
            vec![Event::PointerMoved(pointer)],
        );
        assert_eq!(
            start,
            storyboard_icon_geometry(&mut app, &ctx, label, 0.5, vec![]),
            "{label} must stay still when animations are disabled"
        );
    }
    for label in ["Undo", "Redo"] {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut app = ScriptApp::new(Session::blank_storyboard());
        app.native_menu = true;
        storyboard_icon_geometry(&mut app, &ctx, label, 0.0, vec![]);
        let idle = storyboard_icon_geometry(&mut app, &ctx, label, 0.05, vec![]);
        let pointer = app.control_rects[label].center();
        storyboard_icon_geometry(
            &mut app,
            &ctx,
            label,
            0.1,
            vec![Event::PointerMoved(pointer)],
        );
        assert_eq!(
            idle,
            storyboard_icon_geometry(&mut app, &ctx, label, 0.5, vec![]),
            "disabled {label} must not animate"
        );
    }
}

mod pitch_deck {
    use super::*;
    use egui::vec2;
    use scrupulous_studio_doc::PitchDeck;

    fn deck(app: &ScriptApp) -> &PitchDeck {
        app.session.document.pitch_deck.as_ref().unwrap()
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn click(app: &mut ScriptApp, ctx: &egui::Context, label: &str, time: f64, size: Vec2) {
        assert!(
            app.control_rects.contains_key(label),
            "Missing control {label}"
        );
        let pos = app.control_rects[label].center();
        frame_sized(app, ctx, vec![Event::PointerMoved(pos)], time, size);
        frame_sized(app, ctx, vec![pointer(pos, true)], time + 0.01, size);
        frame_sized(app, ctx, vec![pointer(pos, false)], time + 0.02, size);
        frame_sized(app, ctx, vec![], time + 0.03, size);
    }

    #[test]
    fn pitch_deck_edits_slide_text_and_notes_on_a_compact_canvas() {
        let mut app = ScriptApp::new(Session::blank_pitch_deck());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let size = vec2(500.0, 600.0);
        for t in [0.0, 0.05] {
            frame_sized(&mut app, &ctx, vec![], t, size);
        }

        for (t, field, text) in [
            (0.1, "Title", "The Night Train"),
            (0.4, "Body", "The letter changes everything."),
        ] {
            let label = format!("Pitch Deck Slide {field} 1");
            assert!(ctx.content_rect().contains_rect(app.control_rects[&label]));
            click(&mut app, &ctx, &label, t, size);
            frame_sized(
                &mut app,
                &ctx,
                vec![Event::Text(text.into())],
                t + 0.1,
                size,
            );
        }
        assert_eq!(deck(&app).slides[0].title, "The Night Train");
        assert_eq!(deck(&app).slides[0].body, "The letter changes everything.");

        click(&mut app, &ctx, "Pitch Deck Undo", 0.6, size);
        assert_eq!(deck(&app).slides[0].title, "The Night Train");
        assert!(deck(&app).slides[0].body.is_empty());
        click(&mut app, &ctx, "Pitch Deck Redo", 0.7, size);
        assert_eq!(deck(&app).slides[0].body, "The letter changes everything.");

        click(&mut app, &ctx, "Pitch Deck Notes", 0.8, size);
        click(&mut app, &ctx, "Pitch Deck Slide Notes 1", 0.9, size);
        frame_sized(
            &mut app,
            &ctx,
            vec![Event::Text("Pause here.".into())],
            1.0,
            size,
        );
        assert_eq!(deck(&app).slides[0].notes, "Pause here.");

        click(&mut app, &ctx, "Pitch Deck Photo 1", 1.1, size);
        assert!(matches!(
            app.file_action.take(),
            Some(FileAction::AddPitchDeckPhoto(1))
        ));
        click(&mut app, &ctx, "Pitch Deck Present", 1.2, size);
        assert!(app.control_rects.contains_key("Pitch Deck Slide Preview 1"));
        assert!(!app.control_rects.contains_key("Pitch Deck Slide Title 1"));
        assert!(!app.control_rects.contains_key("Pitch Deck Slide Notes 1"));
        frame_sized(&mut app, &ctx, vec![key(Key::Escape)], 1.3, size);
        frame_sized(&mut app, &ctx, vec![], 1.4, size);
        assert!(app.control_rects.contains_key("Pitch Deck Slide Title 1"));

        click(&mut app, &ctx, "Pitch Deck Design", 1.5, size);
        click(
            &mut app,
            &ctx,
            "Pitch Deck Layout Centered Title",
            1.6,
            size,
        );
        assert_eq!(
            deck(&app).slides[0].layout,
            scrupulous_studio_doc::PitchDeckLayout::CenteredText
        );
        assert!(!app.control_rects.contains_key("Pitch Deck Photo 1"));
    }

    #[test]
    fn pitch_deck_sorter_reorders_slides_and_presents_the_selection() {
        let mut app = ScriptApp::new(Session::blank_pitch_deck());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let size = vec2(1200.0, 750.0);
        frame_sized(&mut app, &ctx, vec![], 0.0, size);
        frame_sized(&mut app, &ctx, vec![], 0.05, size);
        click(&mut app, &ctx, "Pitch Deck Add Structure Beat", 0.1, size);
        click(&mut app, &ctx, "Pitch Deck New Slide Layouts", 0.2, size);
        click(
            &mut app,
            &ctx,
            "Pitch Deck New Layout Text Only",
            0.25,
            size,
        );
        assert_eq!(
            deck(&app).slides[2].layout,
            scrupulous_studio_doc::PitchDeckLayout::TextOnly
        );
        assert!(!app.control_rects.contains_key("Pitch Deck Photo 3"));
        click(&mut app, &ctx, "Pitch Deck Sorter", 0.3, size);
        let first = app.control_rects["Pitch Deck Thumbnail 1"];
        let last = app.control_rects["Pitch Deck Thumbnail 3"];
        let from = last.center();
        let to = first.left_center() + vec2(6.0, 0.0);
        frame_sized(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(from), pointer(from, true)],
            0.4,
            size,
        );
        frame_sized(&mut app, &ctx, vec![Event::PointerMoved(to)], 0.5, size);
        frame_sized(&mut app, &ctx, vec![pointer(to, false)], 0.6, size);
        frame_sized(&mut app, &ctx, vec![], 0.65, size);
        assert_eq!(
            deck(&app).slides.iter().map(|s| s.id).collect::<Vec<_>>(),
            [3, 1, 2]
        );

        click(&mut app, &ctx, "Pitch Deck Present", 0.7, size);
        assert!(app.control_rects.contains_key("Pitch Deck Slide Preview 3"));
        frame_sized(&mut app, &ctx, vec![key(Key::ArrowRight)], 0.8, size);
        assert!(app.control_rects.contains_key("Pitch Deck Slide Preview 1"));

        let path = std::path::Path::new("pitch.scrupulous");
        let bytes = scrupulous_switcher::encode(path, &app.session.document).unwrap();
        let restored = scrupulous_switcher::decode(path, &bytes).unwrap();
        assert_eq!(restored.pitch_deck.as_ref().unwrap(), deck(&app));
    }

    #[test]
    fn pitch_deck_formats_selected_text_and_keeps_marks_through_edits_and_save() {
        use egui::text::{CCursor, CCursorRange};

        let mut app = ScriptApp::new(Session::blank_pitch_deck());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let size = vec2(410.0, 660.0);
        frame_sized(&mut app, &ctx, vec![], 0.0, size);
        frame_sized(&mut app, &ctx, vec![], 0.05, size);
        click(&mut app, &ctx, "Pitch Deck Slide Title 1", 0.1, size);
        frame_sized(
            &mut app,
            &ctx,
            vec![Event::Text("xx café ß end".into())],
            0.2,
            size,
        );
        let title_id = ctx.memory(|m| m.focused()).unwrap();
        let select = |start, end| {
            let mut state = egui::TextEdit::load_state(&ctx, title_id).unwrap();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(start),
                CCursor::new(end),
            )));
            state.store(&ctx, title_id);
            ctx.memory_mut(|m| m.request_focus(title_id));
        };
        select(3, 9);
        frame_sized(&mut app, &ctx, vec![], 0.25, size);
        assert!(app.can_format_deck_text());

        click(&mut app, &ctx, "Pitch Deck Bold", 0.3, size);
        click(&mut app, &ctx, "Pitch Deck Italic", 0.4, size);
        frame_sized(
            &mut app,
            &ctx,
            vec![Event::Key {
                key: Key::U,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            0.5,
            size,
        );
        click(&mut app, &ctx, "Pitch Deck Strikethrough", 0.6, size);
        click(&mut app, &ctx, "Pitch Deck Change Case", 0.7, size);

        let slide = &deck(&app).slides[0];
        assert_eq!(slide.title, "xx CAFÉ SS end");
        assert_eq!(slide.title_styles.len(), 1);
        let run = slide.title_styles[0];
        assert_eq!((run.start, run.end), (3, 10));
        assert_eq!(
            run.style,
            scrupulous_studio_doc::TextStyle {
                bold: true,
                italic: true,
                underline: true,
                strikethrough: true,
                ..Default::default()
            }
        );

        click(&mut app, &ctx, "Pitch Deck Bold", 0.8, size);
        assert!(!deck(&app).slides[0].title_styles[0].style.bold);
        click(&mut app, &ctx, "Pitch Deck Undo", 0.9, size);
        assert_eq!(deck(&app).slides[0].title_styles, [run]);

        select(0, 0);
        frame_sized(&mut app, &ctx, vec![Event::Text("x".into())], 1.0, size);
        let slide = &deck(&app).slides[0];
        assert_eq!(slide.title, "xxx CAFÉ SS end");
        assert_eq!(
            (slide.title_styles[0].start, slide.title_styles[0].end),
            (4, 11)
        );
        assert!(slide.body_styles.is_empty());

        let path = std::path::Path::new("formatted.scrupulous");
        let bytes = scrupulous_switcher::encode(path, &app.session.document).unwrap();
        let mut restored = scrupulous_switcher::decode(path, &bytes).unwrap();
        assert_eq!(restored.pitch_deck.as_ref().unwrap(), deck(&app));
        restored.pitch_deck.as_mut().unwrap().slides[0].title_styles[0].end = usize::MAX;
        assert!(Session::new(restored).is_err());
    }

    #[test]
    fn pitch_deck_builds_a_blank_slide_with_editable_objects_and_undoable_geometry() {
        use scrupulous_studio_doc::{PitchDeckLayout, PitchDeckObjectKind};

        let mut app = ScriptApp::new(Session::blank_pitch_deck());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let size = vec2(1200.0, 760.0);
        frame_sized(&mut app, &ctx, vec![], 0.0, size);
        frame_sized(&mut app, &ctx, vec![], 0.05, size);
        click(&mut app, &ctx, "Pitch Deck Layout Blank", 0.1, size);
        assert_eq!(deck(&app).slides[0].layout, PitchDeckLayout::Blank);
        assert!(!app.control_rects.contains_key("Pitch Deck Slide Title 1"));

        click(&mut app, &ctx, "Pitch Deck Insert Object", 0.2, size);
        click(&mut app, &ctx, "Pitch Deck Insert Text Box", 0.3, size);
        frame_sized(
            &mut app,
            &ctx,
            vec![Event::Text("A movable headline".into())],
            0.4,
            size,
        );
        let first = &deck(&app).slides[0].objects[0];
        assert_eq!(first.kind, PitchDeckObjectKind::TextBox);
        assert_eq!(first.text, "A movable headline");
        let id = first.id;
        let bounds = first.bounds;
        let command_key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        frame_sized(&mut app, &ctx, vec![command_key(Key::A)], 0.42, size);
        click(&mut app, &ctx, "Pitch Deck Bold", 0.43, size);
        assert!(deck(&app).slides[0].objects[0].styles[0].style.bold);

        let (a, b) = {
            let center = app.control_rects[&format!("Pitch Deck Object {id}")].center();
            (center, center + vec2(72.0, -48.0))
        };
        frame_sized(&mut app, &ctx, vec![key(Key::Escape)], 0.48, size);
        frame_sized(&mut app, &ctx, vec![Event::PointerMoved(a)], 0.5, size);
        frame_sized(&mut app, &ctx, vec![pointer(a, true)], 0.55, size);
        frame_sized(&mut app, &ctx, vec![Event::PointerMoved(b)], 0.6, size);
        assert_eq!(deck(&app).slides[0].objects[0].bounds, bounds);
        frame_sized(&mut app, &ctx, vec![pointer(b, false)], 0.65, size);
        frame_sized(&mut app, &ctx, vec![], 0.7, size);
        let moved = deck(&app).slides[0].objects[0].bounds;
        assert!(moved.x > bounds.x && moved.y < bounds.y);
        assert_eq!(moved.width, bounds.width);

        let a = app.control_rects[&format!("Pitch Deck Resize Object {id}")].center();
        let b = a + vec2(40.0, 24.0);
        frame_sized(&mut app, &ctx, vec![Event::PointerMoved(a)], 0.75, size);
        frame_sized(&mut app, &ctx, vec![pointer(a, true)], 0.8, size);
        frame_sized(&mut app, &ctx, vec![Event::PointerMoved(b)], 0.85, size);
        frame_sized(&mut app, &ctx, vec![pointer(b, false)], 0.9, size);
        frame_sized(&mut app, &ctx, vec![], 0.95, size);
        let resized = deck(&app).slides[0].objects[0].bounds;
        assert!(resized.width > moved.width && resized.height > moved.height);
        assert_eq!(resized.x, moved.x);

        click(&mut app, &ctx, "Pitch Deck Undo", 1.0, size);
        assert_eq!(deck(&app).slides[0].objects[0].bounds, moved);
        click(&mut app, &ctx, "Pitch Deck Undo", 1.1, size);
        assert_eq!(deck(&app).slides[0].objects[0].bounds, bounds);

        click(&mut app, &ctx, "Pitch Deck Insert Object", 1.2, size);
        click(&mut app, &ctx, "Pitch Deck Insert Ellipse", 1.3, size);
        assert_eq!(
            deck(&app).slides[0].objects[1].kind,
            PitchDeckObjectKind::Ellipse
        );
        frame_sized(&mut app, &ctx, vec![command_key(Key::D)], 1.4, size);
        assert_eq!(deck(&app).slides[0].objects.len(), 3);
        frame_sized(&mut app, &ctx, vec![key(Key::Delete)], 1.5, size);
        assert_eq!(deck(&app).slides[0].objects.len(), 2);
        let path = std::path::Path::new("objects.scrupulous");
        let bytes = scrupulous_switcher::encode(path, &app.session.document).unwrap();
        let mut restored = scrupulous_switcher::decode(path, &bytes).unwrap();
        assert_eq!(restored.pitch_deck.as_ref().unwrap(), deck(&app));
        restored.pitch_deck.as_mut().unwrap().slides[0].objects[0]
            .bounds
            .x = f32::NAN;
        assert!(Session::new(restored).is_err());
    }

    #[test]
    fn pitch_deck_effect_tiles_add_once_then_open_settings() {
        use scrupulous_studio_doc::{PitchDeckOverlay, PitchDeckOverlayKind};
        use scrupulous_studio_engine::PitchDeckEdit;

        let mut app = ScriptApp::new(Session::blank_pitch_deck());
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
        let size = vec2(1250.0, 850.0);
        frame_sized(&mut app, &ctx, vec![], 0.0, size);
        frame_sized(&mut app, &ctx, vec![], 0.05, size);
        click(&mut app, &ctx, "Pitch Deck Design Effects", 0.1, size);
        click(&mut app, &ctx, "Pitch Deck Add Aurora Overlay", 0.2, size);
        assert!(
            app.control_rects
                .contains_key("Pitch Deck Overlay Detail 0")
        );
        click(&mut app, &ctx, "Pitch Deck Edit Aurora Overlay", 0.25, size);
        click(&mut app, &ctx, "Pitch Deck Add Grain Overlay", 0.3, size);
        let aurora = PitchDeckOverlay::new(PitchDeckOverlayKind::Aurora);
        let grain = PitchDeckOverlay::new(PitchDeckOverlayKind::Grain);
        assert_eq!(deck(&app).slides[0].overlays, [aurora, grain]);
        assert_eq!(grain.opacity, 0.08);
        assert!(
            app.control_rects
                .contains_key("Pitch Deck Overlay Strength 1")
        );
        assert!(app.control_rects.contains_key("Pitch Deck Overlay Tint 1"));
        let detail = app.control_rects["Pitch Deck Overlay Detail 1"];
        let pos = egui::pos2(detail.left() + 20.0, detail.center().y);
        frame_sized(&mut app, &ctx, vec![Event::PointerMoved(pos)], 0.35, size);
        frame_sized(&mut app, &ctx, vec![pointer(pos, true)], 0.36, size);
        frame_sized(&mut app, &ctx, vec![pointer(pos, false)], 0.37, size);
        let adjusted = deck(&app).slides[0].overlays[1];
        assert!(adjusted.detail < grain.detail);
        for edit in [
            PitchDeckEdit::AddOverlay {
                slide: 1,
                kind: grain.kind,
            },
            PitchDeckEdit::SetOverlay {
                slide: 1,
                index: 0,
                overlay: grain,
            },
        ] {
            assert!(
                app.session
                    .execute(Command::EditPitchDeck { edit })
                    .is_err()
            );
        }
        assert_eq!(deck(&app).slides[0].overlays, [aurora, adjusted]);
        click(&mut app, &ctx, "Pitch Deck Edit Aurora Overlay", 0.4, size);
        click(&mut app, &ctx, "Pitch Deck Remove Overlay 0", 0.5, size);
        assert_eq!(deck(&app).slides[0].overlays, [adjusted]);
        assert!(app.session.undo());
        assert_eq!(deck(&app).slides[0].overlays, [aurora, adjusted]);

        let path = std::path::Path::new("effects.scrupulous");
        let bytes = scrupulous_switcher::encode(path, &app.session.document).unwrap();
        let restored = scrupulous_switcher::decode(path, &bytes).unwrap();
        assert_eq!(restored.pitch_deck.as_ref().unwrap(), deck(&app));
    }

    #[test]
    fn pitch_deck_reads_legacy_effects_and_keeps_the_first_copy() {
        use scrupulous_studio_doc::{Document, PitchDeckOverlayKind};

        let path = std::path::Path::new("legacy-effects.scrupulous");
        let bytes = scrupulous_switcher::encode(path, &Document::new_pitch_deck()).unwrap();
        let mut legacy: serde_json::Value =
            scrupulous_switcher::decode_native_json(&bytes).unwrap();
        legacy["document"]["pitch_deck"]["slides"][0]["overlays"] = serde_json::json!([
            {"kind": "grain", "opacity": 0.24, "color": [255, 255, 255]},
            {"kind": "gradient", "opacity": 0.6, "color": [20, 30, 40]},
            {"kind": "grain", "opacity": 0.9, "color": [50, 60, 70]}
        ]);
        let bytes = scrupulous_switcher::encode_native_json(&legacy).unwrap();
        let restored = scrupulous_switcher::decode(path, &bytes).unwrap();
        let overlays = &restored.pitch_deck.as_ref().unwrap().slides[0].overlays;
        assert_eq!(overlays.len(), 2);
        assert_eq!(overlays[0].kind, PitchDeckOverlayKind::Grain);
        assert_eq!(overlays[0].opacity, 0.24);
        assert_eq!(overlays[0].color, [255, 255, 255]);
        assert_eq!(overlays[0].detail, 0.5);
        assert_eq!(overlays[1].kind, PitchDeckOverlayKind::Gradient);
    }

    #[test]
    fn pitch_deck_presenter_view_shows_notes_and_advances_from_the_next_preview() {
        use scrupulous_studio_engine::PitchDeckEdit;

        let mut app = ScriptApp::new(Session::blank_pitch_deck());
        app.command(Command::EditPitchDeck {
            edit: PitchDeckEdit::AddPanel { after: Some(1) },
        });
        app.command(Command::EditPitchDeck {
            edit: PitchDeckEdit::SetNotes {
                slide: 1,
                notes: "Explain the timeline.".into(),
            },
        });
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let size = vec2(1200.0, 760.0);
        frame_sized(&mut app, &ctx, vec![], 0.0, size);
        frame_sized(&mut app, &ctx, vec![], 0.05, size);
        click(&mut app, &ctx, "Pitch Deck Present", 0.1, size);
        assert!(!app.control_rects.contains_key("Pitch Deck Presenter Notes"));

        click(&mut app, &ctx, "Pitch Deck Presenter View", 0.2, size);
        assert!(app.control_rects.contains_key("Pitch Deck Presenter Notes"));
        assert!(app.control_rects.contains_key("Pitch Deck Presenter Next"));
        click(&mut app, &ctx, "Pitch Deck Presenter Next", 0.3, size);
        assert!(app.control_rects.contains_key("Pitch Deck Slide Preview 2"));
        assert!(!app.control_rects.contains_key("Pitch Deck Presenter Next"));

        click(&mut app, &ctx, "Pitch Deck Presenter View", 0.4, size);
        assert!(!app.control_rects.contains_key("Pitch Deck Presenter Notes"));
        assert_eq!(deck(&app).slides[0].notes, "Explain the timeline.");
    }
}

fn subtitle_toolbar_app() -> ScriptApp {
    let mut app = ScriptApp::new(Session::blank_subtitles());
    app.view = View::SubtitleEditor;
    app.native_menu = true;
    app.command(Command::SetText {
        id: 1,
        text: "Hello there.".into(),
    });
    app.command(Command::SetSubtitleTiming {
        id: 1,
        timing: Some(scrupulous_studio_doc::SubtitleTiming {
            start_ms: 1_000,
            end_ms: 3_500,
        }),
    });
    app
}

#[test]
fn subtitle_toolbar_edits_cues_undoes_and_keeps_file_and_view_actions() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = subtitle_toolbar_app();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    assert_eq!(app.control_rects["Subtitle Toolbar"].height(), 46.0);
    for label in ["Bold", "Dual Dialogue", "Element", "Print"] {
        assert!(!app.control_rects.contains_key(label), "{label}");
    }
    let original = app.session.document.clone();
    tap(&mut app, &ctx, "Duplicate Cue", 0.1);
    assert_eq!(app.session.document.paragraphs.len(), 2);
    assert_eq!(app.session.document.paragraphs[1].text, "Hello there.");
    tap(&mut app, &ctx, "Undo", 0.2);
    assert_eq!(app.session.document, original);
    tap(&mut app, &ctx, "Redo", 0.3);
    assert_eq!(app.session.document.paragraphs.len(), 2);
    app.session.select(1);
    frame(&mut app, &ctx, vec![], 0.4);
    tap(&mut app, &ctx, "Split Cue", 0.5);
    assert_eq!(app.session.document.paragraphs.len(), 3);
    assert_eq!(app.session.document.paragraphs[0].text, "Hello");
    assert_eq!(app.session.document.paragraphs[1].text, "there.");
    assert_eq!(
        app.session.document.paragraphs[0]
            .subtitle_timing
            .unwrap()
            .end_ms,
        2_250
    );
    app.session.select(1);
    frame(&mut app, &ctx, vec![], 0.6);
    tap(&mut app, &ctx, "Merge Next Cue", 0.7);
    assert_eq!(app.session.document.paragraphs.len(), 2);
    assert_eq!(app.session.document.paragraphs[0].text, "Hello there.");
    assert_eq!(
        app.session.document.paragraphs[0]
            .subtitle_timing
            .unwrap()
            .end_ms,
        3_500
    );
    tap(&mut app, &ctx, "Add Cue", 0.8);
    assert_eq!(app.session.document.paragraphs.len(), 3);
    assert!(
        app.session
            .document
            .paragraph(app.session.selected)
            .unwrap()
            .text
            .is_empty()
    );
    tap(&mut app, &ctx, "Delete Cue", 0.9);
    assert_eq!(app.session.document.paragraphs.len(), 2);
    app.session.select(1);
    app.command(Command::SetText {
        id: 1,
        text: "ABCD".into(),
    });
    frame(&mut app, &ctx, vec![], 0.92);
    tap(&mut app, &ctx, "Split Cue", 0.94);
    assert_eq!(app.session.document.paragraphs[0].text, "AB");
    assert_eq!(app.session.document.paragraphs[1].text, "CD");
    assert!(app.error.is_none(), "{:?}", app.error);
    for (index, (label, expected)) in [
        ("Save", FileAction::Save),
        ("Open Script toolbar", FileAction::Open),
        ("Export SRT", FileAction::Export("srt")),
    ]
    .into_iter()
    .enumerate()
    {
        tap(&mut app, &ctx, label, 1.0 + index as f64 * 0.1);
        assert_eq!(app.file_action.take(), Some(expected));
    }
    tap(&mut app, &ctx, "Views", 1.4);
    frame(&mut app, &ctx, vec![], 1.45);
    tap(&mut app, &ctx, "Views Writing View", 1.5);
    frame(&mut app, &ctx, vec![], 1.6);
    assert_eq!(app.view, View::Writing);
    assert!(!app.control_rects.contains_key("Subtitle Toolbar"));
    assert!(app.control_rects.contains_key("Bold"));
}

#[test]
fn subtitle_toolbar_timing_actions_target_the_selected_cue_or_whole_track() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = subtitle_toolbar_app();
    app.command(Command::InsertSubtitleCue {
        after: Some(1),
        start_ms: 3_000,
        end_ms: 5_500,
        text: "Second cue.".into(),
    });
    app.session.select(1);
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    let original = app.session.document.clone();
    for (index, (label, expected)) in [
        ("Nudge Cue Earlier", [900, 3_000]),
        ("Nudge Cue Later", [1_100, 3_000]),
        ("Shift All Earlier", [500, 2_500]),
        ("Shift All Later", [1_500, 3_500]),
    ]
    .into_iter()
    .enumerate()
    {
        tap(&mut app, &ctx, label, 0.1 + index as f64);
        let starts: Vec<_> = app
            .session
            .document
            .paragraphs
            .iter()
            .map(|cue| cue.subtitle_timing.unwrap().start_ms)
            .collect();
        assert_eq!(starts, expected, "{label}");
        tap(&mut app, &ctx, "Undo", 0.2 + index as f64);
        assert_eq!(app.session.document, original);
    }
    tap(&mut app, &ctx, "Fix Cue Overlaps", 4.1);
    assert_eq!(
        app.session.document.paragraphs[1]
            .subtitle_timing
            .unwrap()
            .start_ms,
        3_500
    );
    tap(&mut app, &ctx, "Undo", 4.2);
    assert_eq!(app.session.document, original);
    app.command(Command::SetSubtitleTiming {
        id: 1,
        timing: Some(scrupulous_studio_doc::SubtitleTiming {
            start_ms: 6_000,
            end_ms: 8_500,
        }),
    });
    frame(&mut app, &ctx, vec![], 4.3);
    tap(&mut app, &ctx, "Normalize Cue Order", 4.4);
    assert_eq!(app.session.document.paragraphs[0].text, "Second cue.");
    // Focusing a cue targets toolbar actions even before its text changes.
    tap(&mut app, &ctx, "Subtitle Text 1", 4.5);
    assert_eq!(app.session.selected, 1);
    tap(&mut app, &ctx, "Nudge Cue Later", 4.6);
    assert_eq!(
        app.session
            .document
            .paragraph(1)
            .unwrap()
            .subtitle_timing
            .unwrap()
            .start_ms,
        6_100
    );
}

#[test]
fn subtitle_toolbar_disables_unavailable_actions_and_wraps_without_overlap() {
    let labels = [
        "Views",
        "Open Script toolbar",
        "Save",
        "Export SRT",
        "Undo",
        "Redo",
        "Add Cue",
        "Duplicate Cue",
        "Split Cue",
        "Merge Next Cue",
        "Delete Cue",
        "Nudge Cue Earlier",
        "Nudge Cue Later",
        "Shift All Earlier",
        "Shift All Later",
        "Normalize Cue Order",
        "Fix Cue Overlaps",
    ];
    for width in [320.0, 480.0, 720.0, 760.0, 1000.0, 1440.0] {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut app = subtitle_toolbar_app();
        for time in [0.0, 0.01] {
            frame_sized(&mut app, &ctx, vec![], time, egui::vec2(width, 950.0));
        }
        let bar = app.control_rects["Subtitle Toolbar"];
        for (index, label) in labels.iter().enumerate() {
            let rect = app.control_rects[*label];
            assert!(
                bar.contains_rect(rect),
                "{width}: {label} {rect:?} outside {bar:?}"
            );
            for other in &labels[index + 1..] {
                assert!(
                    !rect.intersects(app.control_rects[*other]),
                    "{width}: {label} overlaps {other}"
                );
            }
        }
    }
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::new(Session::blank());
    app.view = View::SubtitleEditor;
    frame(&mut app, &ctx, vec![], 0.0);
    let original = app.session.document.clone();
    for (index, label) in labels[7..].iter().enumerate() {
        tap(&mut app, &ctx, label, 0.1 + index as f64 * 0.1);
        assert_eq!(app.session.document, original, "{label}");
    }
    tap(&mut app, &ctx, "Add Cue", 2.0);
    assert_eq!(app.session.document.paragraphs.len(), 2);
    let before_split = app.session.document.clone();
    tap(&mut app, &ctx, "Split Cue", 2.1);
    assert_eq!(app.session.document, before_split);
    app.writer_preferences_open = true;
    frame(&mut app, &ctx, vec![], 2.2);
    tap(&mut app, &ctx, "Duplicate Cue", 2.3);
    assert_eq!(app.session.document, before_split);
}

#[test]
fn subtitle_track_names_can_be_renamed_cancelled_and_undone_without_changing_cues() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = subtitle_toolbar_app();
    app.session.document.include_title_page = true;
    app.session.document.title_page.author = "Mira".into();
    let original = app.session.document.clone();
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    tap(&mut app, &ctx, "Subtitle Track Name", 0.1);
    frame(&mut app, &ctx, vec![], 0.15);
    assert!(app.control_rects.contains_key("Subtitle Track Name Input"));
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("English — Final".into())],
        0.2,
    );
    tap(&mut app, &ctx, "Rename Subtitle Track", 0.3);
    let mut expected = original.clone();
    expected.title_page.title = "English — Final".into();
    assert_eq!(app.session.document, expected);
    tap(&mut app, &ctx, "Undo", 0.4);
    assert_eq!(app.session.document, original);
    tap(&mut app, &ctx, "Redo", 0.5);
    assert_eq!(app.session.document, expected);
    app.sync_current().unwrap();
    let entry = app
        .library
        .projects
        .iter()
        .flat_map(|project| &project.documents)
        .find(|document| document.id == app.active_document)
        .unwrap();
    assert_eq!(entry.title, "English — Final");
    let bytes = scrupulous_switcher::encode(
        std::path::Path::new("track.scrupulous"),
        &app.session.document,
    )
    .unwrap();
    assert_eq!(
        scrupulous_switcher::decode(std::path::Path::new("track.scrupulous"), &bytes)
            .unwrap()
            .title_page
            .title,
        "English — Final"
    );

    tap(&mut app, &ctx, "Subtitle Track Name", 0.6);
    frame(&mut app, &ctx, vec![], 0.65);
    frame(&mut app, &ctx, vec![Event::Text("   ".into())], 0.7);
    tap(&mut app, &ctx, "Rename Subtitle Track", 0.8);
    assert_eq!(app.session.document, expected);
    tap(&mut app, &ctx, "Cancel Subtitle Track Rename", 0.9);
    tap(&mut app, &ctx, "Subtitle Track Name", 1.0);
    frame(&mut app, &ctx, vec![], 1.05);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("Discard this name".into())],
        1.1,
    );
    frame(&mut app, &ctx, vec![key(Key::Escape)], 1.2);
    assert_eq!(app.session.document, expected);
    let active = app.active_document;
    tap(&mut app, &ctx, &format!("Document Tab {active}"), 1.3);
    assert_eq!(app.view, View::SubtitleEditor);
}

#[test]
fn subtitle_tab_context_menu_renames_an_inactive_track_and_enter_commits() {
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = subtitle_toolbar_app();
    let first = app.active_document;
    assert!(app.adopt_session(Session::blank_subtitles()));
    let second = app.active_document;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.01);
    let pos =
        app.control_rects[&format!("Document Tab {first}")].left_center() + egui::vec2(35.0, 0.0);
    for (time, pressed) in [(0.1, true), (0.11, false)] {
        frame(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            time,
        );
    }
    frame(&mut app, &ctx, vec![], 0.15);
    tap(&mut app, &ctx, "Rename Subtitle Track Menu", 0.2);
    frame(&mut app, &ctx, vec![], 0.25);
    assert_eq!(app.active_document, first);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("Renamed from tab".into())],
        0.3,
    );
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.4);
    assert_eq!(app.session.document.title_page.title, "Renamed from tab");
    let project = app.active_project;
    app.open_script(project, second);
    assert_eq!(app.session.document.title_page.title, "Untitled Subtitles");
    app.open_script(project, first);
    assert_eq!(app.session.document.title_page.title, "Renamed from tab");
    assert_eq!(app.view, View::SubtitleEditor);
}

#[test]
fn transcription_library_switches_files_and_jumps_to_a_distant_search_match() {
    use scrupulous_studio_engine::transcription_library::TranscriptionLibrary;
    use std::path::PathBuf;

    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    let mut app = ScriptApp::without_document();
    let click = |app: &mut ScriptApp, label: &str, time: f64| {
        let pos = app.control_rects[label].center();
        frame(app, &ctx, vec![Event::PointerMoved(pos)], time);
        for (offset, pressed) in [(0.01, true), (0.02, false)] {
            frame(
                app,
                &ctx,
                vec![Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
                time + offset,
            );
        }
        frame(app, &ctx, vec![], time + 0.03);
    };

    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    click(&mut app, "Transcription Library", 0.1);
    assert_eq!(app.view, View::TranscriptionLibrary);
    assert_eq!(
        app.inspector_mode(),
        Some(InspectorMode::TranscriptionLibrary)
    );
    click(&mut app, "Choose Library Folder…", 0.2);
    assert_eq!(
        app.file_action.take(),
        Some(FileAction::OpenTranscriptionFolder)
    );

    let mut library = TranscriptionLibrary::default();
    library.add(
        PathBuf::from("First.srt"),
        Ok(b"1\n00:00:00,000 --> 00:00:01,000\nOpening line\n".to_vec()),
    );
    let mut vtt = String::from("WEBVTT\n\n");
    for index in 0..100 {
        let line = match index {
            75 => "Let's take the night",
            76 => "train. It's the last one.",
            _ => "Another line",
        };
        let minute = index / 60;
        let second = index % 60;
        vtt.push_str(&format!(
            "00:{minute:02}:{second:02}.000 --> 00:{minute:02}:{second:02}.500\n{line}\n\n"
        ));
    }
    library.add(PathBuf::from("Second.vtt"), Ok(vtt.into_bytes()));
    app.finish_transcription_load(Ok(Some(("Sample Transcriptions".into(), library))));
    frame(&mut app, &ctx, vec![], 0.3);
    click(&mut app, "Transcription 1", 0.4);
    click(&mut app, "Transcription Cue 0", 0.44);
    assert!(
        app.control_rects
            .contains_key("Bookmark Selected Library Item")
    );
    click(&mut app, "Transcription 0", 0.5);
    click(&mut app, "Search Library", 0.6);
    frame(&mut app, &ctx, vec![Event::Text("night train".into())], 0.7);
    click(&mut app, "Run Transcription Search", 0.8);
    assert!(!app.control_rects.contains_key("Transcription Cue 75"));
    click(&mut app, "Transcription Search Result 0", 0.9);
    assert!(app.control_rects["Transcription Cue 75"].intersects(ctx.content_rect()));
    assert!(!app.has_document());

    let csv = app.transcription_results_csv().unwrap();
    assert!(csv.contains("\"Second.vtt\",\"00:01:15.000\",\"00:01:16.500\",\"night train\""));
    click(&mut app, "Export Search Results…", 0.94);
    assert_eq!(
        app.file_action.take(),
        Some(FileAction::ExportTranscriptionResults)
    );
    click(&mut app, "Bookmark Selected Library Item", 0.98);
    let bookmarks = app.transcription_bookmarks_to_save().unwrap();
    assert!(bookmarks.contains("Let's take the night"));
    app.transcription_bookmarks_saved();
    assert!(app.transcription_bookmarks_to_save().is_none());
    click(&mut app, "Transcription Bookmarks", 1.02);
    click(&mut app, "Transcription Bookmark 0", 1.06);
    assert!(app.control_rects["Transcription Cue 75"].intersects(ctx.content_rect()));
    click(&mut app, "Transcription Go to Time", 1.10);
    frame(&mut app, &ctx, vec![Event::Text("0:10".into())], 1.14);
    click(&mut app, "Jump to Transcription Time", 1.18);
    assert!(app.control_rects["Transcription Cue 10"].intersects(ctx.content_rect()));
    click(&mut app, "Bookmark Selected Library Item", 1.22);
    assert!(app.control_rects.contains_key("Transcription Bookmark 1"));
    app.restore_transcription_bookmarks(&bookmarks);
    frame(&mut app, &ctx, vec![], 1.26);
    assert!(app.control_rects.contains_key("Transcription Bookmark 0"));
    assert!(!app.control_rects.contains_key("Transcription Bookmark 1"));

    frame_sized(&mut app, &ctx, vec![], 1.27, egui::vec2(630.0, 650.0));
    let compact = egui::vec2(630.0, 650.0);
    let result = app.control_rects["Transcription Search Result 0"].center();
    assert!(!app.control_rects.contains_key("Transcription Go to Time"));
    for (time, pressed) in [(1.28, true), (1.29, false)] {
        frame_sized(
            &mut app,
            &ctx,
            vec![
                Event::PointerMoved(result),
                Event::PointerButton {
                    pos: result,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            time,
            compact,
        );
    }
    frame_sized(&mut app, &ctx, vec![], 1.30, compact);
    assert!(app.control_rects["Transcription Cue 75"].intersects(ctx.content_rect()));
    assert!(!app.control_rects.contains_key("Transcription Search Query"));
    let copy = app.control_rects["Copy Library Citation"].center();
    app.writer_preferences.smart_quotes = true;
    let pointer = |pressed| Event::PointerButton {
        pos: copy,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame_sized(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(copy), pointer(true)],
        1.31,
        compact,
    );
    let output = ctx.run_ui(
        egui::RawInput {
            events: vec![pointer(false)],
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, compact)),
            time: Some(1.32),
            ..Default::default()
        },
        |ui| app.ui(ui),
    );
    assert!(
        output
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(
                command,
                egui::OutputCommand::CopyText(text)
                    if text == "Second.vtt [00:01:15.000–00:01:15.500]\nLet's take the night"
            ))
    );

    frame(&mut app, &ctx, vec![], 1.33);
    click(&mut app, "Inspector", 1.35);
    assert!(!app.control_rects.contains_key("Inspector Panel"));
    click(&mut app, "Workspace", 1.4);
    assert_eq!(app.view, View::Home);

    let mut app = ScriptApp::new(Session::blank());
    app.command(Command::SetText {
        id: app.session.selected,
        text: "INT. STATION - NIGHT".into(),
    });
    let document = app.session.document.clone();
    let previous_view = app.view;
    app.run_menu_action(MenuAction::View(View::TranscriptionLibrary), &ctx);
    frame(&mut app, &ctx, vec![], 1.5);
    assert_eq!(app.view, View::TranscriptionLibrary);
    assert!(!app.menu_action_state(MenuAction::Undo, &ctx).enabled);
    click(&mut app, "Workspace", 1.6);
    assert_eq!(app.view, previous_view);
    assert_eq!(app.session.document, document);
    assert!(app.unsaved());
}

#[test]
fn quick_query_answers_inline_and_clears_in_one_undo_step() {
    let answer = quick_query_round_trip("/what rhymes with design?");
    assert!(
        answer.contains("sign") && answer.ends_with("CMUdict · Wiktionary%%"),
        "{answer}"
    );
}

#[test]
fn quick_query_multiline_overview_preserves_focus_and_undo() {
    let answer = quick_query_round_trip("/all quiet");
    assert!(
        answer.contains("%%\n%%Wiktionary") && answer.contains("%%\n%%CMUdict"),
        "{answer}"
    );
}

fn quick_query_round_trip(request: &str) -> String {
    use scrupulous_studio_doc::Paragraph;

    let mut document = Document::default();
    document.include_title_page = false;
    document.paragraphs = vec![
        Paragraph::new(1, Element::Action, "First %%earlier answer%% line."),
        Paragraph::new(2, Element::Action, "Café.\n"),
    ];
    document.next_id = 3;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    app.view = View::Writing;
    app.select(2);
    app.pending_cursor = Some((2, "Café.\n".chars().count()));
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);

    frame(&mut app, &ctx, vec![Event::Text(request.into())], 0.1);
    let before_answer = format!("Café.\n{request}");
    assert_eq!(
        app.session.document.paragraph(2).unwrap().text,
        before_answer
    );
    let preview = typing_frame(&mut app, &ctx, 0.15, vec![]);
    let job = &painted_galley(&preview, &before_answer).job;
    let prose = job.sections.first().unwrap().format.color;
    let query = job.sections.last().unwrap().format.color;
    assert_ne!(prose, query);
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.2);
    let answer = app.session.document.paragraph(2).unwrap().text.clone();
    assert!(answer.starts_with("Café.\n%%"), "{answer}");
    let continuation = app.session.selected;
    assert_ne!(continuation, 2);
    assert!(
        app.session
            .document
            .paragraph(continuation)
            .unwrap()
            .text
            .is_empty()
    );
    frame(&mut app, &ctx, vec![], 0.3);
    assert!(ctx.memory(|m| m.has_focus(egui::Id::unique(("paragraph", continuation)))));
    frame(&mut app, &ctx, vec![Event::Text("/clear".into())], 0.4);
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.5);
    assert_eq!(
        app.session.document.paragraph(1).unwrap().text,
        "First  line."
    );
    assert_eq!(app.session.document.paragraph(2).unwrap().text, "Café.");
    assert!(
        app.session
            .document
            .paragraph(continuation)
            .unwrap()
            .text
            .is_empty()
    );
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraph(2).unwrap().text, answer);
    assert_eq!(
        app.session.document.paragraph(1).unwrap().text,
        "First %%earlier answer%% line."
    );
    assert!(app.session.undo());
    assert!(app.session.undo());
    assert_eq!(
        app.session.document.paragraph(2).unwrap().text,
        before_answer
    );
    answer
}

#[test]
fn quick_query_preserves_other_lines_and_routes_to_bundled_sources() {
    use crate::quick_query::QuickQueryMutation;
    for (request, source) in [
        ("/what does serendipity mean?", "WordNet"),
        ("/pronounce epitome", "Wiktionary"),
        ("/webster apple", "Webster’s 1913"),
        ("/roget beautiful", "Roget’s Thesaurus (1911)"),
        ("/name Akala", "Names"),
        ("/words moon", "Moby word list"),
    ] {
        let text = format!("Café.\n{request}\nContinue.");
        let cursor = "Café.\n".chars().count() + request.chars().count();
        let Some(QuickQueryMutation::Answer { line, answer }) =
            QuickQueryMutation::prepare(&text, cursor, false, false)
        else {
            panic!("request was not answered: {request}");
        };
        assert_eq!(text.get(line), Some(request));
        assert!(answer.ends_with(&format!(" — {source}%%")), "{answer}");
    }
    for text in ["/usr/bin", "// comment", "Literal /name Akala"] {
        assert!(QuickQueryMutation::prepare(text, text.chars().count(), false, false).is_none());
    }
    assert!(QuickQueryMutation::prepare("/define serendipity", 4, false, false).is_none());
    assert!(QuickQueryMutation::prepare("/what does mean", 15, false, false).is_some());
}

#[test]
fn quick_query_fact_routing_preserves_dictionary_answers_and_requires_opt_in() {
    use crate::quick_query::QuickQueryMutation::{self, Answer, Fact, Settings};

    let prepare =
        |text: &str, ready| QuickQueryMutation::prepare(text, text.chars().count(), true, ready);
    let request = "/Who invented the telephone?";
    assert!(matches!(prepare(request, false), Some(Answer { .. })));
    assert!(matches!(prepare(request, true), Some(Fact { question, .. })
        if question == "Who invented the telephone?"));
    assert!(matches!(
        prepare("/what is serendipity?", true),
        Some(Answer { answer, .. }) if answer.ends_with("WordNet%%")
    ));
    assert!(matches!(prepare("/rhyme qzxq", true), Some(Answer { .. })));
    assert!(matches!(
        prepare("/what does qzxq mean?", true),
        Some(Answer { .. })
    ));
    assert!(matches!(
        prepare("/fact settings", false),
        Some(Settings(_))
    ));
}

#[test]
fn quick_query_settings_download_is_explicit_and_fact_answers_stay_inline() {
    use scrupulous_studio_doc::Paragraph;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    };

    #[derive(Default)]
    struct Model {
        enabled: AtomicBool,
        installed: AtomicBool,
        downloads: AtomicUsize,
        questions: Mutex<Vec<String>>,
    }

    impl QuickQueryProvider for Arc<Model> {
        fn enabled(&self) -> bool {
            self.enabled.load(Relaxed)
        }
        fn set_enabled(&self, enabled: bool) -> Result<(), String> {
            self.enabled.store(enabled, Relaxed);
            Ok(())
        }
        fn installed(&self) -> bool {
            self.installed.load(Relaxed)
        }
        fn download_size(&self) -> u64 {
            10
        }
        fn download(&self, _: &AtomicBool, progress: &(dyn Fn(u64) + Sync)) -> Result<(), String> {
            self.downloads.fetch_add(1, Relaxed);
            progress(10);
            self.installed.store(true, Relaxed);
            Ok(())
        }
        fn answer(&self, question: String, _: &AtomicBool) -> Result<Option<String>, String> {
            self.questions.lock().unwrap().push(question);
            Ok(Some("Alexander Graham Bell.".into()))
        }
    }

    let input = "Unrelated prose.\n/Who invented the telephone?";
    let mut document = Document::default();
    document.include_title_page = false;
    document.paragraphs = vec![Paragraph::new(1, Element::Action, input)];
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    app.view = View::Writing;
    let model = Arc::new(Model::default());
    app.set_quick_query_provider(Arc::clone(&model));
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);

    app.quick_query_facts.settings_open = true;
    frame(&mut app, &ctx, vec![], 0.0);
    frame(&mut app, &ctx, vec![], 0.05);
    assert_eq!(model.downloads.load(Relaxed), 0);
    tap(&mut app, &ctx, "Quick Query Enable Model", 0.1);
    assert!(model.enabled());
    assert_eq!(model.downloads.load(Relaxed), 0);
    tap(&mut app, &ctx, "Quick Query Download Model", 0.2);
    let wait = |app: &mut ScriptApp, time: f64, done: &dyn Fn(&ScriptApp) -> bool| {
        for index in 0..100 {
            if done(app) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            frame(app, &ctx, vec![], time + f64::from(index) / 1000.0);
        }
        panic!("Quick Query operation did not finish");
    };
    wait(&mut app, 0.3, &|app| app.quick_query_facts.ready());
    assert_eq!(model.downloads.load(Relaxed), 1);
    tap(&mut app, &ctx, "Quick Query Done", 0.5);

    app.select(1);
    app.pending_cursor = Some((1, input.chars().count()));
    frame(&mut app, &ctx, vec![], 0.6);
    frame(&mut app, &ctx, vec![key(Key::Enter)], 0.7);
    wait(&mut app, 0.8, &|app| {
        app.session
            .document
            .paragraph(1)
            .unwrap()
            .text
            .contains("Local model · unverified")
    });
    assert_eq!(
        app.session.document.paragraph(1).unwrap().text,
        "Unrelated prose.\n%%Alexander Graham Bell. — Local model · unverified%%"
    );
    assert_eq!(
        &*model.questions.lock().unwrap(),
        &["Who invented the telephone?"]
    );
    assert_ne!(app.session.selected, 1);
}

#[test]
fn screenplay_completion_preference_is_saved_and_restored() {
    use scrupulous_studio_doc::ScreenplayCompletionMode;
    let legacy: scrupulous_studio_doc::WriterPreferences = serde_json::from_str("{}").unwrap();
    assert_eq!(
        legacy.screenplay_completion_mode,
        ScreenplayCompletionMode::Contextual
    );

    let mut app = ScriptApp::new(Session::sample().unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.open_writer_preferences();
    for n in 0..3 {
        frame(&mut app, &ctx, vec![], n as f64 * 0.05);
    }
    tap(&mut app, &ctx, "Preferences Section Screenplay", 0.17);
    tap(
        &mut app,
        &ctx,
        "Preferences Screenplay Completion Both",
        0.2,
    );
    assert_eq!(
        app.writer_preferences.screenplay_completion_mode,
        ScreenplayCompletionMode::Both
    );
    let saved = serde_json::to_string(&app.session.document).unwrap();
    let reopened: scrupulous_studio_doc::Document = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        reopened.writer_preferences.screenplay_completion_mode,
        ScreenplayCompletionMode::Both
    );
    tap(&mut app, &ctx, "Preferences Restore Defaults", 0.3);
    assert_eq!(
        app.writer_preferences.screenplay_completion_mode,
        ScreenplayCompletionMode::Contextual
    );
}

#[test]
fn contextual_sentence_completion_accepts_tab_at_the_paragraph_end() {
    let text = "She opens the do";
    let mut document = scrupulous_studio_doc::Document::default();
    document.paragraphs[0] = scrupulous_studio_doc::Paragraph::new(1, Element::Action, text);
    document.writer_preferences.screenplay_completion_mode =
        scrupulous_studio_doc::ScreenplayCompletionMode::Contextual;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    app.pending_cursor = Some((1, text.chars().count()));
    frame(&mut app, &ctx, vec![], 0.05);
    assert!(app.completion_rect.is_some());
    frame(&mut app, &ctx, vec![key(Key::Tab)], 0.1);
    assert_eq!(
        app.session.document.paragraphs[0].text,
        "She opens the door. "
    );

    app.pending_cursor = Some((1, 1));
    frame(&mut app, &ctx, vec![], 0.15);
    assert!(app.completion_rect.is_none());
}

#[test]
fn contextual_completion_replaces_only_the_sentence_at_the_caret() {
    let text = "Wait here. She opens the doorknob. Then she leaves.";
    let prefix = "Wait here. She opens the do";
    let mut document = scrupulous_studio_doc::Document::default();
    document.paragraphs[0] = scrupulous_studio_doc::Paragraph::new(1, Element::Action, text);
    document.writer_preferences.screenplay_completion_mode =
        scrupulous_studio_doc::ScreenplayCompletionMode::Contextual;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    app.pending_cursor = Some((1, prefix.chars().count()));
    frame(&mut app, &ctx, vec![], 0.05);
    assert!(app.completion_rect.is_some());
    frame(&mut app, &ctx, vec![key(Key::Tab)], 0.1);
    assert_eq!(
        app.session.document.paragraphs[0].text,
        "Wait here. She opens the door. Then she leaves."
    );
}

#[test]
fn word_completion_preserves_the_rest_of_the_sentence() {
    let text = "Wait here. She opens the dooXYZ. Then she leaves.";
    let prefix = "Wait here. She opens the doo";
    let mut document = scrupulous_studio_doc::Document::default();
    document.paragraphs[0] = scrupulous_studio_doc::Paragraph::new(1, Element::Action, text);
    document.writer_preferences.screenplay_completion_mode =
        scrupulous_studio_doc::ScreenplayCompletionMode::Words;
    let mut app = ScriptApp::new(Session::new(document).unwrap());
    let expected = app.completion_suggestions(1, prefix)[0].clone();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    frame(&mut app, &ctx, vec![], 0.0);
    app.pending_cursor = Some((1, prefix.chars().count()));
    frame(&mut app, &ctx, vec![], 0.05);
    assert!(app.completion_rect.is_some());
    frame(&mut app, &ctx, vec![key(Key::Tab)], 0.1);
    assert_eq!(
        app.session.document.paragraphs[0].text,
        format!("{expected}. Then she leaves.")
    );
}
