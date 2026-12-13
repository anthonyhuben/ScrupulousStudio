//! Exact character-cue renaming with a reviewable, Unicode-safe mention preview.
use crate::{Error, Result};
use regex::{Regex, RegexBuilder};
use scrupulous_studio_doc::{Document, Element, Id, SmartCategory, character_name};
use scrupulous_switcher::fdx::TextEdit;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Scalar offsets and original matched text identify an approved prose mention.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Match {
    pub paragraph: Id,
    pub start: usize,
    pub end: usize,
    pub text: String,
}
#[derive(Clone, Debug)]
pub struct Occurrence {
    pub hit: Match,
    pub replacement: String,
    pub cue: bool,
    pub scene: String,
    pub kind: Element,
    pub context: String,
    pub context_match: (usize, usize), // UTF-8 range within the shortened context
}
#[derive(Clone, Debug, Default)]
pub struct Preview {
    pub occurrences: Vec<Occurrence>,
    pub cues: usize,
    pub existing_character: bool,
}
pub fn names(d: &Document) -> Vec<String> {
    d.paragraphs
        .iter()
        .filter(|p| p.kind == Element::Character)
        .map(|p| character_name(&p.text))
        .filter(|n| !n.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
pub fn prose_name(name: &str) -> String {
    let mut initial = true;
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if initial {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        initial = c.is_whitespace() || matches!(c, '-' | '\'' | '’');
    }
    out
}
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
}
fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
fn context(chars: &[char], start: usize, end: usize) -> (String, (usize, usize)) {
    let a = start.saturating_sub(42);
    let b = (end + 60).min(chars.len());
    let clean = |slice: &[char]| {
        slice
            .iter()
            .map(|c| if c.is_control() { ' ' } else { *c })
            .collect::<String>()
    };
    let mut out = if a > 0 {
        "…".to_owned()
    } else {
        String::new()
    };
    out.push_str(&clean(&chars[a..start]));
    let first = out.len();
    out.push_str(&clean(&chars[start..end]));
    let last = out.len();
    out.push_str(&clean(&chars[end..b]));
    if b < chars.len() {
        out.push('…');
    }
    (out, (first, last))
}
pub fn preview(d: &Document, old: &str, prose: &str, new: &str) -> Result<Preview> {
    let old = old.trim().to_uppercase();
    let prose = prose.trim();
    let new = new.trim();
    if !valid_name(&old)
        || !valid_name(new)
        || new.to_uppercase().len() > 256
        || new.contains(['(', ')'])
        || (!prose.is_empty() && !valid_name(prose))
    {
        return Err(invalid(
            "Enter a name of 1–256 bytes, without extensions or line breaks.",
        ));
    }
    if old == new.to_uppercase() {
        return Err(invalid("Enter a different character name."));
    }
    let names = names(d);
    if !names.contains(&old) {
        return Err(invalid("That character no longer has any dialogue cues."));
    }
    let mut aliases = vec![old.as_str()];
    if !prose.is_empty() {
        aliases.push(prose);
    }
    aliases.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let pattern = aliases
        .into_iter()
        .map(regex::escape)
        .collect::<Vec<_>>()
        .join("|");
    let matcher = RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .map_err(|_| invalid("Unable to search for that name."))?;
    let word =
        Regex::new(r"^[\p{L}\p{M}\p{N}_]$").map_err(|_| invalid("Unable to search for names."))?;
    let mut preview = Preview {
        existing_character: names.contains(&new.to_uppercase()),
        ..Default::default()
    };
    let mut scene = "Before first scene".to_owned();
    let mut number = 0;
    for p in &d.paragraphs {
        if p.kind == Element::SceneHeading {
            number += 1;
            scene = format!(
                "Scene {}{}",
                p.scene_number.clone().unwrap_or_else(|| number.to_string()),
                if p.omitted { " · omitted" } else { "" }
            );
        }
        if !p.kind.is_printed() {
            continue;
        }
        let cue = p.kind == Element::Character;
        let ranges = if cue {
            if character_name(&p.text) != old {
                continue;
            }
            let name = p.text.split('(').next().unwrap_or(&p.text);
            let start = name.len() - name.trim_start().len();
            let end = name.trim_end().len();
            preview.cues += 1;
            vec![(start, end)]
        } else {
            matcher
                .find_iter(&p.text)
                .filter(|m| {
                    let left = p.text[..m.start()]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| &p.text[i..m.start()]);
                    let right = p.text[m.end()..]
                        .chars()
                        .next()
                        .map(|c| &p.text[m.end()..m.end() + c.len_utf8()]);
                    !left.is_some_and(|s| word.is_match(s))
                        && !right.is_some_and(|s| word.is_match(s))
                })
                .map(|m| (m.start(), m.end()))
                .collect()
        };
        if ranges.is_empty() {
            continue;
        }
        let chars: Vec<_> = p.text.chars().collect();
        // Convert all byte ranges in one pass through the paragraph.
        let boundaries: BTreeMap<_, _> = p
            .text
            .char_indices()
            .map(|(b, _)| b)
            .chain(std::iter::once(p.text.len()))
            .enumerate()
            .map(|(c, b)| (b, c))
            .collect();
        for (a, b) in ranges {
            let matched = &p.text[a..b];
            let replacement = if cue || p.kind.uppercase() || matched == matched.to_uppercase() {
                new.to_uppercase()
            } else if matched == matched.to_lowercase() {
                new.to_lowercase()
            } else {
                new.to_owned()
            };
            let start = boundaries[&a];
            let end = boundaries[&b];
            let (context, context_match) = context(&chars, start, end);
            preview.occurrences.push(Occurrence {
                hit: Match {
                    paragraph: p.id,
                    start,
                    end,
                    text: matched.into(),
                },
                replacement,
                cue,
                scene: scene.clone(),
                kind: p.kind,
                context,
                context_match,
            });
        }
    }
    Ok(preview)
}
pub(crate) fn apply(
    d: &mut Document,
    old: &str,
    prose: &str,
    new: &str,
    mentions: &[Match],
) -> Result<()> {
    let preview = preview(d, old, prose, new)?;
    let approved: BTreeSet<_> = mentions.iter().collect();
    let available: BTreeSet<_> = preview
        .occurrences
        .iter()
        .filter(|o| !o.cue)
        .map(|o| &o.hit)
        .collect();
    if approved.len() != mentions.len() || !approved.is_subset(&available) {
        return Err(invalid(
            "A selected mention changed. Review the changes again.",
        ));
    }
    let mut edits = Vec::new();
    for occurrence in &preview.occurrences {
        if occurrence.cue || approved.contains(&occurrence.hit) {
            edits.push(TextEdit {
                paragraph: occurrence.hit.paragraph,
                start: occurrence.hit.start,
                end: occurrence.hit.end,
                replacement: occurrence.replacement.clone(),
            });
        }
    }
    // Retain native FDX run attributes between separate edits in the same paragraph.
    scrupulous_switcher::fdx::preserve_text_edits(d, &edits)?;
    let mut grouped: BTreeMap<Id, Vec<&TextEdit>> = BTreeMap::new();
    for edit in &edits {
        grouped.entry(edit.paragraph).or_default().push(edit);
    }
    for (id, mut group) in grouped {
        group.sort_by_key(|e| std::cmp::Reverse(e.start));
        for edit in group {
            let current = d
                .paragraph(id)
                .ok_or_else(|| invalid("Element not found."))?;
            let mut value: Vec<char> = current.text.chars().collect();
            value.splice(edit.start..edit.end, edit.replacement.chars());
            let text: String = value.into_iter().collect();
            if text.len() > 512 * 1024 {
                return Err(invalid("Renaming would exceed the element text limit."));
            }
            d.edit_text(id, text)?;
        }
    }
    let old = old.trim().to_uppercase();
    let new = new.trim().to_uppercase();
    if let Some(gender) = d.character_genders.remove(&old) {
        // When merging cues, retain an existing assignment on the destination.
        d.character_genders.entry(new.clone()).or_insert(gender);
    }
    let mut seen = BTreeSet::new();
    let items = d.smart_types.list_mut(SmartCategory::Characters);
    for item in items.iter_mut() {
        if item.trim().to_uppercase() == old {
            *item = new.clone();
        }
    }
    items.retain(|item| seen.insert(item.to_uppercase()));
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{Command, Session};
    use scrupulous_studio_doc::{LockedPage, Paragraph, RevisionRange};
    fn document(lines: &[(Element, &str)]) -> Document {
        Document {
            paragraphs: lines
                .iter()
                .enumerate()
                .map(|(i, (kind, text))| Paragraph::new(i as Id + 1, *kind, *text))
                .collect(),
            next_id: lines.len() as Id + 1,
            ..Default::default()
        }
    }
    fn command(d: &Document, old: &str, prose: &str, new: &str, all: bool) -> Command {
        let preview = preview(d, old, prose, new).unwrap();
        Command::RenameCharacter {
            old_name: old.into(),
            prose_name: prose.into(),
            new_name: new.into(),
            mentions: preview
                .occurrences
                .into_iter()
                .filter(|o| !o.cue && all)
                .map(|o| o.hit)
                .collect(),
        }
    }
    #[test]
    fn rename_exact_cues_extensions_dual_and_omitted_scenes_in_one_undo() {
        let mut d = document(&[
            (Element::SceneHeading, "INT. OFFICE - DAY"),
            (Element::Character, "  ALEX (V.O.)"),
            (Element::Dialogue, "Alex waits."),
            (Element::Character, "ALEXANDER"),
            (Element::Dialogue, "Hello."),
            (Element::Character, "ALEX (CONT'D)"),
            (Element::SceneHeading, "INT. OLD OFFICE - NIGHT"),
            (Element::Character, "ALEX"),
        ]);
        d.paragraphs[5].dual = true;
        d.paragraphs[6].omitted = true;
        d.paragraphs[6].scene_number = Some("1A".into());
        d.paragraphs[1].style.italic = true;
        d.title_page.title = "Alex's story".into();
        let before = d.clone();
        let p = preview(&d, "ALEX", "Alex", "Beatrice").unwrap();
        assert_eq!(p.cues, 3);
        assert!(p.occurrences.last().unwrap().scene.contains("1A · omitted"));
        let mut s = Session::new(d).unwrap();
        s.execute(command(&s.document, "ALEX", "Alex", "Beatrice", false))
            .unwrap();
        assert_eq!(s.document.paragraphs[1].text, "  BEATRICE (V.O.)");
        assert_eq!(s.document.paragraphs[2].text, "Alex waits.");
        assert_eq!(s.document.paragraphs[3].text, "ALEXANDER");
        assert_eq!(s.document.paragraphs[5].text, "BEATRICE (CONT'D)");
        assert!(s.document.paragraphs[5].dual);
        assert!(s.document.paragraphs[1].style.italic);
        assert_eq!(s.document.title_page, before.title_page);
        let after = s.document.clone();
        assert!(s.undo());
        assert_eq!(s.document, before);
        assert!(!s.can_undo());
        assert!(s.redo());
        assert_eq!(s.document, after);
    }
    #[test]
    fn rename_whole_names_unicode_case_possessives_and_literal_regex_characters() {
        let d = document(&[
            (Element::Character, "ÉLISE"),
            (
                Element::Action,
                "Élise,ÉLISE élise. Élise’s coat. PréÉlise Élise2 Élise_2 Élise\u{301} Élise-Marie.",
            ),
            (Element::SceneHeading, "INT. ÉLISE ROOM - DAY"),
            (Element::Synopsis, "Élise notes"),
        ]);
        let mut s = Session::new(d).unwrap();
        let p = preview(&s.document, "ÉLISE", "Élise", "Zoë").unwrap();
        for occurrence in &p.occurrences {
            let (a, b) = occurrence.context_match;
            assert_eq!(&occurrence.context[a..b], occurrence.hit.text);
        }
        assert_eq!(p.occurrences.iter().filter(|o| !o.cue).count(), 6);
        s.execute(command(&s.document, "ÉLISE", "Élise", "Zoë", true))
            .unwrap();
        assert_eq!(
            s.document.paragraphs[1].text,
            "Zoë,ZOË zoë. Zoë’s coat. PréÉlise Élise2 Élise_2 Élise\u{301} Zoë-Marie."
        );
        assert_eq!(s.document.paragraphs[2].text, "INT. ZOË ROOM - DAY");
        assert_eq!(s.document.paragraphs[3].text, "Élise notes");
        let d = document(&[
            (Element::Character, "DR. A+"),
            (Element::Action, "Dr. A+ speaks. DrX AAAAA does not."),
        ]);
        assert_eq!(
            preview(&d, "DR. A+", "Dr. A+", "Dr. B")
                .unwrap()
                .occurrences
                .len(),
            2
        );
        let d = document(&[
            (Element::Character, "ANN"),
            (Element::Action, "Ann Marie enters."),
        ]);
        assert_eq!(
            preview(&d, "ANN", "Ann Marie", "Maya").unwrap().occurrences[1]
                .hit
                .text,
            "Ann Marie"
        );
        assert_eq!(prose_name("ANNE-MARIE O'NEIL"), "Anne-Marie O'Neil");
    }
    #[test]
    fn rename_only_approved_mentions_updates_smart_types_and_warns_of_merge() {
        let mut d = document(&[
            (Element::Character, "ALEX"),
            (Element::Action, "Alex sees Alex."),
            (Element::Character, "MAYA"),
        ]);
        *d.smart_types.list_mut(SmartCategory::Characters) =
            vec!["Alex".into(), "MAYA".into(), "Other".into()];
        let p = preview(&d, "ALEX", "Alex", "Maya").unwrap();
        assert!(p.existing_character);
        let mut s = Session::new(d).unwrap();
        s.execute(Command::RenameCharacter {
            old_name: "ALEX".into(),
            prose_name: "Alex".into(),
            new_name: "Maya".into(),
            mentions: vec![p.occurrences[2].hit.clone()],
        })
        .unwrap();
        assert_eq!(s.document.paragraphs[1].text, "Alex sees Maya.");
        assert_eq!(
            s.document.smart_types.list(SmartCategory::Characters),
            &["MAYA", "Other"]
        );
    }
    #[test]
    fn rename_rejects_invalid_or_stale_changes_without_partial_edits_or_history() {
        let mut s = Session::new(document(&[
            (Element::Character, "ALEX"),
            (Element::Action, "Alex waves."),
        ]))
        .unwrap();
        for new in [
            "",
            "ALEX",
            "Maya\nOther",
            "Maya (V.O.)",
            "\0",
            &"a".repeat(257),
        ] {
            assert!(preview(&s.document, "ALEX", "Alex", new).is_err());
        }
        let mut c = command(&s.document, "ALEX", "Alex", "Maya", true);
        if let Command::RenameCharacter { mentions, .. } = &mut c {
            mentions[0].start = 1;
        }
        let before = s.document.clone();
        assert!(s.execute(c).is_err());
        assert_eq!(s.document, before);
        assert!(!s.can_undo());
        let mut c = command(&s.document, "ALEX", "Alex", "Maya", true);
        if let Command::RenameCharacter { mentions, .. } = &mut c {
            mentions.push(mentions[0].clone());
        }
        assert!(s.execute(c).is_err());
        assert!(!s.can_undo());
        let c = command(&s.document, "ALEX", "Alex", "Maya", true);
        s.execute(Command::SetText {
            id: 2,
            text: "Elsewhere, Alex waves.".into(),
        })
        .unwrap();
        let changed = s.document.clone();
        assert!(s.execute(c).is_err());
        assert_eq!(s.document, changed);
        assert!(s.undo());
        assert_eq!(s.document, before);
        assert!(!s.can_undo());
    }
    #[test]
    fn rename_preserves_middle_revisions_lock_offsets_and_native_fdx_runs() {
        let xml = r#"<FinalDraft DocumentType="Script"><Content><Paragraph Type="Character"><Text>ALEX (V.O.)</Text></Paragraph><Paragraph Type="Action"><Text>Alex </Text><Text Style="Italic">quietly crosses the room</Text><Text> with Alex.</Text></Paragraph></Content></FinalDraft>"#;
        let mut d = scrupulous_switcher::fdx::read(xml).unwrap();
        d.standard_revision_sets().unwrap();
        let old = d.revisions[0].id;
        let active = d.revisions[1].id;
        d.active_revision = Some(active);
        d.revision_settings.enabled = true;
        let id = d.paragraphs[1].id;
        d.paragraphs[1].revision_ranges = vec![RevisionRange {
            start: 5,
            end: 29,
            revision: old,
        }];
        let len = d.paragraphs[1].text.chars().count();
        d.locked_pages = vec![LockedPage {
            paragraph: id,
            offset: len,
            label: "1".into(),
            level: 0,
        }];
        let before = d.clone();
        let mut s = Session::new(d).unwrap();
        s.execute(command(&s.document, "ALEX", "Alex", "Beatrice", true))
            .unwrap();
        let p = &s.document.paragraphs[1];
        assert_eq!(p.text, "Beatrice quietly crosses the room with Beatrice.");
        assert_eq!(p.revision_for_offset(9), Some(old));
        assert_eq!(p.revision_for_offset(0), Some(active));
        assert_eq!(s.document.locked_pages[0].offset, len + 8);
        let out = scrupulous_switcher::fdx::write(&s.document).unwrap();
        let middle = out.find(">quietly crosses the room</Text>").unwrap();
        let start = out[..middle].rfind("<Text ").unwrap();
        assert!(out[start..middle].contains("Style=\"Italic\""));
        let reopened = scrupulous_switcher::fdx::read(&out).unwrap();
        assert_eq!(reopened.paragraphs, s.document.paragraphs);
        assert_eq!(reopened.locked_pages, s.document.locked_pages);
        let path = std::path::Path::new("renamed.scrupulous");
        let bytes = scrupulous_switcher::encode(path, &s.document).unwrap();
        assert_eq!(
            scrupulous_switcher::decode(path, &bytes).unwrap(),
            s.document
        );
        assert!(s.undo());
        assert_eq!(s.document, before);
    }
}
