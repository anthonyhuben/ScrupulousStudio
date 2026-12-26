//! Optional evidence from the open script. No additional model call or persistent index.
use super::{
    Brief, WritingTask,
    context::{Excerpt, PRECEDING_EXCERPT_CHARS, format_scene_body, scene_plan_fields},
};
use scrupulous_studio_doc::{Document, Element, Id, Paragraph, character_name};
use scrupulous_studio_engine::SceneDraftFormat;
use scrupulous_studio_ui::{SceneSnapshot, eligible_heading};
use std::collections::{HashMap, HashSet};

pub(super) fn add_context(
    document: &Document,
    brief: &Brief,
    target: Option<(Id, &SceneSnapshot)>,
    task: WritingTask,
    format: SceneDraftFormat,
    background: &mut Vec<String>,
) {
    if !matches!(
        task,
        WritingTask::Draft
            | WritingTask::Revise
            | WritingTask::FromPlan
            | WritingTask::PolishDialogue
    ) {
        return;
    }
    // Appending has no edit target. Use the last visible scene for continuity
    // without changing the insertion point or applying its plan to the new scene.
    let last;
    let (id, scene) = if let Some(target) = target {
        target
    } else {
        let Some(heading) = document
            .paragraphs
            .iter()
            .rev()
            .find(|p| eligible_heading(p))
        else {
            return;
        };
        let Some(snapshot) = SceneSnapshot::capture(document, heading.id) else {
            return;
        };
        last = snapshot;
        let (tail, _) = format_scene_body(&last, format, Excerpt::Tail(PRECEDING_EXCERPT_CHARS));
        background.push(format!(
            "END OF PRECEDING SCENE\n{}\n{tail}\n\n",
            last.heading
        ));
        (heading.id, &last)
    };
    let Some(index) = document.index(id) else {
        return;
    };
    if task == WritingTask::Draft
        && target.is_some()
        && let Some(boundary) = next_beat(&document.paragraphs[index + 1..], &brief.references)
    {
        background.push(format!(
            "AFTER THE NEW SCENE\nThe following beat belongs to the next scene. Make it possible, then stop before it happens.\n{boundary}\n\n"
        ));
    }

    let mut mentions = brief.instructions.clone();
    for note in &brief.notes {
        mentions.push('\n');
        mentions.push_str(&note.text);
    }
    if let Some(direction) = brief.direction_for(target.map(|(id, _)| id)) {
        mentions.push('\n');
        mentions.push_str(direction);
    }
    if task == WritingTask::FromPlan || (brief.use_scene_plan && target.is_some()) {
        for (_, text) in scene_plan_fields(document, id) {
            mentions.push('\n');
            mentions.push_str(text);
        }
    }
    let cast = scene
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::Character)
        .map(|p| character_name(&p.text))
        .collect();
    let end = if task == WritingTask::Draft {
        document.paragraphs[index + 1..]
            .iter()
            .position(|p| matches!(p.kind, Element::SceneHeading | Element::Section))
            .map_or(document.paragraphs.len(), |offset| index + 1 + offset)
    } else {
        index
    };
    let voices = voice_notes(&document.paragraphs[..end], &mentions, &cast);
    if !voices.is_empty() {
        background.push(format!(
            "EARLIER DIALOGUE RHYTHMS\nUse these tendencies loosely if the speakers appear. Give them fresh lines driven by what each wants now.\n{}\n\n",
            voices.join("\n")
        ));
    }
}

// Offer a handoff, not a second script to continue. Prefer a concrete action
// over the next heading, and avoid quoting future dialogue.
fn next_beat(after: &[Paragraph], references: &[Id]) -> Option<String> {
    let mut after = after.iter();
    let heading = after.find(|p| eligible_heading(p))?;
    if references.contains(&heading.id) {
        return None;
    }
    let first = after
        .take_while(|p| !matches!(p.kind, Element::SceneHeading | Element::Section))
        .find(|p| p.kind.is_printed() && !p.omitted && !p.text.trim().is_empty());
    let text = match first {
        Some(p) if p.kind == Element::Action => p.text.trim(),
        Some(p) if p.kind == Element::Character => {
            return Some(format!("{} speaks first.", character_name(&p.text)));
        }
        _ => heading.text.trim(),
    };
    Some(text.chars().take(360).collect())
}

// Normalize whole words so e.g. ANN never selects JOANNA.
fn words(text: &str) -> String {
    let mut result = String::from(" ");
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        result.push_str(&word.to_uppercase());
        result.push(' ');
    }
    result
}

// Raw quotations tempt smaller models to replay the earlier exchange.
// Describe cadence without bringing those lines or their plot facts forward.
#[derive(Default)]
struct Voice {
    named: bool,
    last: usize,
    lines: usize,
    words: usize,
    questions: usize,
    pauses: usize,
    expands: usize,
    shortens: usize,
}

impl Voice {
    fn observe(&mut self, text: &str, index: usize) {
        self.last = index;
        self.lines += 1;
        self.words += text.split_whitespace().count();
        self.questions += usize::from(text.contains(['?', '？']));
        self.pauses +=
            usize::from(text.contains(['…', '—']) || text.contains("...") || text.contains("--"));
        let mut sentences = text
            .split(['.', '!', '?', '。', '！', '？'])
            .map(|s| s.split_whitespace().count())
            .filter(|&length| length > 0);
        if let Some(first) = sentences.next()
            && let Some(last) = sentences.next_back()
        {
            self.expands += usize::from(last > first);
            self.shortens += usize::from(last < first);
        }
    }

    fn describe(&self, name: &str) -> String {
        let length = match self.words / self.lines {
            0..=5 => "clipped replies",
            6..=12 => "short conversational lines",
            _ => "longer turns of speech",
        };
        let mut traits = vec![length];
        for (count, description) in [
            (self.questions, "asks questions"),
            (self.pauses, "pauses or breaks off"),
        ] {
            if count * 2 >= self.lines {
                traits.push(description);
            }
        }
        // Mixed evidence should not give the model two opposing directions.
        if self.expands > self.shortens && self.expands * 2 >= self.lines {
            traits.push("starts short and elaborates");
        } else if self.shortens > self.expands && self.shortens * 2 >= self.lines {
            traits.push("ends on a shorter phrase");
        }
        format!("{name} — {}", traits.join(", "))
    }
}

fn voice_notes(earlier: &[Paragraph], mentions: &str, cast: &HashSet<String>) -> Vec<String> {
    let mentions = words(mentions);
    let mut voices = HashMap::<String, Voice>::new();
    let mut speaker = None;
    let mut visible = false;
    for (index, p) in earlier.iter().enumerate() {
        match p.kind {
            Element::SceneHeading => {
                visible = eligible_heading(p);
                speaker = None;
            }
            Element::Section => {
                visible = false;
                speaker = None;
            }
            _ if !visible || p.omitted => speaker = None,
            Element::Character => {
                let name = character_name(&p.text);
                if name.is_empty() || name.chars().count() > 80 {
                    speaker = None;
                    continue;
                }
                let key = words(&name);
                let named = key.len() > 1 && mentions.contains(&key);
                speaker = (named || cast.contains(&name)).then_some((name, named));
            }
            Element::Parenthetical => {}
            Element::Dialogue => {
                let Some((name, named)) = &speaker else {
                    continue;
                };
                if !p.text.trim().is_empty() {
                    let voice = voices.entry(name.clone()).or_default();
                    voice.named = *named;
                    voice.observe(&p.text, index);
                }
            }
            _ => speaker = None,
        }
    }
    let mut ranked: Vec<_> = voices.into_iter().collect();
    ranked.sort_by_key(|(_, v)| std::cmp::Reverse((v.named, v.lines.min(4), v.last)));
    ranked
        .into_iter()
        .take(4)
        .map(|(name, voice)| voice.describe(&name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Voice;

    #[test]
    fn mixed_cadence_keeps_only_consistent_voice_notes() {
        let mut voice = Voice::default();
        voice.observe("What? I paid yesterday.", 1);
        voice.observe("You need more? Why?", 2);
        assert_eq!(
            voice.describe("CAL"),
            "CAL — clipped replies, asks questions"
        );
    }
}
