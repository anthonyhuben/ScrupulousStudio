//! Resolution-independent artwork and scene-grouped shot panels.
use crate::{Color, Document, DocumentKind, Error, Id, TitlePage};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingTool {
    Pencil,
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Bezier,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BezierHandles {
    pub incoming: Option<[f32; 2]>,
    pub outgoing: Option<[f32; 2]>,
    pub smooth: bool,
}

fn identity_transform() -> [f32; 6] {
    [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
}
fn full_opacity() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VectorShape {
    pub tool: DrawingTool,
    /// Coordinates in normalized panel space, independent of the displayed panel size.
    pub points: Vec<[f32; 2]>,
    pub color: Color,
    /// Stroke width at a reference panel width of 640 points.
    pub width: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handles: Vec<BezierHandles>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub fill: Option<Color>,
    #[serde(default = "full_opacity")]
    pub opacity: f32,
    #[serde(default = "identity_transform")]
    pub transform: [f32; 6],
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub arrow_end: bool,
}

impl Default for VectorShape {
    fn default() -> Self {
        Self {
            tool: DrawingTool::Pencil,
            points: vec![[0.0, 0.0]],
            color: Color(25, 28, 32),
            width: 3.0,
            handles: Vec::new(),
            closed: false,
            fill: None,
            opacity: 1.0,
            transform: identity_transform(),
            hidden: false,
            locked: false,
            arrow_end: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryboardShot {
    pub id: Id,
    pub action: String,
    pub dialogue: String,
    pub shapes: Vec<VectorShape>,
}

impl StoryboardShot {
    pub fn new(id: Id) -> Self {
        Self {
            id,
            action: String::new(),
            dialogue: String::new(),
            shapes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryboardScene {
    pub id: Id,
    pub heading: String,
    pub shots: Vec<StoryboardShot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Storyboard {
    pub scenes: Vec<StoryboardScene>,
    /// Storyboard identifiers have their own namespace, preserved across reorderings.
    pub next_id: Id,
}

impl Default for Storyboard {
    fn default() -> Self {
        Self {
            scenes: vec![StoryboardScene {
                id: 1,
                heading: String::new(),
                shots: vec![StoryboardShot::new(2)],
            }],
            next_id: 3,
        }
    }
}

impl Storyboard {
    pub fn allocate_id(&mut self) -> Result<Id, Error> {
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| Error("Storyboard identifier limit reached".into()))?;
        Ok(id)
    }

    pub fn shot_count(&self) -> usize {
        self.scenes.iter().map(|scene| scene.shots.len()).sum()
    }

    pub fn estimated_bytes(&self) -> usize {
        32 + self
            .scenes
            .iter()
            .map(|scene| {
                scene.heading.len()
                    + 64
                    + scene
                        .shots
                        .iter()
                        .map(|shot| {
                            shot.action.len()
                                + shot.dialogue.len()
                                + 96
                                + shot
                                    .shapes
                                    .iter()
                                    .map(|shape| {
                                        128 + shape.points.len() * 32 + shape.handles.len() * 80
                                    })
                                    .sum::<usize>()
                        })
                        .sum::<usize>()
            })
            .sum::<usize>()
    }

    pub fn validate(&self) -> Result<(), Error> {
        let mut ids = HashSet::new();
        let valid_text = |text: &str| text.len() <= 512 * 1024 && !text.contains('\0');
        if self.scenes.len() > 5_000 || self.shot_count() > 10_000 || self.next_id == 0 {
            return Err(Error("Storyboard exceeds the scene or shot limit".into()));
        }
        for scene in &self.scenes {
            if !valid_text(&scene.heading) || scene.heading.contains(['\n', '\r']) {
                return Err(Error("Invalid storyboard scene heading".into()));
            }
            for id in std::iter::once(scene.id).chain(scene.shots.iter().map(|shot| shot.id)) {
                if id == 0 || id >= self.next_id || !ids.insert(id) {
                    return Err(Error("Invalid or duplicate storyboard identifier".into()));
                }
            }
            for shot in &scene.shots {
                if !valid_text(&shot.action)
                    || !valid_text(&shot.dialogue)
                    || shot.shapes.len() > 10_000
                {
                    return Err(Error(
                        "Storyboard shot text or drawing exceeds the limit".into(),
                    ));
                }
                for shape in &shot.shapes {
                    if !shape.width.is_finite()
                        || !(0.0..=40.0).contains(&shape.width)
                        || shape.points.is_empty()
                        || shape.points.len() > 4_096
                        || (!matches!(shape.tool, DrawingTool::Pencil | DrawingTool::Bezier)
                            && shape.points.len() != 2)
                        || (shape.tool == DrawingTool::Bezier
                            && (shape.points.len() < 2
                                || shape.handles.len() != shape.points.len()))
                        || (shape.tool != DrawingTool::Bezier && !shape.handles.is_empty())
                        || !shape.opacity.is_finite()
                        || !(0.0..=1.0).contains(&shape.opacity)
                        || shape
                            .transform
                            .iter()
                            .any(|value| !value.is_finite() || value.abs() > 1_000.0)
                        || (shape.transform[0] * shape.transform[3]
                            - shape.transform[1] * shape.transform[2])
                            .abs()
                            < 0.00000001
                        || shape
                            .handles
                            .iter()
                            .flat_map(|handles| [handles.incoming, handles.outgoing])
                            .flatten()
                            .flatten()
                            .any(|value| !value.is_finite() || !(-4.0..=5.0).contains(&value))
                        || shape.points.iter().flatten().any(|value| {
                            !value.is_finite()
                                || !(if shape.tool == DrawingTool::Bezier {
                                    -4.0..=5.0
                                } else {
                                    0.0..=1.0
                                })
                                .contains(value)
                        })
                    {
                        return Err(Error("Invalid storyboard vector shape".into()));
                    }
                }
            }
        }
        Ok(())
    }
}

impl Document {
    pub fn new_storyboard() -> Self {
        Self {
            kind: DocumentKind::Storyboard,
            storyboard: Some(Storyboard::default()),
            title_page: TitlePage {
                title: "Untitled Storyboard".into(),
                ..TitlePage::default()
            },
            ..Self::default()
        }
    }
}
