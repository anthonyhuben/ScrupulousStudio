//! Reproducible CPU frame/typing measurements, without opening or modifying a user document.
use scrupulous_studio_doc::{Document, Element, Paragraph};
use scrupulous_studio_engine::{Command, Session};
use scrupulous_studio_ui::{ScriptApp, SplitView};
use std::time::{Duration, Instant};

fn report(label: &str, times: &mut [Duration]) {
    times.sort();
    let mean = times.iter().sum::<Duration>().as_secs_f64() * 1000.0 / times.len() as f64;
    let p95 = times[times.len() * 95 / 100].as_secs_f64() * 1000.0;
    println!("{label}: mean {mean:.2} ms; p95 {p95:.2} ms");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let pages = args
        .iter()
        .find_map(|s| s.strip_prefix("--pages="))
        .unwrap_or("105")
        .parse::<usize>()?;
    if !(1..=1000).contains(&pages) {
        return Err("--pages must be between 1 and 1000".into());
    }
    let locked = args.iter().any(|s| s == "--locked");
    let mut doc = Document {
        paragraphs: Vec::new(),
        ..Default::default()
    };
    let mut id = 1;
    for page in 0..pages {
        let mut push = |kind, text: String| {
            doc.paragraphs.push(Paragraph::new(id, kind, text));
            id += 1;
        };
        if page > 0 && !locked {
            push(Element::PageBreak, String::new());
        }
        push(Element::SceneHeading, format!("INT. STUDIO {page} - DAY"));
        for beat in 0..4 {
            push(
                Element::Action,
                format!(
                    "Mira crosses the room and studies the photograph. The light fades through the window as the distant train passes. Beat {beat}."
                ),
            );
            push(Element::Character, "MIRA".into());
            push(Element::Dialogue, "We have enough time to find the answer. Bring the photograph and meet me at the station before the train arrives.".into());
        }
    }
    doc.next_id = id;
    doc.show_scene_numbers = true;
    if locked {
        doc.locked_pages = doc
            .paragraphs
            .iter()
            .filter(|p| p.kind == Element::SceneHeading)
            .enumerate()
            .map(|(page, p)| scrupulous_studio_doc::LockedPage {
                paragraph: p.id,
                offset: 0,
                label: (page + 1).to_string(),
                level: 0,
            })
            .collect();
    }
    if args.iter().any(|s| s == "--production") {
        doc.standard_revision_sets()?;
        let revisions: Vec<_> = doc.revisions.iter().map(|r| r.id).collect();
        doc.active_revision = revisions.last().copied();
        doc.revision_settings.enabled = true;
        doc.revision_settings.display = scrupulous_studio_doc::RevisionDisplay::All;
        for (index, p) in doc
            .paragraphs
            .iter_mut()
            .enumerate()
            .filter(|(_, p)| !p.text.is_empty())
        {
            let len = p.text.chars().count();
            p.revision_ranges = vec![
                scrupulous_studio_doc::RevisionRange {
                    start: 0,
                    end: len / 3,
                    revision: revisions[index % revisions.len()],
                },
                scrupulous_studio_doc::RevisionRange {
                    start: len / 2,
                    end: len,
                    revision: revisions[(index + 1) % revisions.len()],
                },
            ];
        }
    }
    let started = Instant::now();
    let session = Session::new(doc)?;
    println!(
        "{} pages; {} paragraphs; session load {:.2} ms",
        session.layout.pages.len(),
        session.document.paragraphs.len(),
        started.elapsed().as_secs_f64() * 1000.0
    );
    if let Some(path) = args.iter().find_map(|s| s.strip_prefix("--output=")) {
        scrupulous_studio_engine::io::write(std::path::Path::new(path), &session.document)?;
    }
    let mut app = ScriptApp::new(session);
    app.show_invisibles = args.iter().any(|s| s == "--invisibles");
    if args.iter().any(|s| s == "--split") {
        app.split_view = SplitView::Vertical;
    }
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, app.dark);
    let mut time = 0.0;
    let mut frame = |app: &mut ScriptApp, events| {
        time += 1.0 / 60.0;
        let start = Instant::now();
        let _ = ctx.run_ui(
            egui::RawInput {
                events,
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1410.0, 861.0),
                )),
                ..Default::default()
            },
            |ui| app.ui(ui),
        );
        start.elapsed()
    };
    println!(
        "Cold frame {:.2} ms",
        frame(&mut app, vec![]).as_secs_f64() * 1000.0
    );
    let mut idle: Vec<_> = (0..12).map(|_| frame(&mut app, vec![])).collect();
    report("Warm idle frames", &mut idle);
    let last = app
        .session
        .document
        .paragraphs
        .last()
        .ok_or("Missing fixture text")?
        .id;
    app.select(last);
    let mut jump: Vec<_> = (0..4).map(|_| frame(&mut app, vec![])).collect();
    report("Jump to last page", &mut jump);
    let mut typing: Vec<_> = (0..12)
        .map(|_| frame(&mut app, vec![egui::Event::Text(" More".into())]))
        .collect();
    report("Typing frames", &mut typing);
    if !app
        .session
        .document
        .paragraph(last)
        .is_some_and(|p| p.text.ends_with(" More"))
    {
        return Err("Typing did not reach the final paragraph".into());
    }
    let mut engine = Vec::new();
    for _ in 0..12 {
        let text = format!(
            "{} edited",
            app.session
                .document
                .paragraph(last)
                .ok_or("Missing text")?
                .text
        );
        let start = Instant::now();
        app.session.execute(Command::SetText { id: last, text })?;
        engine.push(start.elapsed());
    }
    report("Engine text edits", &mut engine);
    let first = app.session.document.paragraphs[0].id;
    app.select(first);
    for _ in 0..4 {
        frame(&mut app, vec![]);
    }
    let mut scrolling: Vec<_> = (0..24)
        .map(|_| {
            frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(egui::pos2(600.0, 500.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -600.0),
                        modifiers: egui::Modifiers::NONE,
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                    },
                ],
            )
        })
        .collect();
    report("Scrolling frames", &mut scrolling);
    if args.iter().any(|s| s == "--bulk") {
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        frame(&mut app, vec![key(egui::Key::A)]);
        let generation = app.session.generation;
        let duration = frame(&mut app, vec![key(egui::Key::B)]);
        println!(
            "Format entire script: {:.2} ms; {} document updates",
            duration.as_secs_f64() * 1000.0,
            app.session.generation - generation
        );
        if !app
            .session
            .document
            .paragraphs
            .iter()
            .filter(|p| !p.text.is_empty())
            .all(|p| p.text.starts_with("**") && p.text.ends_with("**"))
        {
            return Err("Bulk formatting did not reach every paragraph".into());
        }
    }
    if args.iter().any(|s| s == "--history") {
        let mut history = Vec::new();
        for edit in 0..80 {
            app.session.end_typing_group();
            let start = Instant::now();
            app.session.execute(Command::SetText {
                id: last,
                text: format!("A distinct undo group numbered {edit}."),
            })?;
            if edit >= 64 {
                history.push(start.elapsed());
            }
        }
        report("Edits with retained undo history", &mut history);
        let mut undo = Vec::new();
        while app.session.can_undo() {
            let start = Instant::now();
            app.session.undo();
            undo.push(start.elapsed());
        }
        report("Undo frames", &mut undo);
    }
    Ok(())
}
