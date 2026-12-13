use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, Id, Storyboard, StoryboardScene, StoryboardShot, VectorShape,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case", deny_unknown_fields)]
pub enum StoryboardEdit {
    AddScene,
    SetHeading {
        scene: Id,
        heading: String,
    },
    DeleteScene {
        scene: Id,
    },
    MoveScene {
        scene: Id,
        before: Option<Id>,
    },
    AddShot {
        scene: Id,
        after: Option<Id>,
    },
    SetShotText {
        shot: Id,
        action: String,
        dialogue: String,
    },
    SetDrawing {
        shot: Id,
        shapes: Vec<VectorShape>,
    },
    SetDrawingStyle {
        shot: Id,
        shapes: Vec<VectorShape>,
    },
    DeleteShot {
        shot: Id,
    },
    DuplicateShot {
        shot: Id,
    },
    MoveShot {
        shot: Id,
        scene: Id,
        before: Option<Id>,
    },
}

fn missing() -> Error {
    Error::Invalid("Storyboard scene or shot is missing".into())
}

fn shot_mut(board: &mut Storyboard, id: Id) -> Result<&mut StoryboardShot> {
    board
        .scenes
        .iter_mut()
        .flat_map(|scene| &mut scene.shots)
        .find(|shot| shot.id == id)
        .ok_or_else(missing)
}

pub(crate) fn apply(document: &mut Document, edit: StoryboardEdit) -> Result<()> {
    let board = document.storyboard.as_mut().ok_or_else(missing)?;
    match edit {
        StoryboardEdit::AddScene => {
            let id = board.allocate_id()?;
            let shot_id = board.allocate_id()?;
            board.scenes.push(StoryboardScene {
                id,
                heading: String::new(),
                shots: vec![StoryboardShot::new(shot_id)],
            });
        }
        StoryboardEdit::SetHeading { scene, heading } => {
            board
                .scenes
                .iter_mut()
                .find(|entry| entry.id == scene)
                .ok_or_else(missing)?
                .heading = heading;
        }
        StoryboardEdit::DeleteScene { scene } => {
            let index = board
                .scenes
                .iter()
                .position(|entry| entry.id == scene)
                .ok_or_else(missing)?;
            board.scenes.remove(index);
        }
        StoryboardEdit::MoveScene { scene, before } => {
            if before == Some(scene) {
                return Ok(());
            }
            let index = board
                .scenes
                .iter()
                .position(|entry| entry.id == scene)
                .ok_or_else(missing)?;
            let entry = board.scenes.remove(index);
            let target = match before {
                Some(id) => board
                    .scenes
                    .iter()
                    .position(|entry| entry.id == id)
                    .ok_or_else(missing)?,
                None => board.scenes.len(),
            };
            board.scenes.insert(target, entry);
        }
        StoryboardEdit::AddShot { scene, after } => {
            let id = board.allocate_id()?;
            let entry = board
                .scenes
                .iter_mut()
                .find(|entry| entry.id == scene)
                .ok_or_else(missing)?;
            let target = match after {
                Some(id) => {
                    entry
                        .shots
                        .iter()
                        .position(|shot| shot.id == id)
                        .ok_or_else(missing)?
                        + 1
                }
                None => entry.shots.len(),
            };
            entry.shots.insert(target, StoryboardShot::new(id));
        }
        StoryboardEdit::SetShotText {
            shot,
            action,
            dialogue,
        } => {
            let entry = shot_mut(board, shot)?;
            entry.action = action;
            entry.dialogue = dialogue;
        }
        StoryboardEdit::SetDrawing { shot, shapes }
        | StoryboardEdit::SetDrawingStyle { shot, shapes } => {
            shot_mut(board, shot)?.shapes = shapes
        }
        StoryboardEdit::DeleteShot { shot } => {
            let scene = board
                .scenes
                .iter_mut()
                .find(|scene| scene.shots.iter().any(|entry| entry.id == shot))
                .ok_or_else(missing)?;
            scene.shots.retain(|entry| entry.id != shot);
        }
        StoryboardEdit::DuplicateShot { shot } => {
            let id = board.allocate_id()?;
            let scene = board
                .scenes
                .iter_mut()
                .find(|scene| scene.shots.iter().any(|entry| entry.id == shot))
                .ok_or_else(missing)?;
            let index = scene
                .shots
                .iter()
                .position(|entry| entry.id == shot)
                .ok_or_else(missing)?;
            let mut duplicate = scene.shots[index].clone();
            duplicate.id = id;
            scene.shots.insert(index + 1, duplicate);
        }
        StoryboardEdit::MoveShot {
            shot,
            scene,
            before,
        } => {
            if before == Some(shot) {
                return Ok(());
            }
            let source = board
                .scenes
                .iter_mut()
                .find(|scene| scene.shots.iter().any(|entry| entry.id == shot))
                .ok_or_else(missing)?;
            let index = source
                .shots
                .iter()
                .position(|entry| entry.id == shot)
                .ok_or_else(missing)?;
            let entry = source.shots.remove(index);
            let target = board
                .scenes
                .iter_mut()
                .find(|entry| entry.id == scene)
                .ok_or_else(missing)?;
            let index = match before {
                Some(id) => target
                    .shots
                    .iter()
                    .position(|entry| entry.id == id)
                    .ok_or_else(missing)?,
                None => target.shots.len(),
            };
            target.shots.insert(index, entry);
        }
    }
    Ok(())
}
