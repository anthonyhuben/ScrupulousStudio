//! Assemble local writing context from the screenplay and its planning tools.
use super::{Brief, NoteKind, WritingTask};
use scrupulous_studio_doc::{Document, Id, Paragraph};
use scrupulous_studio_engine::{
    SceneDraftFormat, sample,
    scene_draft::{MAX_ACTION_LINES, MAX_PARENTHETICAL_LINES},
};
use scrupulous_studio_ui::{SceneSnapshot, eligible_heading};
use scrupulous_switcher::{fountain, scruple};
use std::fmt::Write as _;

const REFERENCE_EXCERPT_CHARS: usize = 1200;
const PRECEDING_EXCERPT_CHARS: usize = 600;

const WRITER_ROLE: &str = "You are a screenwriter working on one scene. Follow the writing instructions and honor the writer's language, genre, tone, and level of adult detail. Use the writer's brief and supplied screenplay context for story facts. Preserve established facts and character voices unless the writer asks to change them.";

const SCENE_STRUCTURE: &str = "Build the scene around a specific character's intention, the obstacle to that intention, and the reaction it causes. Identify what the character wants right now, why it matters, and what they try. Give the obstacle an active source and a concrete effect on the tactic. Let the reaction be a choice, action, or changed tactic with a consequence. Carry the resulting change into the next beat. Use a quiet or unresolved turn when the story calls for it.";

const FOUNTAIN_RULES: &str = "Output only Fountain screenplay text. Separate blocks with a blank line. Put each uppercase character cue on its own line, with dialogue immediately below it. Keep any parenthetical on its own line between the cue and dialogue. Use @ for a cue that needs mixed case. Keep title fields, scene numbers, Markdown fences, notes, commentary, and outline headings out of the output.";

pub(super) fn paragraph_rules() -> String {
    format!(
        "ACTION TARGET: Each non-empty Action paragraph must occupy 1–{MAX_ACTION_LINES} wrapped screenplay lines. Aim for 1–6 sentences total, using short, readable sentences; do not add filler to reach the sentence target. Make each block one shot or continuous visual beat. Start a new Action paragraph at a cut, a change in visual focus, or the next distinct beat. Describe what the audience can see or hear with concrete nouns and specific, active verbs. Prefer the precise physical action over vague verbs such as looks, moves, or is. Keep the description literal and observable; do not explain a character's inner state in Action. Check Action for metaphors, similes, and personification. Use a spaced hyphen ( - ) in place of an em dash in Action. Introduce character ages only in Action.\n\nDIALOGUE TARGET: Make each character's Dialogue sound like that specific speaker, from their point of view and state of mind at this moment. Shape the words, rhythm, attention, and tactic around what the character knows, wants, fears, and is willing to reveal right now. Keep each voice distinct in vocabulary, cadence, directness, and subtext; do not let speakers sound interchangeable or deliver generic exposition. Keep every line within the speaker's knowledge and perspective. Let the writer's established voice and requested tone guide the choices.\n\nELEMENT ROLES: Use Character records for speaker cues only and Dialogue records for spoken words only; never put a cue name or NAME: prefix in Dialogue. Use Parenthetical only for a brief dialogue-delivery direction and limit each one to {MAX_PARENTHETICAL_LINES} wrapped screenplay lines. Put physical behavior and longer directions in Action paragraphs. When composing a complete scene or revised body, return it once; do not repeat blocks or emit placeholders such as Text missing."
    )
}

pub(super) fn scruple_guide() -> String {
    format!(
        r"Start with this exact Scruple v1 JSON header: {header}. The header contains only format and version; do not add title_page or screenplay metadata there. Put exactly one complete JSON object on each physical line, with kind and text fields. Use exactly the keys kind and text for paragraph records; never use an element name as a key. Close every object with }}. Never put physical newlines inside a record or add line-continuation backslashes. Use the element names SceneHeading, Action, Character, Parenthetical, Dialogue, Transition, Shot, General, Centered, Lyrics, Section, Synopsis, or PageBreak as needed. Put scene_number and synopsis on the matching SceneHeading record. Add omitted, dual, or style fields only when needed. JSON-escape quotes, backslashes, and newlines.",
        header = scruple::HEADER,
    )
}

pub(super) fn formatting_example(format: SceneDraftFormat) -> String {
    let source = scruple::read(sample::SCRUPLE).expect("bundled Scruple sample must parse");
    let fragment = Document {
        paragraphs: [0, 5, 6, 7]
            .into_iter()
            .filter_map(|index| source.paragraphs.get(index).cloned())
            .collect(),
        include_title_page: false,
        ..Document::default()
    };
    let example = match format {
        SceneDraftFormat::Fountain => fountain::write_fragment(&fragment),
        SceneDraftFormat::Scruple => scruple::write(&fragment).unwrap_or_default(),
    };
    format!(
        "A minimal Scruple excerpt from Turning Over a New Leaf shows the record structure. Use it only for formatting; build the story from the writer's brief and supplied screenplay context.\n<example>\n{}\n</example>",
        example.trim_end()
    )
}

#[cfg(test)]
pub(super) fn writing_role(task: WritingTask) -> String {
    writing_role_as(task, SceneDraftFormat::Scruple)
}

pub(super) fn writing_role_as(task: WritingTask, format: SceneDraftFormat) -> String {
    let (direction, suggestions, scope) = match task {
        WritingTask::Draft => (
            "Draft one complete new scene. Carry forward relevant facts from the preceding scene and references. Use supplied stakes, length, or a turning point as part of the brief. Invent missing names, a setting, and any details the scene needs. If no premise is provided, invent one. Write without asking for more information.",
            "Consider what a character wants from someone else and what tactic they might try. A dodge, an object, or a gesture during a silence can suggest what goes unsaid. Short, observable action in present tense can help the pacing. Give characters distinct voices that fit the writer's brief and supplied screenplay context. An image, choice, or change can give the ending weight. Quiet scenes, direct dialogue, and resolved endings can fit too.",
            "Return one new scene with exactly one scene heading.",
        ),
        WritingTask::Revise => (
            "Revise the selected scene body. Make the requested changes and preserve effective material. Honor the location and time in the fixed scene heading. Keep the scene outcome unless the writer asks to change it. If the original body is empty, write one that fits the heading and brief.",
            "For a general polish, consider trimming a repeated beat, making a vague detail concrete and observable, or letting a gesture or indirect reply carry a line that overexplains. Where voices blur together, consider varying rhythm, vocabulary, or tactics. Keep deliberate repetition and plainspoken emotion when they serve the scene.",
            "Return the revised scene body only. Keep the existing scene heading out of the response.",
        ),
        WritingTask::FromPlan => (
            "Write the selected scene body from its approved Scene Mapping. Keep the fixed heading and established continuity. Use the mapped intention, obstacle, reaction and available act beats as the scene's causal spine. Preserve existing material where it fits the plan and the writer's instructions.",
            "Let each tactic meet resistance, prompting a specific response. Make the outcome and exit state visible through action or dialogue. Vary the pace and leave room for subtext.",
            "Return the scene body only. Leave out the fixed scene heading.",
        ),
        WritingTask::Plan => {
            return format!(
                "{WRITER_ROLE}\n\n{SCENE_STRUCTURE}\n\nCreate a concise, concrete outline for the selected scene. Use the writer's instructions and existing plan where supplied. Shape a scene-sized three-act progression. Entry establishes pressure, first_move pursues the intention, and the first turn makes that move insufficient. The second act changes tactic, adds a specific complication, and turns toward a choice. The climax is the decisive choice, outcome is its immediate result, and exit_state describes the changed situation. Avoid forcing extra conflict or changing established facts. Return only a JSON object with these keys in this order: intention, obstacle, reaction, three_act. three_act contains act_one (entry, first_move, turn), act_two (tactic, complication, turn), act_three (climax, outcome, exit_state). Every leaf is a nonempty string."
            );
        }
        WritingTask::Brainstorm => {
            return format!(
                "{WRITER_ROLE}\n\n{SCENE_STRUCTURE}\n\nSuggest three distinct alternatives for the requested focus in the target scene. Follow the focus instruction in the brief. Each option should change the dramatic choice or its consequence. Keep each option to one or two sentences. Return only a JSON array of exactly three strings."
            );
        }
    };
    let rules = match format {
        SceneDraftFormat::Fountain => FOUNTAIN_RULES.to_owned(),
        SceneDraftFormat::Scruple => format!(
            "Output only Scruple v1 JSON Lines. Keep the required JSON header and omit title_page. Leave out title fields, notes, commentary, outline headings, and Markdown fences.\n{}",
            scruple_guide()
        ),
    };
    let paragraphs = paragraph_rules();
    let example = formatting_example(format);
    format!(
        "{WRITER_ROLE}\n\n{SCENE_STRUCTURE}\n\n{direction}\n\nOPTIONAL CRAFT SUGGESTIONS\nThe writer's brief comes first. Use only the suggestions that suit this scene.\n{suggestions}\n\n{example}\n\n{rules}\n{paragraphs}\n{scope}"
    )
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

pub(super) fn writing_prompt_as(
    document: &Document,
    brief: &Brief,
    target: Option<(Id, &SceneSnapshot)>,
    task: WritingTask,
    format: SceneDraftFormat,
) -> String {
    let mut prompt = String::new();
    if !document.title_page.title.trim().is_empty() {
        let _ = writeln!(
            prompt,
            "\nSCREENPLAY TITLE\n{}",
            document.title_page.title.trim()
        );
    }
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
            WritingTask::Revise | WritingTask::FromPlan => {
                let _ = writeln!(
                    prompt,
                    "\nFIXED SCENE HEADING\n{}\n\nORIGINAL SCENE BODY ({})\n{}",
                    formatted_heading,
                    format_name(format),
                    format_scene_body(scene, format, Excerpt::Full).0
                );
            }
            WritingTask::Plan | WritingTask::Brainstorm => {
                let _ = writeln!(
                    prompt,
                    "\nTARGET SCENE\n{}\n{}",
                    formatted_heading,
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
    if matches!(
        task,
        WritingTask::Plan | WritingTask::FromPlan | WritingTask::Revise
    ) && let Some((id, _)) = target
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
                    let _ = writeln!(prompt, "\n{label}\n{}", scene.text.trim());
                    if matches!(task, WritingTask::Plan | WritingTask::FromPlan)
                        && let Some(snapshot) = SceneSnapshot::capture(document, scene.id)
                    {
                        let (text, _) = format_scene_body(&snapshot, format, excerpt);
                        if !text.is_empty() {
                            let _ =
                                writeln!(prompt, "Scene excerpt ({})\n{text}", format_name(format));
                        }
                    }
                    if !scene.synopsis.trim().is_empty() {
                        let _ = writeln!(prompt, "Summary: {}", scene.synopsis.trim());
                    }
                    if let Some(mapping) = document.scene_mappings.get(&scene.id) {
                        for (label, text) in [
                            ("Intention", &mapping.intention),
                            ("Obstacle", &mapping.obstacle),
                            ("Reaction", &mapping.reaction),
                            ("Exit state", &mapping.three_act.act_three.exit_state),
                        ] {
                            if !text.trim().is_empty() {
                                let _ = writeln!(prompt, "{label}: {}", text.trim());
                            }
                        }
                    }
                }
            }
        }
    }
    if task == WritingTask::Plan
        && let Some(embryo) = &document.story_embryo
    {
        let _ = writeln!(prompt, "\nSTORY ARC");
        for (label, text) in embryo.plot_points() {
            if !text.trim().is_empty() {
                let _ = writeln!(prompt, "{label}: {}", text.trim());
            }
        }
    }
    if task == WritingTask::Brainstorm {
        let instruction = match brief.focus {
            super::BrainstormFocus::Intention => {
                "Offer three immediate, playable goals with distinct stakes. Connect each goal to the scene's opposition and a possible response."
            }
            super::BrainstormFocus::Obstacle => {
                "Offer three distinct sources of resistance that complicate the character's goal and force a harder choice."
            }
            super::BrainstormFocus::Reaction => {
                "Offer three choices or changed tactics caused by the obstacle. Show the consequence of each choice and how it changes the next beat."
            }
        };
        let _ = writeln!(
            prompt,
            "\nBRAINSTORM FOCUS: {}\n{instruction}",
            brief.focus.label()
        );
    }
    let target_id = target.map(|(id, _)| id);
    append_references(&mut prompt, document, &brief.references, target_id, format);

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
    if !brief.instructions.trim().is_empty() {
        let _ = writeln!(
            prompt,
            "\nWRITING INSTRUCTIONS\n{}",
            brief.instructions.trim()
        );
    }
    prompt.push_str(match task {
        WritingTask::Plan => "\nReturn only the scene outline JSON object.",
        WritingTask::Brainstorm => "\nReturn only the JSON array of three alternatives.",
        WritingTask::Draft => match format {
            SceneDraftFormat::Fountain => "\nStart with exactly one uppercase Fountain scene heading beginning with INT., EXT., or INT./EXT., with a hyphen before the time of day. Leave a blank line after the heading. Keep every beat under that heading. Use separate Action paragraphs to show cuts within the scene.",
            SceneDraftFormat::Scruple => "\nAfter the JSON header, write exactly one SceneHeading record beginning with INT., EXT., or INT./EXT., with a hyphen before the time of day. Keep every beat under that heading. Use a new Action record for each cut within the scene.",
        },
        WritingTask::Revise | WritingTask::FromPlan => match format {
            SceneDraftFormat::Fountain => "\nReturn only the revised Fountain body. Start with the first action or character cue. Leave out the fixed scene heading and any other scene headings.",
            SceneDraftFormat::Scruple => "\nReturn the Scruple v1 JSON header followed by the revised body records. Start the body with an Action or Character record and leave out the fixed heading.",
        },
    });
    prompt.trim_start().to_owned()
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

    let mut remaining = match excerpt {
        Excerpt::Full => usize::MAX,
        Excerpt::Start(limit) | Excerpt::Tail(limit) => limit,
    };
    let from_end = matches!(excerpt, Excerpt::Tail(_));
    let mut source = scene.paragraphs.iter();
    let mut paragraphs = Vec::new();
    let mut shortened = false;
    while let Some(paragraph) = if from_end {
        source.next_back()
    } else {
        source.next()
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
) {
    if references.is_empty() {
        return;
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
                prompt.push_str("[Excerpt shortened]\n");
            }
        }
    }
}
