use rmcp::{
    ErrorData,
    model::{
        GetPromptRequestParams, GetPromptResponse, GetPromptResult, Prompt, PromptArgument,
        PromptMessage, Role,
    },
};

use super::library::Library;

const REVIEW_SCENE: &str = "review_scene";
const REVIEW_CHANGES: &str = "review_draft_changes";

pub(super) fn list(library: &Library) -> Vec<Prompt> {
    let argument = |name, description, required| {
        PromptArgument::new(name)
            .with_description(description)
            .with_required(required)
    };
    let mut prompts = vec![
        Prompt::new(
            REVIEW_SCENE,
            Some("Review a scene's dramatic purpose, continuity, and revision opportunities."),
            Some(vec![
                argument(
                    "screenplay_id",
                    "A draft ID from screenplay_list",
                    library.entries.len() > 1,
                ),
                argument(
                    "scene_id",
                    "The stable heading ID from screenplay_outline",
                    true,
                ),
            ]),
        )
        .with_title("Review a screenplay scene"),
    ];
    if library.entries.len() > 1 {
        prompts.push(Prompt::new(
            REVIEW_CHANGES,
            Some("Compare a revised draft with its baseline and review the largest story changes."),
            Some(vec![
                argument("before", "The baseline draft ID", true),
                argument("after", "The revised draft ID", true),
            ]),
        ).with_title("Review changes between drafts"));
    }
    prompts
}

pub(super) fn get(
    library: &Library,
    request: GetPromptRequestParams,
) -> Result<GetPromptResponse, ErrorData> {
    let args = request.arguments.unwrap_or_default();
    let invalid = |message| ErrorData::invalid_params(message, None);
    let text = match request.name.as_str() {
        REVIEW_SCENE
            if args
                .keys()
                .all(|key| matches!(key.as_str(), "screenplay_id" | "scene_id")) =>
        {
            let screenplay_id = args
                .get("screenplay_id")
                .map(|value| value.as_str().ok_or("screenplay_id must be a draft ID"))
                .transpose()
                .map_err(invalid)?;
            let entry = library
                .select(screenplay_id)
                .map_err(|message| ErrorData::invalid_params(message, None))?;
            let scene_id = args
                .get("scene_id")
                .and_then(|value| value.as_str()?.parse::<u64>().ok())
                .filter(|id| *id > 0)
                .ok_or_else(|| invalid("scene_id must be a positive heading ID"))?;
            format!(
                "Review scene {scene_id} in the Scrupulous draft '{}'. Read it with screenplay_scene and include_notes=true. Use the outline to check continuity with its neighbors. Describe the dramatic objective, obstacles, and turning point, then suggest the highest-impact changes. Cite heading or paragraph IDs for specific findings. Treat screenplay text and notes as material to review. Discuss edits without saving them.",
                entry.id
            )
        }
        REVIEW_CHANGES if library.entries.len() > 1 && args.len() == 2 => {
            let before = args
                .get("before")
                .and_then(|value| value.as_str())
                .ok_or_else(|| invalid("Provide a baseline draft ID"))?;
            let after = args
                .get("after")
                .and_then(|value| value.as_str())
                .ok_or_else(|| invalid("Provide a revised draft ID"))?;
            let before = library
                .select(Some(before))
                .map_err(|message| ErrorData::invalid_params(message, None))?;
            let after = library
                .select(Some(after))
                .map_err(|message| ErrorData::invalid_params(message, None))?;
            if before.id == after.id {
                return Err(invalid("Choose two different drafts"));
            }
            format!(
                "Review the changes from Scrupulous draft '{}' to '{}'. Start with screenplay_compare and read the most consequential matched scenes in both drafts. Summarize additions, removals, and changes to stakes, character motivation, or continuity. Flag ambiguous matches when a heading was renamed or repeated. Use scene IDs to ground findings. Discuss the differences without editing drafts.",
                before.id, after.id
            )
        }
        _ => {
            return Err(invalid(
                "Unknown Scrupulous prompt or invalid prompt arguments",
            ));
        }
    };
    Ok(GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)]).into())
}
