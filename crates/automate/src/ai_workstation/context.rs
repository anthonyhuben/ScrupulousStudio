//! Assemble local writing context from the screenplay and its planning tools.
use super::{Brief, NoteKind, WritingTask};
use scrupulous_studio_doc::{Document, Element, Id, Paragraph};
use scrupulous_studio_engine::{
    SceneDraftFormat, sample,
    scene_draft::{MAX_ACTION_LINES, MAX_PARENTHETICAL_LINES},
};
use scrupulous_studio_ui::{SceneSnapshot, eligible_heading};
use scrupulous_switcher::{fountain, scruple};
use std::fmt::Write as _;

const REFERENCE_EXCERPT_CHARS: usize = 1200;
pub(super) const PRECEDING_EXCERPT_CHARS: usize = 600;

pub(super) const WRITER_ROLE: &str = "You are the screenwriter for one scene. The writer's brief comes first. Honor the requested language, genre, tone, length and level of adult detail. Use references for continuity. Preserve established voices, relationships, who knows what and what happens next unless the writer changes them.";

const SCENE_CRAFT: &str = "When it suits the brief, start as someone tries to get something specific. Make the stakes visible in what they risk doing. Let a detail of the setting help or block the attempt. Stay with the consequences of one move before adding a new problem. When a tactic fails, try another. End on the choice, line or image that lets us see what changed. Let the audience draw the conclusion. A small shift or an unresolved ending can be enough.";

const PLAN: &str = r#"Outline only the target scene. Honor its existing plan and the writer's changes. Work back from what must be true for the next scene. Each beat causes the next. Make the climax enact the reaction.
Keep these keys in order. Replace each description with one short, concrete sentence naming who acts and what happens.
{
  "intention": "What someone needs now and why",
  "obstacle": "What blocks the attempt",
  "reaction": "The resulting choice and its cost",
  "three_act": {
    "act_one": {"entry": "Pressure already present", "first_move": "An attempt", "turn": "Why it fails or costs more"},
    "act_two": {"tactic": "A different approach", "complication": "What it triggers", "turn": "The choice this creates"},
    "act_three": {"climax": "The choice in action", "outcome": "Its immediate effect", "exit_state": "What has changed going forward"}
  }
}"#;

const BRAINSTORM: &str = "Vary only the requested focus. Keep the other parts of the target scene recognizable. Ground each option in a specific detail from the brief or scene. Give the character three genuinely different decisions or consequences. Make each option usable on its own in one or two sentences.";

fn formatting_example(format: SceneDraftFormat, include_heading: bool) -> String {
    // The opening exchange of the second scene shows two voices and a physical reply.
    // Skip the title page and, for replacement bodies, the example heading as well.
    let exchange = sample::SCRUPLE.lines().skip(1 + 26).take(7);
    let example = std::iter::once(scruple::HEADER)
        .chain(exchange.skip(usize::from(!include_heading)))
        .collect::<Vec<_>>()
        .join("\n");
    let example = match format {
        SceneDraftFormat::Scruple => example,
        SceneDraftFormat::Fountain => scruple::read(&example)
            .map(|fragment| fountain::write_fragment(&fragment))
            .unwrap_or_default(),
    };
    format!(
        "Format example from Turning Over a New Leaf. Never borrow its story, names or tone. Omit the example tags.\n<example>\n{}\n</example>",
        example.trim_end()
    )
}

pub(super) fn short_scene_role() -> String {
    let example = formatting_example(SceneDraftFormat::Scruple, true);
    format!(
        "{WRITER_ROLE}\nDraft one scene in at most eight beats. Each visual paragraph or speech counts as one beat. Keep names exact. Use an uppercase INT. or EXT. heading with place and time of day. Show one visible change at a time in present tense. Dialogue contains only spoken words. Save the last beat for the requested ending. Output only Scruple v1 JSON Lines.\n{example}"
    )
}

pub(super) fn screenplay_rules(format: SceneDraftFormat, include_heading: bool) -> String {
    let syntax = match format {
        SceneDraftFormat::Fountain => {
            "Output only Fountain screenplay text. Separate blocks with a blank line. Put dialogue directly below its uppercase cue, with any parenthetical on its own line. Use @ for mixed-case cues."
        }
        SceneDraftFormat::Scruple => {
            "Output only Scruple v1 JSON Lines. Follow the example's header and paragraph types. Use uppercase speaker names."
        }
    };
    let example = formatting_example(format, include_heading);
    format!(
        "Write Action in the present tense. Describe only what we see or hear. Use concrete nouns and precise verbs. Show feeling through behavior. One shot or continuous beat per block, 1–{MAX_ACTION_LINES} wrapped lines, 1–6 short sentences. Keep it literal, without similes or metaphors. Use spaced hyphens ( - ). Ages go only in Action.
Let each reply pick up or dodge something just said or done. Give each speaker a distinct rhythm, vocabulary and tactic. If someone cannot ask directly, let them ask for something else that might get them what they want. Skip explanations of shared history. Direct speech or silence can work too.
Put the speaker name alone in Character, followed by spoken words alone in Dialogue. Optional Parenthetical between them for delivery only, at most {MAX_PARENTHETICAL_LINES} wrapped lines. Put physical behavior in Action.

{syntax} No notes, fences, placeholders or commentary.
{example}"
    )
}

#[cfg(test)]
pub(super) fn writing_role(task: WritingTask) -> String {
    writing_role_as(task, SceneDraftFormat::Scruple)
}

pub(super) fn writing_role_as(task: WritingTask, format: SceneDraftFormat) -> String {
    let direction = match task {
        WritingTask::PolishDialogue => {
            return format!(
                "{WRITER_ROLE}\nRewrite only the selected Dialogue. Keep the speaker, meaning and subtext unless instructed otherwise. Respond to the previous beat in this speaker's own vocabulary and rhythm. Leave room for the following beat. Give only the spoken words in the text field."
            );
        }
        WritingTask::PolishAction => {
            return format!(
                "{WRITER_ROLE}\nRewrite only the selected Action. Keep the same visible event unless instructed otherwise. Use present tense, concrete details and precise verbs. Fit between the surrounding beats without repeating them."
            );
        }
        WritingTask::Draft => {
            "Draft one new scene. Continue from any preceding scene without replaying it. Invent missing names, a setting and just enough detail to make the premise playable. If no premise is provided, invent one. Unless a length is specified, aim for 10 to 18 records. Stop as soon as the requested ending happens. Write without asking for more information."
        }
        WritingTask::Revise => {
            "Revise the original body under the fixed heading. For a targeted edit, change only what was requested. Copy unaffected passages verbatim. Keep the outcome unless asked to change it. For a general polish, cut repeated information, sharpen vague action and make interchangeable lines specific to the speaker. Preserve deliberate repetition. If the body is empty, write it."
        }
        WritingTask::FromPlan => {
            "Write the body under the fixed heading. Follow the target Scene Mapping in order. Play the intention as an attempt, the obstacle as resistance and the reaction as a choice with a consequence. Dramatize the supplied beats through action and speech. Keep useful existing lines. Land on the mapped exit state without printing plan labels."
        }
        WritingTask::Plan => return format!("{WRITER_ROLE}\n\n{PLAN}"),
        WritingTask::Brainstorm => return format!("{WRITER_ROLE}\n\n{BRAINSTORM}"),
    };
    let rules = screenplay_rules(format, task == WritingTask::Draft);
    let mut role = format!("{WRITER_ROLE}\n\n{direction}");
    if task != WritingTask::Revise {
        let _ = write!(role, "\n{SCENE_CRAFT}");
    }
    let _ = write!(role, "\n\n{rules}");
    role
}

fn output_instruction(task: WritingTask, format: SceneDraftFormat) -> &'static str {
    match task {
        WritingTask::PolishAction => {
            "Return the Scruple v1 header and exactly one Action record. No other paragraphs."
        }
        WritingTask::PolishDialogue => {
            "Return the Scruple v1 header and exactly one Dialogue record. Omit the speaker cue."
        }
        WritingTask::Plan => "Return only the complete scene outline JSON object.",
        WritingTask::Brainstorm => "Return only a JSON array of exactly three strings.",
        WritingTask::Draft => match format {
            SceneDraftFormat::Fountain => {
                "Start with exactly one uppercase Fountain heading beginning with INT., EXT., or INT./EXT., with a hyphen before the time of day. Leave a blank line and write the complete scene once."
            }
            SceneDraftFormat::Scruple => {
                "After the JSON header, write exactly one SceneHeading record. Its uppercase text begins with INT., EXT., or INT./EXT., with a hyphen before the time of day. Write the complete scene once under that heading. For a page limit, budget roughly 20 short records per page, 10 for half a page, counting cues. Use fewer with long lines. Finish on the requested beat and stop immediately."
            }
        },
        WritingTask::Revise | WritingTask::FromPlan => match format {
            SceneDraftFormat::Fountain => {
                "Return the complete Fountain body once, starting with action or a character cue. Omit all scene headings."
            }
            SceneDraftFormat::Scruple => {
                "Return the Scruple v1 JSON header followed by the complete body once. Start the body with Action or Character. Omit all scene headings."
            }
        },
    }
}

pub(super) fn refinement_prompt(task: WritingTask, format: SceneDraftFormat) -> String {
    let review = match task {
        WritingTask::PolishAction | WritingTask::PolishDialogue => {
            "Compare the replacement with the selected paragraph. Keep the requested change and restore any lost facts. Read it between the surrounding beats and remove any repeated material."
        }
        WritingTask::Draft => {
            "Check the brief, then track each person's knowledge, location and props from beat to beat. Fix any jump. Give interchangeable lines a tactic specific to the speaker. Cut jokes or explanations that weaken the last beat."
        }
        WritingTask::Revise => {
            "Compare your edit with the original body and the request. Restore any unrequested changes. Check protected lines, character voices, continuity and the outcome. Include unchanged passages too."
        }
        WritingTask::FromPlan => {
            "Check your scene against the target Scene Mapping. Restore missed beats and the exit state. Replace any plan summaries with specific behavior or dialogue. Check voices and continuity."
        }
        WritingTask::Plan => {
            "Check the outline against the brief and neighboring scenes. Fix any turn that repeats a beat or lacks a cause. Make the climax enact the reaction and the exit state follow from it. Keep the same keys."
        }
        WritingTask::Brainstorm => {
            "Keep the requested focus. Replace any overlapping ideas with distinct choices and consequences."
        }
    };
    let output = output_instruction(task, format);
    format!("{review} Keep what works. Give only the corrected result. {output}")
}

pub(super) fn scene_heading(document: &Document, id: Id) -> Option<&Paragraph> {
    document.paragraph(id).filter(|p| eligible_heading(p))
}

pub(super) fn scene_plan_fields(
    document: &Document,
    id: Id,
) -> impl Iterator<Item = (&'static str, &str)> {
    scene_heading(document, id)
        .into_iter()
        .map(|heading| ("Index Card summary", heading.synopsis.as_str()))
        .chain(
            document
                .scene_mappings
                .get(&id)
                .into_iter()
                .flat_map(|mapping| {
                    let arc = &mapping.three_act;
                    [
                        ("Intention", mapping.intention.as_str()),
                        ("Obstacle", mapping.obstacle.as_str()),
                        ("Reaction", mapping.reaction.as_str()),
                        ("Act One entry", arc.act_one.entry.as_str()),
                        ("Act One first move", arc.act_one.first_move.as_str()),
                        ("Act One turn", arc.act_one.turn.as_str()),
                        ("Act Two tactic", arc.act_two.tactic.as_str()),
                        ("Act Two complication", arc.act_two.complication.as_str()),
                        ("Act Two turn", arc.act_two.turn.as_str()),
                        ("Act Three climax", arc.act_three.climax.as_str()),
                        ("Act Three outcome", arc.act_three.outcome.as_str()),
                        ("Act Three exit state", arc.act_three.exit_state.as_str()),
                    ]
                }),
        )
        .chain(
            document
                .beats
                .iter()
                .filter(move |beat| beat.scene == Some(id))
                .flat_map(|beat| {
                    [
                        ("Linked beat", beat.title.as_str()),
                        ("Beat notes", beat.body.as_str()),
                    ]
                }),
        )
        .filter_map(|(label, text)| {
            let text = text.trim();
            (!text.is_empty()).then_some((label, text))
        })
}

#[cfg(test)]
pub(super) fn writing_prompt(
    document: &Document,
    brief: &Brief,
    target: Option<(Id, &SceneSnapshot)>,
    task: WritingTask,
) -> String {
    writing_prompt_as(document, brief, target, task, SceneDraftFormat::Scruple)
}

#[cfg(test)]
pub(super) fn writing_prompt_as(
    document: &Document,
    brief: &Brief,
    target: Option<(Id, &SceneSnapshot)>,
    task: WritingTask,
    format: SceneDraftFormat,
) -> String {
    let prompt = compose_prompt(document, brief, target, task, format, None);
    prompt.background.concat() + &prompt.required
}

/// Keep automatically retrieved excerpts separate until the worker can count
/// actual tokens. Never infer section boundaries from writer-supplied text.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct ComposePrompt {
    pub required: String,
    pub background: Vec<String>,
    pub revision_body: Option<std::ops::Range<usize>>,
    #[serde(default)]
    pub plan_material_end: Option<usize>,
    #[serde(default)]
    pub reasoning: super::reasoning::Settings,
    #[serde(default)]
    pub short_scene: bool,
    #[serde(default)]
    pub instructions: Option<std::ops::Range<usize>>,
}

pub(super) fn compose_prompt(
    document: &Document,
    brief: &Brief,
    target: Option<(Id, &SceneSnapshot)>,
    task: WritingTask,
    format: SceneDraftFormat,
    paragraph: Option<Id>,
) -> ComposePrompt {
    let mut background = Vec::new();
    let mut revision_body = None;
    let mut prompt = String::new();
    let title = document.title_page.title.trim();
    if !matches!(title, "" | "Untitled Screenplay") {
        let _ = writeln!(prompt, "\nSCREENPLAY TITLE\n{title}");
    }
    let target_id = target.map(|(id, _)| id);
    let shortened_references =
        append_references(&mut prompt, document, &brief.references, target_id, format);

    if !brief.selected_only
        && matches!(
            task,
            WritingTask::Plan | WritingTask::FromPlan | WritingTask::Revise
        )
        && let Some((id, _)) = target
    {
        let scenes: Vec<_> = document
            .paragraphs
            .iter()
            .filter(|p| eligible_heading(p))
            .collect();
        if let Some(index) = scenes.iter().position(|p| p.id == id) {
            for (label, neighbor, excerpt) in [
                (
                    "PREVIOUS SCENE",
                    index.checked_sub(1).and_then(|i| scenes.get(i)),
                    Excerpt::Tail(PRECEDING_EXCERPT_CHARS),
                ),
                (
                    "NEXT SCENE",
                    scenes.get(index + 1),
                    Excerpt::Start(REFERENCE_EXCERPT_CHARS),
                ),
            ] {
                if let Some(scene) = neighbor {
                    let mut section = format!("{label}\n{}\n", scene.text.trim());
                    // References already include the opening and summary. Only a
                    // longer previous scene may need its ending supplied separately.
                    let referenced = brief.references.contains(&scene.id);
                    let needs_ending = matches!(excerpt, Excerpt::Tail(_))
                        && shortened_references.contains(&scene.id);
                    if matches!(task, WritingTask::Plan | WritingTask::FromPlan)
                        && (!referenced || needs_ending)
                        && let Some(snapshot) = SceneSnapshot::capture(document, scene.id)
                    {
                        let (text, _) = format_scene_body(&snapshot, format, excerpt);
                        if !text.is_empty() {
                            let _ = writeln!(
                                section,
                                "Scene excerpt ({})\n{text}",
                                format_name(format)
                            );
                        }
                    }
                    if !referenced && !scene.synopsis.trim().is_empty() {
                        let _ = writeln!(section, "Summary: {}", scene.synopsis.trim());
                    }
                    if let Some(mapping) = document.scene_mappings.get(&scene.id) {
                        for (label, text) in [
                            ("Intention", &mapping.intention),
                            ("Obstacle", &mapping.obstacle),
                            ("Reaction", &mapping.reaction),
                            ("Exit state", &mapping.three_act.act_three.exit_state),
                        ] {
                            if !text.trim().is_empty() {
                                let _ = writeln!(section, "{label}: {}", text.trim());
                            }
                        }
                    }
                    section.push('\n');
                    background.push(section);
                }
            }
        }
    }
    if !brief.selected_only
        && task == WritingTask::Plan
        && let Some(embryo) = &document.story_embryo
    {
        let mut arc = String::from("STORY ARC\n");
        for (label, text) in embryo.plot_points() {
            if !text.trim().is_empty() {
                let _ = writeln!(arc, "{label}: {}", text.trim());
            }
        }
        arc.push('\n');
        background.push(arc);
    }
    // Keep the actual scene and the brief together, after background material.
    if let Some((id, scene)) = target {
        let formatted_heading = format_scene_heading(document, id, &scene.heading, format);
        match task {
            WritingTask::Draft => {
                let _ = writeln!(prompt, "\nPRECEDING SCENE HEADING\n{formatted_heading}");
                let (tail, _) =
                    format_scene_body(scene, format, Excerpt::Tail(PRECEDING_EXCERPT_CHARS));
                if !tail.is_empty() {
                    let _ = writeln!(
                        prompt,
                        "\nEND OF PRECEDING SCENE ({})\n{tail}",
                        format_name(format)
                    );
                }
            }
            WritingTask::PolishAction | WritingTask::PolishDialogue => {
                let _ = writeln!(prompt, "\nFIXED SCENE HEADING\n{formatted_heading}");
                if let Some(index) = scene
                    .paragraphs
                    .iter()
                    .position(|p| Some(p.id) == paragraph)
                {
                    let before = &scene.paragraphs[..index];
                    let after = &scene.paragraphs[index + 1..];
                    let (lead, _) = scruple_excerpt(before, Excerpt::Tail(650));
                    let (follow, _) = scruple_excerpt(after, Excerpt::Start(450));
                    if !lead.is_empty() {
                        let _ = writeln!(prompt, "\nBEFORE (unchanged)\n{lead}");
                    }
                    if !follow.is_empty() {
                        let _ = writeln!(prompt, "\nAFTER (unchanged)\n{follow}");
                    }
                    if task == WritingTask::PolishDialogue
                        && let Some(cue) = before
                            .iter()
                            .rev()
                            .find(|p| !matches!(p.kind, Element::Dialogue | Element::Parenthetical))
                        && cue.kind == Element::Character
                    {
                        let _ = writeln!(prompt, "SPEAKER: {}", cue.text.trim());
                    }
                    prompt.push_str("\nSELECTED PARAGRAPH (SCRUPLE)\n");
                    let start = prompt.len();
                    let selected = &scene.paragraphs[index];
                    prompt.push_str(&format_scruple(vec![context_paragraph(
                        selected,
                        &selected.text,
                    )]));
                    revision_body = Some(start..prompt.len());
                    prompt.push('\n');
                }
            }
            WritingTask::Revise | WritingTask::FromPlan => {
                let _ = writeln!(
                    prompt,
                    "\nFIXED SCENE HEADING\n{}\n\nORIGINAL SCENE BODY ({})",
                    formatted_heading,
                    format_name(format),
                );
                let start = prompt.len();
                prompt.push_str(&format_scene_body(scene, format, Excerpt::Full).0);
                revision_body = Some(start..prompt.len());
                prompt.push('\n');
            }
            WritingTask::Plan | WritingTask::Brainstorm => {
                let _ = writeln!(
                    prompt,
                    "\nTARGET SCENE\n{}\n\nTARGET BODY ({})\n{}",
                    formatted_heading,
                    format_name(format),
                    format_scene_body(scene, format, Excerpt::Full).0
                );
            }
        }
        if brief.use_scene_plan
            || matches!(
                task,
                WritingTask::Brainstorm | WritingTask::Plan | WritingTask::FromPlan
            )
        {
            let mut fields = scene_plan_fields(document, id).peekable();
            if fields.peek().is_some() {
                let label = if task == WritingTask::Draft {
                    "PRECEDING SCENE PLAN"
                } else {
                    "TARGET SCENE PLAN"
                };
                let _ = writeln!(prompt, "\n{label}");
                for (label, text) in fields {
                    let _ = writeln!(prompt, "{label}: {text}");
                }
            }
        }
    }
    for kind in NoteKind::ALL {
        for note in brief.notes.iter().filter(|note| note.kind == kind) {
            let _ = writeln!(
                prompt,
                "\n{} (MARKDOWN)\n{}",
                kind.label().to_uppercase(),
                note.text
            );
        }
    }
    if task != WritingTask::Brainstorm
        && let Some(direction) = brief.direction_for(target_id)
    {
        let _ = writeln!(prompt, "\nSELECTED BRAINSTORM DIRECTION\n{direction}");
    }
    if task == WritingTask::Brainstorm {
        let instruction = match brief.focus {
            super::BrainstormFocus::Intention => {
                "For each goal, name what the character wants someone to do now, why it matters and the first move they try. Vary the stakes."
            }
            super::BrainstormFocus::Obstacle => {
                "Give each obstacle a different source. Show how it blocks the current tactic and forces a harder choice."
            }
            super::BrainstormFocus::Reaction => {
                "Keep the obstacle. Vary how the character responds to it. Show the immediate consequence of each choice."
            }
        };
        let _ = writeln!(
            prompt,
            "\nBRAINSTORM FOCUS: {}\n{instruction}",
            brief.focus.label()
        );
    }
    let short_scene = task == WritingTask::Draft && brief.short_scene;
    let instructions = if brief.instructions.trim().is_empty() {
        None
    } else {
        prompt.push_str("\nWRITING INSTRUCTIONS\n");
        let start = prompt.len();
        prompt.push_str(brief.instructions.trim());
        let end = prompt.len();
        prompt.push('\n');
        Some(start..end)
    };
    let plan_material_end = brief.reasoning.applies(task).then_some(prompt.len());
    if short_scene {
        prompt.push_str("\nWrite one short scene. Show the requested ending in the final beat.");
    } else {
        let _ = write!(prompt, "\n{}", output_instruction(task, format));
    }
    if !brief.selected_only {
        super::continuity::add_context(document, brief, target, task, format, &mut background);
    }
    // Very large mapping fields must not overflow the worker transport.
    let mut remaining = super::worker::MAX_PROMPT_BYTES;
    background.retain(|section| {
        if section.len() > remaining {
            return false;
        }
        remaining -= section.len();
        true
    });
    ComposePrompt {
        required: prompt,
        background,
        revision_body,
        instructions,
        plan_material_end,
        reasoning: brief.reasoning,
        short_scene,
    }
}

fn format_name(format: SceneDraftFormat) -> &'static str {
    match format {
        SceneDraftFormat::Fountain => "FOUNTAIN",
        SceneDraftFormat::Scruple => "SCRUPLE",
    }
}

pub(super) enum Excerpt {
    Full,
    Start(usize),
    Tail(usize),
}

pub(super) fn format_scene_body(
    scene: &SceneSnapshot,
    format: SceneDraftFormat,
    excerpt: Excerpt,
) -> (String, bool) {
    if format == SceneDraftFormat::Fountain {
        let body = scene.source.trim();
        return match excerpt {
            Excerpt::Full => (body.to_owned(), false),
            Excerpt::Start(limit) => match body.char_indices().nth(limit) {
                Some((end, _)) => (body[..end].trim_end().to_owned(), true),
                None => (body.to_owned(), false),
            },
            Excerpt::Tail(limit) => match body.char_indices().rev().nth(limit) {
                Some((index, ch)) => {
                    let tail = &body[index + ch.len_utf8()..];
                    let tail = tail
                        .split_once("\n\n")
                        .or_else(|| tail.split_once('\n'))
                        .map_or(tail, |(_, complete)| complete);
                    (tail.trim_start().to_owned(), true)
                }
                None => (body.to_owned(), false),
            },
        };
    }

    scruple_excerpt(&scene.paragraphs, excerpt)
}

pub(super) fn scruple_excerpt(source: &[Paragraph], excerpt: Excerpt) -> (String, bool) {
    let mut remaining = match excerpt {
        Excerpt::Full => usize::MAX,
        Excerpt::Start(limit) | Excerpt::Tail(limit) => limit,
    };
    let from_end = matches!(excerpt, Excerpt::Tail(_));
    let mut records = source.iter();
    let mut paragraphs = Vec::new();
    let mut shortened = false;
    while let Some(paragraph) = if from_end {
        records.next_back()
    } else {
        records.next()
    } {
        let length = paragraph.text.chars().count();
        if length > remaining {
            // Clip a single long paragraph only if no complete record fits.
            if paragraphs.is_empty() && remaining > 0 {
                let start = if from_end { length - remaining } else { 0 };
                let end = start + remaining;
                let mut indices = paragraph.text.char_indices();
                let start_byte = indices.nth(start).map_or(0, |(index, _)| index);
                let end_byte = indices
                    .nth(end - start - 1)
                    .map_or(paragraph.text.len(), |(index, _)| index);
                paragraphs.push(context_paragraph(
                    paragraph,
                    &paragraph.text[start_byte..end_byte],
                ));
            }
            shortened = true;
            break;
        }
        paragraphs.push(context_paragraph(paragraph, &paragraph.text));
        remaining = remaining.saturating_sub(length + 1);
    }
    if from_end {
        paragraphs.reverse();
        // A dialogue-only tail can misattribute the last line. Carry its cue
        // across the cut, skipping any earlier lines in that same speech.
        if shortened
            && paragraphs
                .first()
                .is_some_and(|p| matches!(p.kind, Element::Dialogue | Element::Parenthetical))
            && let Some(cue) = source[..source.len() - paragraphs.len()]
                .iter()
                .rev()
                .find(|p| !matches!(p.kind, Element::Dialogue | Element::Parenthetical))
            && cue.kind == Element::Character
            && cue.text.chars().count() <= 80
        {
            paragraphs.insert(0, context_paragraph(cue, &cue.text));
        }
    } else if shortened {
        while paragraphs
            .last()
            .is_some_and(|p| matches!(p.kind, Element::Character | Element::Parenthetical))
        {
            paragraphs.pop();
        }
    }
    (format_scruple(paragraphs), shortened)
}

pub(super) fn context_paragraph(paragraph: &Paragraph, text: &str) -> Paragraph {
    let mut context = Paragraph::new(paragraph.id, paragraph.kind, text);
    context.scene_number.clone_from(&paragraph.scene_number);
    context.dual = paragraph.dual;
    context
}

pub(super) fn format_scruple(paragraphs: Vec<Paragraph>) -> String {
    if paragraphs.is_empty() {
        return String::new();
    }
    let fragment = Document {
        include_title_page: false,
        paragraphs,
        ..Document::default()
    };
    scruple::write(&fragment).unwrap_or_default()
}

pub(super) fn format_scene_heading(
    document: &Document,
    id: Id,
    text: &str,
    format: SceneDraftFormat,
) -> String {
    if format == SceneDraftFormat::Fountain {
        return text.to_owned();
    }
    let Some(paragraph) = document.paragraph(id) else {
        return text.to_owned();
    };
    format_scruple(vec![context_paragraph(paragraph, text)])
        .split_once('\n')
        .map(|(_, records)| records.trim_end_matches('\n'))
        .unwrap_or(text)
        .to_owned()
}

fn append_references(
    prompt: &mut String,
    document: &Document,
    references: &[Id],
    target: Option<Id>,
    format: SceneDraftFormat,
) -> Vec<Id> {
    let mut shortened_references = Vec::new();
    if references.is_empty() {
        return shortened_references;
    }
    let numbers = document.scene_numbers();
    for &id in references.iter().filter(|id| Some(**id) != target) {
        let Some(heading) = scene_heading(document, id) else {
            continue;
        };
        let Some(scene) = SceneSnapshot::capture(document, id) else {
            continue;
        };
        let number = numbers.get(&id).map(String::as_str).unwrap_or_default();
        let scene_heading = format_scene_heading(document, id, &scene.heading, format);
        let _ = writeln!(prompt, "\nSCENE {number} REFERENCE\n{scene_heading}");
        if !heading.synopsis.trim().is_empty() {
            let _ = writeln!(prompt, "Summary: {}", heading.synopsis.trim());
        }
        let (excerpt, shortened) =
            format_scene_body(&scene, format, Excerpt::Start(REFERENCE_EXCERPT_CHARS));
        if !excerpt.is_empty() {
            let label = match format {
                SceneDraftFormat::Fountain => "Fountain excerpt",
                SceneDraftFormat::Scruple => "Scruple excerpt",
            };
            let _ = writeln!(prompt, "{label}:\n{excerpt}");
            if shortened {
                shortened_references.push(id);
                prompt.push_str("[Excerpt shortened]\n");
            }
        }
    }
    shortened_references
}
