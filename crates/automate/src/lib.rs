//! Local AI workflows for the Scrupulous desktop application.
#![cfg(not(target_family = "wasm"))]

mod ai_workstation;
mod model_download;
mod subtitle_video;
mod transcription;
mod video_action;
mod video_progress;
mod video_review;

pub use ai_workstation::{
    AiWorkstation, QuickQueryModel, run_if_requested as run_scene_writing_worker,
};
pub use transcription::TranscriptionPanel;
pub use video_action::run_if_requested as run_video_action_worker;
pub use video_review::VideoReview;
