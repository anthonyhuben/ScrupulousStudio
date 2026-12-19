use rmcp::{
    ErrorData,
    model::{
        GetPromptRequestParams, GetPromptResponse, GetPromptResult, Prompt, PromptArgument,
        PromptMessage, Role,
    },
};

use super::library::Library;

const REVIEW_STRUCTURE: &str = "review_story_structure";
const DRAFT_SCENE: &str = "draft_scene";
const CREATE_SCRIPT: &str = "create_screenplay";
const REVIEW_SCENE: &str = "review_scene";
const REVIEW_CHANGES: &str = "review_draft_changes";
const REVIEW_VOICE: &str = "review_character_voice";
const TRIAGE_NOTES: &str = "triage_screenplay_notes";
const REVIEW_PRODUCTION: &str = "review_production";

pub(super) fn list(library: &Library) -> Vec<Prompt> {
    let argument = |name, description, required| {
        PromptArgument::new(name)
            .with_description(description)
            .with_required(required)
    };
    let mut prompts = Vec::new();
    if library.revision_dir.is_some() {
        prompts.push(
            Prompt::new(
                CREATE_SCRIPT,
                Some("Develop a new screenplay from a premise."),
                Some(vec![argument(
                    "premise",
                    "The premise and any creative constraints",
                    true,
                )]),
            )
            .with_title("Create a screenplay"),
        );
    }
    if library.entries.is_empty() && library.revision_dir.is_none() {
        return prompts;
    }
    prompts.extend([
        Prompt::new(
            REVIEW_SCENE,
            Some("Review a scene's dramatic purpose, continuity, and revision opportunities."),
            Some(vec![
                argument(
                    "screenplay_id",
                    "A draft ID from screenplay_list",
                    library.can_compare(),
                ),
                argument(
                    "scene_id",
                    "The stable heading ID from screenplay_outline",
                    true,
                ),
            ]),
        )
        .with_title("Review a screenplay scene"),
        Prompt::new(
            REVIEW_STRUCTURE,
            Some("Review the story arc, character participation and structural issues."),
            Some(vec![argument(
                "screenplay_id",
                "A draft ID from screenplay_list",
                library.can_compare(),
            )]),
        )
        .with_title("Review story structure"),
        Prompt::new(
            DRAFT_SCENE,
            Some("Plan and draft a scene using the saved screenplay context."),
            Some(vec![
                argument(
                    "screenplay_id",
                    "A draft ID from screenplay_list",
                    library.can_compare(),
                ),
                argument(
                    "scene_id",
                    "The stable heading ID from screenplay_outline",
                    true,
                ),
            ]),
        )
        .with_title("Draft a scene"),
    ]);
    prompts.extend([
        Prompt::new(
            REVIEW_VOICE,
            Some("Review a character’s dialogue, voice and consistency."),
            Some(vec![
                argument(
                    "screenplay_id",
                    "A draft ID from screenplay_list",
                    library.entries.len() > 1,
                ),
                argument("character", "Character name", true),
            ]),
        )
        .with_title("Review character voice"),
        Prompt::new(
            TRIAGE_NOTES,
            Some("Prioritize unresolved screenplay notes and identify affected scenes."),
            Some(vec![argument(
                "screenplay_id",
                "A draft ID from screenplay_list",
                library.entries.len() > 1,
            )]),
        )
        .with_title("Triage screenplay feedback"),
        Prompt::new(
            REVIEW_PRODUCTION,
            Some("Review scene breakdown, tags and shooting schedule."),
            Some(vec![argument(
                "screenplay_id",
                "A draft ID from screenplay_list",
                library.entries.len() > 1,
            )]),
        )
        .with_title("Review production readiness"),
    ]);
    if library.can_compare() {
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
        CREATE_SCRIPT if library.revision_dir.is_some() && args.len() == 1 => {
            let premise = args
                .get("premise")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty() && s.len() <= 8192)
                .ok_or_else(|| invalid("Provide a premise of up to 8192 bytes"))?;
            format!(
                "Develop a Scrupulous screenplay from this premise: {premise}\nUse screenplay_authoring_schema for the contracts. Develop all eight Story Embryo points, then draft a first scene using typed paragraphs or Scruple. Use screenplay_preview_create to validate the draft and story plan. Present the preview for review. Save with screenplay_save_create only when the user requests it."
            )
        }
        REVIEW_STRUCTURE | DRAFT_SCENE
            if (!library.entries.is_empty() || library.revision_dir.is_some())
                && args.keys().all(|key| {
                    key == "screenplay_id" || (request.name == DRAFT_SCENE && key == "scene_id")
                }) =>
        {
            let id = args
                .get("screenplay_id")
                .map(|value| value.as_str().ok_or("screenplay_id must be a draft ID"))
                .transpose()
                .map_err(invalid)?;
            let entry = library
                .select(id)
                .map_err(|message| ErrorData::invalid_params(message, None))?;
            if request.name == DRAFT_SCENE {
                let scene_id = args
                    .get("scene_id")
                    .and_then(|v| v.as_str()?.parse::<u64>().ok())
                    .filter(|id| *id > 0)
                    .ok_or_else(|| invalid("scene_id must be a positive heading ID"))?;
                format!(
                    "Plan and draft scene {scene_id} in Scrupulous draft '{}'. Read screenplay_scene_plan and its context. If the Story Embryo is missing, develop and preview it first. Use screenplay_authoring_schema for the revision contract. Draft body-only Scruple or structured JSON and preview a replace_body proposal with screenplay_preview_revision. Present the changes for review and save only on request.",
                    entry.id
                )
            } else {
                format!(
                    "Review the structure of Scrupulous draft '{}'. Start with screenplay_analyze summary, then page through scenes, characters and issues as needed. Read relevant scenes and the Story Embryo with screenplay_story_plan. Identify causal gaps, character shifts and pacing questions with scene IDs as evidence. Distinguish observed facts from interpretation. Discuss recommendations without saving.",
                    entry.id
                )
            }
        }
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
        REVIEW_VOICE | TRIAGE_NOTES | REVIEW_PRODUCTION
            if args.keys().all(|key| {
                key == "screenplay_id" || (request.name == REVIEW_VOICE && key == "character")
            }) =>
        {
            let id = args
                .get("screenplay_id")
                .map(|value| value.as_str().ok_or("screenplay_id must be a draft ID"))
                .transpose()
                .map_err(invalid)?;
            let entry = library
                .select(id)
                .map_err(|message| ErrorData::invalid_params(message, None))?;
            match request.name.as_str() {
                REVIEW_VOICE => {
                    let character = args
                        .get("character")
                        .and_then(|value| value.as_str())
                        .filter(|name| !name.trim().is_empty() && name.chars().count() <= 256)
                        .ok_or_else(|| {
                            invalid("Provide a character name of up to 256 characters")
                        })?;
                    format!(
                        "Review the voice of {character} in draft '{}'. Use screenplay_dialogue to collect their lines across scenes, and read relevant scenes for context. Identify patterns in diction, rhythm, subtext and consistency. Cite paragraph and scene IDs, and suggest concrete revisions for review.",
                        entry.id
                    )
                }
                TRIAGE_NOTES => format!(
                    "Review unresolved feedback in draft '{}'. Page through screenplay_notes with resolved=false, read affected paragraphs or scenes, and group feedback by priority and related story issue. Cite note and scene IDs. Propose specific edits and resolve notes only after user review.",
                    entry.id
                ),
                _ => format!(
                    "Review production readiness for draft '{}'. Page through screenplay_production and screenplay_schedule. Check cast, locations, story days, tagged items and scheduling gaps. Distinguish saved production data from judgments and proposed changes. Cite scene IDs and ask the user to review proposed updates before saving.",
                    entry.id
                ),
            }
        }
        REVIEW_CHANGES if library.can_compare() && args.len() == 2 => {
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
