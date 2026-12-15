#![allow(clippy::unwrap_used)]

use super::*;
use crate::{Session, View};
use egui::{Event, Modifiers, PointerButton};
use scrupulous_studio_doc::{Document, Element, Paragraph, TextStyle};

fn frame(
    app: &mut ScriptApp,
    ctx: &egui::Context,
    mut events: Vec<Event>,
    modifiers: Modifiers,
    time: f64,
) -> egui::FullOutput {
    events.insert(0, Event::ModifiersChanged(modifiers));
    let mut output = ctx.run_ui(
        egui::RawInput {
            events,
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 950.0))),
            ..Default::default()
        },
        |ui| app.ui(ui),
    );
    output.textures_delta.clear();
    output
}

fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        modifiers,
        button: PointerButton::Primary,
    }
}

fn click(app: &mut ScriptApp, ctx: &egui::Context, pos: Pos2, time: f64) {
    frame(
        app,
        ctx,
        vec![Event::PointerMoved(pos), button(pos, true, Modifiers::NONE)],
        Modifiers::NONE,
        time,
    );
    frame(
        app,
        ctx,
        vec![button(pos, false, Modifiers::NONE)],
        Modifiers::NONE,
        time + 0.01,
    );
}

fn drag(
    app: &mut ScriptApp,
    ctx: &egui::Context,
    from: Pos2,
    to: Pos2,
    modifiers: Modifiers,
    time: f64,
) {
    frame(
        app,
        ctx,
        vec![Event::PointerMoved(from), button(from, true, modifiers)],
        modifiers,
        time,
    );
    frame(
        app,
        ctx,
        vec![Event::PointerMoved(to)],
        modifiers,
        time + 0.01,
    );
    frame(
        app,
        ctx,
        vec![button(to, false, modifiers)],
        modifiers,
        time + 0.02,
    );
}

fn text_pos(output: &egui::FullOutput, text: &str, offset: usize) -> Pos2 {
    let shape = output
        .shapes
        .iter()
        .find_map(|entry| match &entry.shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => Some(shape),
            _ => None,
        })
        .unwrap();
    let caret = shape
        .galley
        .pos_from_cursor(egui::text::CCursor::new(offset));
    shape.pos + caret.center().to_vec2() + egui::vec2(0.5, 0.0)
}

#[test]
fn storage_bins_drag_copy_cut_reorder_edit_reuse_and_delete() {
    for view in [View::Writing, View::Pages] {
        exercise_storage_bins(view);
    }
}

fn open_storage_bins(view: View) -> (ScriptApp, egui::Context, egui::FullOutput) {
    let mut app = ScriptApp::new(
        Session::new(Document {
            paragraphs: vec![
                Paragraph::new(1, Element::Action, "Save Café for Act Two."),
                Paragraph::new(2, Element::Action, "Next beat."),
            ],
            next_id: 3,
            ..Document::default()
        })
        .unwrap(),
    );
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    app.view = view;
    app.show_inspector = true;
    frame(&mut app, &ctx, vec![], Modifiers::NONE, 0.0);
    let tab = app.control_rects["Inspector Storage Bins"].center();
    click(&mut app, &ctx, tab, 0.1);
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE, 0.2);
    (app, ctx, output)
}

fn exercise_storage_bins(view: View) {
    let (mut app, ctx, output) = open_storage_bins(view);
    let line = "Save Café for Act Two.";
    let start = text_pos(&output, line, 5);
    let inside = text_pos(&output, line, 7);
    let end = text_pos(&output, line, 9);
    drag(&mut app, &ctx, start, end, Modifiers::NONE, 0.3);
    assert_eq!(app.selected_char_range(&ctx), Some((1, 5, 9)));
    let shelf = app.control_rects["Storage Bins Shelf"].center();
    drag(&mut app, &ctx, inside, shelf, Modifiers::ALT, 0.5);
    assert_eq!(app.session.document.paragraphs[0].text, line);
    let bin = &app.session.document.storage_bins[0];
    assert_eq!(bin.blocks[0].text, "Café");
    let copy = bin.id;

    drag(&mut app, &ctx, inside, shelf, Modifiers::NONE, 0.8);
    assert_eq!(
        app.session.document.paragraphs[0].text,
        "Save  for Act Two."
    );
    let cut = app.session.document.storage_bins[1].id;
    assert_eq!(app.session.document.storage_bins[1].blocks[0].text, "Café");
    frame(&mut app, &ctx, vec![], Modifiers::NONE, 0.9);
    let first = app.control_rects[&format!("Storage Bin {copy} Card")];
    let second = app.control_rects[&format!("Storage Bin {cut} Card")];
    assert!(app.control_rects["Storage Bins Shelf"].contains_rect(second));
    drag(
        &mut app,
        &ctx,
        second.center(),
        first.center_top() + egui::vec2(0.0, 1.0),
        Modifiers::NONE,
        1.0,
    );
    assert_eq!(app.session.document.storage_bins[0].id, cut);

    frame(&mut app, &ctx, vec![], Modifiers::NONE, 1.1);
    let card = app.control_rects[&format!("Storage Bin {cut} Card")].center();
    click(&mut app, &ctx, card, 1.3);
    click(&mut app, &ctx, card, 1.4);
    frame(
        &mut app,
        &ctx,
        vec![Event::Text("NEW".into())],
        Modifiers::NONE,
        1.5,
    );
    let edited = app.session.document.storage_bins[0].blocks[0].text.clone();
    assert!(edited.contains("NEW"), "{edited:?}");
    assert_eq!(
        app.session.document.paragraphs[0].text,
        "Save  for Act Two."
    );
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
        Modifiers::NONE,
        1.6,
    );
    let output = frame(&mut app, &ctx, vec![], Modifiers::NONE, 1.7);
    let card = app.control_rects[&format!("Storage Bin {cut} Card")].center();
    let destination = text_pos(&output, "Next beat.", 5);
    drag(&mut app, &ctx, card, destination, Modifiers::NONE, 1.8);
    assert_eq!(
        app.session.document.paragraphs[1].text,
        format!("Next {edited}beat.")
    );
    assert_eq!(app.session.document.storage_bins.len(), 1);

    frame(&mut app, &ctx, vec![], Modifiers::NONE, 1.9);
    let delete = app.control_rects[&format!("Storage Bin {copy} Delete")];
    assert!(app.control_rects["Storage Bins Shelf"].contains_rect(delete));
    click(&mut app, &ctx, delete.center(), 2.1);
    assert!(app.session.document.storage_bins.is_empty());
    assert!(app.session.undo());
    assert_eq!(app.session.document.storage_bins[0].id, copy);
    assert!(app.session.undo());
    assert_eq!(app.session.document.paragraphs[1].text, "Next beat.");
    assert_eq!(app.session.document.storage_bins[0].id, cut);
}

#[test]
fn storage_bin_preview_follows_drag_then_flies_to_the_new_card() {
    let (mut app, ctx, output) = open_storage_bins(View::Writing);
    let line = "Save Café for Act Two.";
    let start = text_pos(&output, line, 5);
    let inside = text_pos(&output, line, 7);
    let end = text_pos(&output, line, 9);
    drag(&mut app, &ctx, start, end, Modifiers::NONE, 0.3);
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(inside),
            button(inside, true, Modifiers::NONE),
        ],
        Modifiers::NONE,
        0.5,
    );
    let shelf = app.control_rects["Storage Bins Shelf"].center();
    let between = inside.lerp(shelf, 0.5);
    let dragging = frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(between)],
        Modifiers::NONE,
        0.53,
    );
    let over_shelf = frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(shelf)],
        Modifiers::NONE,
        0.6,
    );
    let preview = |frame: &egui::FullOutput| {
        frame
            .shapes
            .iter()
            .rev()
            .find_map(|entry| match &entry.shape {
                egui::Shape::Text(shape) if shape.galley.text() == "Café" => Some(shape.pos),
                _ => None,
            })
            .unwrap()
    };
    assert!(preview(&over_shelf).distance(shelf) < 60.0);
    assert!(preview(&dragging).distance(between) < 60.0);
    assert_eq!(app.session.document.paragraphs[0].text, line);

    let dropped = frame(
        &mut app,
        &ctx,
        vec![button(shelf, false, Modifiers::NONE)],
        Modifiers::NONE,
        0.61,
    );
    assert_eq!(
        app.session.document.paragraphs[0].text,
        "Save  for Act Two."
    );
    let bin = app.session.document.storage_bins[0].id;
    let landing = frame(&mut app, &ctx, vec![], Modifiers::NONE, 0.73);
    let resting = app.control_rects[&format!("Storage Bin {bin} Card")].center_top();
    assert!(preview(&landing).distance(resting) < preview(&dropped).distance(resting));

    let settled = frame(&mut app, &ctx, vec![], Modifiers::NONE, 0.93);
    assert!(app.storage_bin_motion.is_none());
    assert!(preview(&settled).distance(resting) < 25.0);
}

#[test]
fn storage_bin_preview_disappears_on_cancel_and_respects_disabled_animation() {
    let (mut app, ctx, output) = open_storage_bins(View::Writing);
    let line = "Save Café for Act Two.";
    let start = text_pos(&output, line, 5);
    let inside = text_pos(&output, line, 7);
    let end = text_pos(&output, line, 9);
    drag(&mut app, &ctx, start, end, Modifiers::NONE, 0.3);
    let outside = egui::pos2(80.0, 700.0);
    frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(inside),
            button(inside, true, Modifiers::NONE),
        ],
        Modifiers::NONE,
        0.5,
    );
    frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(outside)],
        Modifiers::NONE,
        0.53,
    );
    assert!(app.storage_bin_motion.is_some());
    frame(
        &mut app,
        &ctx,
        vec![button(outside, false, Modifiers::NONE)],
        Modifiers::NONE,
        0.6,
    );
    assert!(app.storage_bin_motion.is_none());
    assert!(app.session.document.storage_bins.is_empty());
    assert_eq!(app.session.document.paragraphs[0].text, line);

    ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
    let shelf = app.control_rects["Storage Bins Shelf"].center();
    drag(&mut app, &ctx, inside, shelf, Modifiers::ALT, 0.8);
    assert!(app.storage_bin_motion.is_none());
    assert_eq!(app.session.document.storage_bins[0].blocks[0].text, "Café");
    assert_eq!(app.session.document.paragraphs[0].text, line);
}

#[test]
fn storage_bins_preserve_paragraph_types_and_save_with_document() {
    let mut document = Document {
        paragraphs: vec![
            Paragraph::new(1, Element::SceneHeading, "INT. CAFE - DAY"),
            Paragraph::new(2, Element::Character, "MIRA"),
            Paragraph::new(3, Element::Dialogue, "Café?"),
            Paragraph::new(4, Element::Action, "Quiet room."),
        ],
        next_id: 5,
        ..Document::default()
    };
    document.paragraphs[2]
        .style_ranges
        .push(scrupulous_studio_doc::TextStyleRange {
            start: 0,
            end: 4,
            style: TextStyle {
                italic: true,
                ..TextStyle::default()
            },
        });
    let mut session = Session::new(document).unwrap();
    session
        .execute(Command::EditStorageBins {
            edit: StorageBinEdit::Store {
                start: (1, 0),
                end: (3, 5),
                before: None,
                copy: false,
            },
        })
        .unwrap();
    assert_eq!(session.document.paragraphs.len(), 1);
    let path = std::path::Path::new("Script.scrupulous");
    let bytes = scrupulous_switcher::encode(path, &session.document).unwrap();
    let doc = scrupulous_switcher::decode(path, &bytes).unwrap();
    assert_eq!(doc.storage_bins, session.document.storage_bins);
    let before = session.document.clone();
    let id = session.document.storage_bins[0].id;
    assert!(
        session
            .execute(Command::EditStorageBins {
                edit: StorageBinEdit::Insert {
                    id,
                    at: (4, usize::MAX),
                }
            })
            .is_err()
    );
    assert_eq!(session.document, before);

    session
        .execute(Command::EditStorageBins {
            edit: StorageBinEdit::Insert { id, at: (4, 6) },
        })
        .unwrap();
    let actual: Vec<_> = session
        .document
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str()))
        .collect();
    assert_eq!(
        actual,
        vec![
            (Element::Action, "Quiet "),
            (Element::SceneHeading, "INT. CAFE - DAY"),
            (Element::Character, "MIRA"),
            (Element::Dialogue, "Café?"),
            (Element::Action, "room."),
        ]
    );
    assert!(session.document.paragraphs[3].style_ranges[0].style.italic);
    assert!(session.document.storage_bins.is_empty());
    assert!(session.undo());
    assert_eq!(session.document, before);
}
