//! Render the subtitle editor toolbar without opening a desktop window.
use scrupulous_studio_doc::{Element, Paragraph, SubtitleTiming};
use scrupulous_studio_engine::Session;
use scrupulous_studio_ui::{ScriptApp, ThemeMode, View};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args
        .first()
        .ok_or("Usage: subtitle_toolbar OUTPUT.png [WIDTH] [dark]")?;
    let mut document = Session::blank_subtitles().document;
    document.title_page.title = "The Last Train".into();
    document.paragraphs = [
        ("Is there still a train tonight?", 1_000, 3_500),
        ("Depends where you're going.", 3_700, 6_200),
        ("Home. If it's not too late.", 6_400, 8_900),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (text, start_ms, end_ms))| {
        let mut cue = Paragraph::new(index as u64 + 1, Element::Dialogue, text);
        cue.subtitle_timing = Some(SubtitleTiming { start_ms, end_ms });
        cue
    })
    .collect();
    document.next_id = 4;
    let mut app = ScriptApp::new(Session::new(document)?);
    app.view = View::SubtitleEditor;
    app.native_menu = true;
    app.theme_mode = ThemeMode::Light;
    app.dark = false;
    if args.iter().any(|arg| arg == "mixed") {
        app.theme_mode = ThemeMode::DarkWithLightPage;
        app.dark = true;
    }
    if args.iter().any(|arg| arg == "dark") {
        app.theme_mode = ThemeMode::Dark;
        app.dark = true;
    }
    let width = args
        .get(1)
        .map(|arg| arg.parse())
        .transpose()?
        .unwrap_or(1000);
    scrupulous_studio_ui::snapshot::render_sized(
        &mut app,
        std::path::Path::new(path),
        [width, 720],
        false,
    )
}
