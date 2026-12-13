//! Independent project and production models derived from the public Story manual.
use crate::{Document, Error, Id, MAX_FILE_BYTES};
use serde::{Deserialize, Serialize};

/// Story-level eight-beat arc required by the AI screenplay planning workflow.
/// Each field records one plot point in the story's overall journey.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoryEmbryo {
    /// The protagonist and their familiar starting situation.
    pub zone_of_comfort: String,
    /// What the protagonist wants.
    pub want: String,
    /// The unfamiliar situation that disrupts the protagonist's routine.
    pub unfamiliar_situation: String,
    /// How the protagonist adapts to the unfamiliar situation.
    pub adaptation: String,
    /// How the protagonist gets what they wanted.
    pub get_what_they_wanted: String,
    /// The significant price or consequence of getting what they wanted.
    pub heavy_price: String,
    /// How the protagonist returns to their familiar situation, literally or thematically.
    pub return_to_familiar_situation: String,
    /// How the protagonist has changed by the end.
    pub having_changed: String,
}

impl StoryEmbryo {
    pub fn plot_points(&self) -> [(&'static str, &str); 8] {
        [
            ("zone_of_comfort", &self.zone_of_comfort),
            ("want", &self.want),
            ("unfamiliar_situation", &self.unfamiliar_situation),
            ("adaptation", &self.adaptation),
            ("get_what_they_wanted", &self.get_what_they_wanted),
            ("heavy_price", &self.heavy_price),
            (
                "return_to_familiar_situation",
                &self.return_to_familiar_situation,
            ),
            ("having_changed", &self.having_changed),
        ]
    }

    pub fn is_complete(&self) -> bool {
        self.plot_points()
            .iter()
            .all(|(_, point)| !point.trim().is_empty())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentKind {
    #[default]
    Screenplay,
    Novel,
    AcademicWriting,
    FreeForm,
    Storyboard,
    PitchDeck,
}

impl DocumentKind {
    pub fn is_screenplay(self) -> bool {
        matches!(self, Self::Screenplay)
    }

    pub fn is_novel(self) -> bool {
        matches!(self, Self::Novel)
    }

    pub fn is_academic_writing(self) -> bool {
        matches!(self, Self::AcademicWriting)
    }

    /// Long-form prose modes share document export and editor behavior.
    pub fn is_long_form(self) -> bool {
        matches!(self, Self::Novel | Self::AcademicWriting)
    }

    pub fn is_visual_workspace(self) -> bool {
        matches!(self, Self::Storyboard | Self::PitchDeck)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Screenplay => "Screenplay",
            Self::Novel => "Novel",
            Self::AcademicWriting => "Academic Writing",
            Self::FreeForm => "Free form",
            Self::Storyboard => "Storyboard",
            Self::PitchDeck => "Pitch Deck",
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneMapping {
    pub intention: String,
    pub obstacle: String,
    pub reaction: String,
    /// Scene-level three-act plan, attached to the same stable scene heading ID.
    pub three_act: SceneThreeAct,
    /// Board coordinates; absent positions follow screenplay order automatically.
    pub position: Option<[f32; 2]>,
}

/// Compact scene arc, answered before writing the scene's screenplay paragraphs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneThreeAct {
    pub act_one: SceneActOne,
    pub act_two: SceneActTwo,
    pub act_three: SceneActThree,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneActOne {
    pub entry: String,
    pub first_move: String,
    pub turn: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneActTwo {
    pub tactic: String,
    pub complication: String,
    pub turn: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneActThree {
    pub climax: String,
    pub outcome: String,
    pub exit_state: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneProduction {
    pub story_day: u32,
    pub time_of_day: String,
    pub story_date: String,
    pub studio: bool,
    pub running_seconds: u32,
    pub extras: String,
    pub notes: String,
    pub budget: String,
    pub act: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub id: Id,
    pub paragraph: Id,
    pub category: String,
    pub item: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptVersion {
    pub id: Id,
    pub name: String,
    pub snapshot: std::sync::Arc<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}
impl ScriptVersion {
    pub fn new(
        id: Id,
        name: impl Into<String>,
        snapshot: impl Into<std::sync::Arc<str>>,
        timestamp: Option<String>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            snapshot: snapshot.into(),
            timestamp,
        }
    }

    pub fn display_name(&self) -> &str {
        &self.name
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ScheduleEntry {
    Scene {
        scene: Id,
        day: u32,
        minutes: u32,
    },
    Break {
        label: String,
        day: u32,
        minutes: u32,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectDocument {
    pub id: Id,
    pub title: String,
    /// Shared immutable document data so library snapshots stay cheap to clone.
    /// Mutations use `Arc::make_mut` to preserve copy-on-write isolation.
    pub document: std::sync::Arc<Document>,
    #[serde(default)]
    pub path: Option<std::path::PathBuf>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: Id,
    pub name: String,
    pub category: String,
    pub archived: bool,
    pub documents: Vec<ProjectDocument>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub projects: Vec<Project>,
    pub next_id: Id,
}
impl Library {
    pub fn from_document(document: Document) -> Self {
        let category = match document.kind {
            DocumentKind::Storyboard => "Storyboards",
            DocumentKind::PitchDeck => "Pitch Decks",
            DocumentKind::Novel => "Novels",
            DocumentKind::AcademicWriting => "Academic Papers",
            DocumentKind::FreeForm => "Free form",
            DocumentKind::Screenplay => "Screenplays",
        };
        let name = if document.title_page.title.starts_with("Untitled") {
            "Untitled Project".into()
        } else {
            document.title_page.title.clone()
        };
        Self {
            projects: vec![Project {
                id: 1,
                name,
                category: category.into(),
                archived: false,
                documents: vec![ProjectDocument {
                    id: 2,
                    title: document.title_page.title.clone(),
                    document: std::sync::Arc::new(document),
                    path: None,
                }],
            }],
            next_id: 3,
        }
    }
    pub fn id(&mut self) -> Result<Id, Error> {
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| Error("Project identifier limit reached".into()))?;
        Ok(id)
    }
    pub fn validate(&self) -> Result<(), Error> {
        let mut ids = std::collections::BTreeSet::new();
        let mut size = 0usize;
        if self.projects.is_empty() || self.projects.len() > 1000 {
            return Err(Error("Library must have 1–1000 projects".into()));
        }
        for p in &self.projects {
            if p.id == 0 || p.id >= self.next_id || !ids.insert(p.id) || p.documents.len() > 1000 {
                return Err(Error(
                    "Invalid project identifiers or document count".into(),
                ));
            }
            size = size.saturating_add(p.name.len() + p.category.len() + 128);
            for d in &p.documents {
                if d.id == 0 || d.id >= self.next_id || !ids.insert(d.id) {
                    return Err(Error("Invalid document identifier in project".into()));
                }
                d.document.validate()?;
                size = size.saturating_add(d.document.estimated_bytes() + d.title.len() + 64);
            }
        }
        if size > MAX_FILE_BYTES {
            return Err(Error("Project library exceeds 16 MiB".into()));
        }
        Ok(())
    }
}
