//! Render the storyboard workspace without opening a desktop window.
use scrupulous_studio_doc::{Color, DrawingTool, VectorShape};
use scrupulous_studio_engine::{Command, Session, StoryboardEdit};
use scrupulous_studio_ui::ScriptApp;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args
        .first()
        .ok_or("Usage: storyboard OUTPUT.png [WIDTH] [dark]")?;
    let mut session = Session::blank_storyboard();
    let mut edit = |edit| session.execute(Command::EditStoryboard { edit });
    edit(StoryboardEdit::SetHeading {
        scene: 1,
        heading: "INT. TRAIN STATION - NIGHT".into(),
    })?;
    edit(StoryboardEdit::SetShotText { shot: 2, action: "Wide shot. Mira crosses the empty station toward a single lit ticket window. Rain streaks the glass behind her.".into(), dialogue: "MIRA\nIs there still a train tonight?".into() })?;
    let shape = |tool, points| VectorShape {
        tool,
        points,
        color: Color(40, 46, 52),
        width: 3.0,
        ..Default::default()
    };
    edit(StoryboardEdit::SetDrawing {
        shot: 2,
        shapes: vec![
            shape(DrawingTool::Line, vec![[0.04, 0.8], [0.96, 0.8]]),
            shape(DrawingTool::Rectangle, vec![[0.58, 0.18], [0.91, 0.65]]),
            shape(DrawingTool::Line, vec![[0.745, 0.18], [0.745, 0.65]]),
            shape(DrawingTool::Line, vec![[0.58, 0.45], [0.91, 0.45]]),
            shape(DrawingTool::Ellipse, vec![[0.29, 0.30], [0.36, 0.42]]),
            shape(DrawingTool::Line, vec![[0.325, 0.42], [0.325, 0.62]]),
            shape(
                DrawingTool::Pencil,
                vec![[0.25, 0.53], [0.325, 0.47], [0.40, 0.53]],
            ),
            shape(
                DrawingTool::Pencil,
                vec![[0.27, 0.78], [0.325, 0.62], [0.38, 0.78]],
            ),
            VectorShape {
                tool: DrawingTool::Arrow,
                points: vec![[0.40, 0.67], [0.56, 0.67]],
                color: Color(34, 113, 111),
                width: 3.0,
                ..Default::default()
            },
        ],
    })?;
    edit(StoryboardEdit::AddShot {
        scene: 1,
        after: None,
    })?;
    edit(StoryboardEdit::SetShotText {
        shot: 3,
        action: "Close-up. The station attendant looks up from his newspaper.".into(),
        dialogue: "ATTENDANT\nDepends where you're going.".into(),
    })?;
    edit(StoryboardEdit::AddScene)?;
    edit(StoryboardEdit::SetHeading {
        scene: 4,
        heading: "EXT. PLATFORM - NIGHT".into(),
    })?;
    let vectors = args.iter().any(|arg| arg == "vectors");
    if vectors {
        let curve = |points: Vec<[f32; 2]>, closed, fill, ink| {
            let n = points.len();
            let handles = (0..n)
                .map(|index| {
                    let previous = points[if index == 0 {
                        if closed { n - 1 } else { 0 }
                    } else {
                        index - 1
                    }];
                    let next = points[if index + 1 == n {
                        if closed { 0 } else { index }
                    } else {
                        index + 1
                    }];
                    let anchor = points[index];
                    let delta = [(next[0] - previous[0]) / 6.0, (next[1] - previous[1]) / 6.0];
                    scrupulous_studio_doc::BezierHandles {
                        incoming: Some([anchor[0] - delta[0], anchor[1] - delta[1]]),
                        outgoing: Some([anchor[0] + delta[0], anchor[1] + delta[1]]),
                        smooth: true,
                    }
                })
                .collect();
            VectorShape {
                tool: DrawingTool::Bezier,
                points,
                handles,
                closed,
                fill,
                color: ink,
                width: 3.0,
                ..Default::default()
            }
        };
        session.execute(Command::EditStoryboard {
            edit: StoryboardEdit::SetDrawing {
                shot: 2,
                shapes: vec![
                    VectorShape {
                        tool: DrawingTool::Rectangle,
                        points: vec![[0.03, 0.06], [0.97, 0.89]],
                        fill: Some(Color(233, 239, 244)),
                        width: 0.0,
                        ..Default::default()
                    },
                    VectorShape {
                        tool: DrawingTool::Rectangle,
                        points: vec![[0.59, 0.17], [0.91, 0.70]],
                        fill: Some(Color(49, 68, 88)),
                        width: 3.0,
                        ..Default::default()
                    },
                    shape(DrawingTool::Line, vec![[0.75, 0.17], [0.75, 0.70]]),
                    shape(DrawingTool::Line, vec![[0.59, 0.44], [0.91, 0.44]]),
                    curve(
                        vec![
                            [0.22, 0.80],
                            [0.24, 0.57],
                            [0.28, 0.47],
                            [0.27, 0.36],
                            [0.32, 0.29],
                            [0.38, 0.35],
                            [0.37, 0.46],
                            [0.43, 0.56],
                            [0.46, 0.80],
                        ],
                        true,
                        Some(Color(183, 204, 214)),
                        Color(44, 67, 80),
                    ),
                    VectorShape {
                        tool: DrawingTool::Ellipse,
                        points: vec![[0.285, 0.32], [0.365, 0.45]],
                        fill: Some(Color(237, 215, 192)),
                        width: 2.0,
                        ..Default::default()
                    },
                    curve(
                        vec![[0.25, 0.65], [0.32, 0.52], [0.40, 0.59], [0.48, 0.50]],
                        false,
                        None,
                        Color(34, 113, 111),
                    ),
                    VectorShape {
                        tool: DrawingTool::Arrow,
                        points: vec![[0.45, 0.74], [0.55, 0.74]],
                        color: Color(34, 113, 111),
                        width: 3.0,
                        ..Default::default()
                    },
                    shape(DrawingTool::Line, vec![[0.04, 0.83], [0.96, 0.83]]),
                ],
            },
        })?;
    }
    let mut app = ScriptApp::new(session);
    if vectors {
        app.select_storyboard_shape(2, 4, true);
    }
    app.native_menu = args.iter().any(|arg| arg == "native");
    let mixed = args.iter().any(|arg| arg == "mixed");
    app.dark = mixed || args.iter().any(|arg| arg == "dark");
    app.theme_mode = if mixed {
        scrupulous_studio_ui::ThemeMode::DarkWithLightPage
    } else if app.dark {
        scrupulous_studio_ui::ThemeMode::Dark
    } else {
        scrupulous_studio_ui::ThemeMode::Light
    };
    let width = args
        .get(1)
        .map(|arg| arg.parse())
        .transpose()?
        .unwrap_or(1440);
    scrupulous_studio_ui::snapshot::render_sized(
        &mut app,
        std::path::Path::new(path),
        [width, 950],
        false,
    )
}
