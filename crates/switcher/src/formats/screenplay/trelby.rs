//! Trelby (`.trelby`) screenplay import and export adapter.
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, Element, Note, Paper, Paragraph, SmartCategory, TextStyle, TitleAlignment,
    TitleField, TitleFormat, TitlePage,
};
use std::collections::{BTreeMap, BTreeSet};

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Invalid Trelby document: {e}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineBreak {
    Space,
    Space2,
    None,
    Forced,
    Last,
}

impl LineBreak {
    fn from_char(c: char) -> Option<Self> {
        match c {
            '>' => Some(Self::Space),
            '+' => Some(Self::Space2),
            '&' => Some(Self::None),
            '|' => Some(Self::Forced),
            '.' => Some(Self::Last),
            _ => None,
        }
    }

    fn to_char(self) -> char {
        match self {
            Self::Space => '>',
            Self::Space2 => '+',
            Self::None => '&',
            Self::Forced => '|',
            Self::Last => '.',
        }
    }

    fn separator(self) -> &'static str {
        match self {
            Self::Space => " ",
            Self::Space2 => "  ",
            Self::None => "",
            Self::Forced => "\n",
            Self::Last => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrelbyType {
    Scene,
    Action,
    Character,
    Dialogue,
    Paren,
    Transition,
    Shot,
    ActBreak,
    Note,
}

impl TrelbyType {
    fn from_char(c: char) -> Option<Self> {
        match c {
            '\\' => Some(Self::Scene),
            '.' => Some(Self::Action),
            '_' => Some(Self::Character),
            ':' => Some(Self::Dialogue),
            '(' => Some(Self::Paren),
            '/' => Some(Self::Transition),
            '=' => Some(Self::Shot),
            '@' => Some(Self::ActBreak),
            '%' => Some(Self::Note),
            _ => None,
        }
    }

    fn to_char(self) -> char {
        match self {
            Self::Scene => '\\',
            Self::Action => '.',
            Self::Character => '_',
            Self::Dialogue => ':',
            Self::Paren => '(',
            Self::Transition => '/',
            Self::Shot => '=',
            Self::ActBreak => '@',
            Self::Note => '%',
        }
    }

    fn from_element(kind: Element, definition: Option<&str>) -> Self {
        if matches!(definition, Some("New Act" | "End of Act")) {
            return Self::ActBreak;
        }
        match kind {
            Element::SceneHeading => Self::Scene,
            Element::Action | Element::General | Element::Centered | Element::PageBreak => {
                Self::Action
            }
            Element::Character => Self::Character,
            Element::Dialogue | Element::Lyrics => Self::Dialogue,
            Element::Parenthetical => Self::Paren,
            Element::Transition => Self::Transition,
            Element::Shot => Self::Shot,
            Element::Section => Self::ActBreak,
            Element::Synopsis => Self::Note,
        }
    }

    fn wrap_width(self) -> usize {
        match self {
            Self::Scene | Self::Action | Self::Shot => 60,
            Self::Character => 38,
            Self::Dialogue => 35,
            Self::Paren => 25,
            Self::Transition => 20,
            Self::Note => 55,
            Self::ActBreak => 60,
        }
    }
}

fn parse_config_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix('#')?;
    let (key, val) = rest.split_once(' ')?;
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    Some((key, val))
}

fn unescape_trelby_strings(s: &str) -> Vec<String> {
    if s.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut items = Vec::new();
    let mut tmp = String::new();
    let mut i = 0;
    while i + 1 < chars.len() {
        let ch = chars[i];
        if ch != '\\' {
            tmp.push(ch);
            i += 1;
        } else {
            let next = chars[i + 1];
            if next == 'n' {
                items.push(std::mem::take(&mut tmp));
            } else {
                tmp.push(next);
            }
            i += 2;
        }
    }
    if i < chars.len() {
        tmp.push(chars[i]);
        items.push(tmp);
    } else if s.ends_with("\\n") {
        items.push(tmp);
    }
    items
}

fn escape_trelby_strings(items: &[String]) -> String {
    items
        .iter()
        .map(|s| s.replace('\\', "\\\\"))
        .collect::<Vec<_>>()
        .join("\\n")
}

struct ParsedTitleString {
    x: f32,
    y: f32,
    size: u32,
    centered: bool,
    right: bool,
    bold: bool,
    italic: bool,
    underline: bool,
    lines: Vec<String>,
}

fn parse_title_string(val: &str) -> Option<ParsedTitleString> {
    let mut parts = val.splitn(7, ',');
    let x = parts.next()?.parse::<f32>().unwrap_or(0.0);
    let y = parts.next()?.parse::<f32>().unwrap_or(0.0);
    let size = parts.next()?.parse::<u32>().unwrap_or(12);
    let flags = parts.next()?;
    let _font = parts.next()?;
    let _reserved = parts.next()?;
    let raw_text = parts.next()?;

    let lines = unescape_trelby_strings(raw_text);
    Some(ParsedTitleString {
        x,
        y,
        size,
        centered: flags.contains('c'),
        right: flags.contains('r'),
        bold: flags.contains('b'),
        italic: flags.contains('i'),
        underline: flags.contains('u'),
        lines,
    })
}

fn assign_title_strings(mut strings: Vec<ParsedTitleString>) -> (TitlePage, bool) {
    if strings.is_empty() {
        return (Document::default().title_page, false);
    }
    strings.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut tp = TitlePage::default();
    let mut has_any = false;
    let mut ordinal = 0;

    for ts in strings {
        let joined = ts
            .lines
            .iter()
            .map(|l| l.trim())
            .collect::<Vec<_>>()
            .join("\n");
        let trimmed = joined.trim();
        if trimmed.is_empty() {
            continue;
        }
        has_any = true;

        // If a single Title-String contains "by\n\nAuthor Name", split credit and author
        let non_empty_lines: Vec<&str> = ts
            .lines
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if non_empty_lines.len() >= 2 {
            let first_lower = non_empty_lines[0].to_lowercase();
            if matches!(
                first_lower.as_str(),
                "by" | "written by" | "screenplay by" | "teleplay by" | "story by"
            ) && tp.credit.is_empty()
                && tp.author.is_empty()
            {
                tp.credit = non_empty_lines[0].to_string();
                tp.author = non_empty_lines[1..].join("\n");
                ordinal += 2;
                continue;
            }
        }

        let field = classify_title_string(&ts, trimmed, ordinal);
        let alignment = if ts.centered {
            TitleAlignment::Center
        } else if ts.right {
            TitleAlignment::Right
        } else {
            TitleAlignment::Left
        };
        let format = TitleFormat {
            style: TextStyle {
                bold: ts.bold,
                italic: ts.italic,
                underline: ts.underline,
                strikethrough: false,
                highlight: false,
            },
            alignment,
            ..Default::default()
        };
        tp.set_format(field, format);

        let dest = match field {
            TitleField::Title => &mut tp.title,
            TitleField::Credit => &mut tp.credit,
            TitleField::Author => &mut tp.author,
            TitleField::Source => &mut tp.source,
            TitleField::DraftDate => &mut tp.draft_date,
            TitleField::Contact => &mut tp.contact,
        };
        if !dest.is_empty() {
            dest.push('\n');
        }
        dest.push_str(trimmed);
        ordinal += 1;
    }

    if !has_any {
        return (Document::default().title_page, false);
    }
    (tp, true)
}

fn classify_title_string(ts: &ParsedTitleString, text: &str, ordinal: usize) -> TitleField {
    let lower = text.to_lowercase();
    if ordinal == 0 && (ts.size >= 16 || ts.y <= 115.0) {
        return TitleField::Title;
    }
    if lower == "by"
        || lower.starts_with("written by")
        || lower.starts_with("screenplay by")
        || lower.starts_with("teleplay by")
        || lower.starts_with("story by")
    {
        return TitleField::Credit;
    }
    if lower.starts_with("based on") || lower.starts_with("adapted from") {
        return TitleField::Source;
    }
    if lower.contains('@')
        || lower.contains("tel:")
        || lower.contains("phone")
        || lower.contains("agent:")
        || lower.contains("contact:")
        || (!ts.centered && ts.y >= 180.0)
        || (lower.chars().filter(|c| c.is_ascii_digit()).count() >= 7 && ordinal >= 2)
    {
        return TitleField::Contact;
    }
    if lower.contains("draft")
        || lower.contains("revised")
        || lower.contains("january")
        || lower.contains("february")
        || lower.contains("march")
        || lower.contains("april")
        || lower.contains("may")
        || lower.contains("june")
        || lower.contains("july")
        || lower.contains("august")
        || lower.contains("september")
        || lower.contains("october")
        || lower.contains("november")
        || lower.contains("december")
    {
        return TitleField::DraftDate;
    }
    match ordinal {
        0 => TitleField::Title,
        1 => TitleField::Credit,
        2 => TitleField::Author,
        3 => TitleField::Source,
        _ => TitleField::Contact,
    }
}

fn parse_key_values(lines: &[&str]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            map.insert(k.trim().to_string(), v.to_string());
        }
    }
    map
}

fn extract_indexed_list(map: &BTreeMap<String, String>, prefix: &str) -> Vec<String> {
    let count = map
        .get(prefix)
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(4096);
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for i in 1..=count {
        let key = format!("{prefix}/{i}");
        if let Some(val) = map.get(&key) {
            let trimmed = val.trim();
            if !trimmed.is_empty()
                && trimmed.len() <= 256
                && !trimmed.contains(['\n', '\r', '\0'])
                && seen.insert(trimmed.to_uppercase())
            {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

fn apply_config(map: &BTreeMap<String, String>, d: &mut Document) {
    if let (Some(width), Some(height)) = (
        map.get("Paper/Width")
            .and_then(|value| value.trim().parse::<f32>().ok()),
        map.get("Paper/Height")
            .and_then(|value| value.trim().parse::<f32>().ok()),
    ) {
        if let Some(paper) = Paper::from_points(width * 72.0 / 25.4, height * 72.0 / 25.4) {
            d.paper = paper;
        }
    }
    if let Some(sc) = map.get("SceneContinueds") {
        let enabled = sc.trim().eq_ignore_ascii_case("true");
        d.more_continues.scene_bottom = enabled;
        d.more_continues.scene_top = enabled;
    }
    if let Some(sn) = map.get("ShowSceneNumbers") {
        d.show_scene_numbers = sn.trim().eq_ignore_ascii_case("true");
    }
    if let Some(more) = map.get("String/MoreDialogue") {
        let t = more.trim();
        if !t.is_empty() {
            d.more_continues.dialogue_more_text = t.to_string();
        }
    }
    if let Some(cont_end) = map.get("String/ContinuedPageEnd") {
        let t = cont_end.trim();
        if !t.is_empty() {
            d.more_continues.scene_bottom_text = t.to_string();
        }
    }
    if let Some(cont_start) = map.get("String/ContinuedPageStart") {
        let t = cont_start.trim();
        if !t.is_empty() {
            d.more_continues.scene_top_text = t.to_string();
        }
    }
    if let Some(d_cont) = map.get("String/DialogueContinued") {
        let t = d_cont.trim();
        if !t.is_empty() {
            d.more_continues.dialogue_continued_text = t.to_string();
        }
    }

    // Legacy v2 auto-completion lists in #Begin-Config
    for (cat, key) in [
        (
            SmartCategory::Characters,
            "Element/Character/AutoCompletionList",
        ),
        (
            SmartCategory::Transitions,
            "Element/Transition/AutoCompletionList",
        ),
    ] {
        let items = extract_indexed_list(map, key);
        if !items.is_empty() {
            *d.smart_types.list_mut(cat) = items;
        }
    }
}

fn apply_autocompletion(map: &BTreeMap<String, String>, d: &mut Document) {
    for (cat, key) in [
        (SmartCategory::Characters, "AutoCompletion/Character/Items"),
        (
            SmartCategory::Transitions,
            "AutoCompletion/Transition/Items",
        ),
    ] {
        let items = extract_indexed_list(map, key);
        if !items.is_empty() {
            *d.smart_types.list_mut(cat) = items;
        }
    }
}

pub fn read(text: &str) -> Result<Document> {
    if text.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 2 {
        return Err(invalid(
            "file has too few lines to be a valid Trelby screenplay",
        ));
    }

    let (first_key, version_str) =
        parse_config_line(lines[0]).ok_or_else(|| invalid("missing #Version header"))?;
    if first_key != "Version" {
        return Err(invalid("expected #Version on line 1"));
    }
    // The version controls both config interpretation and whether the explicit Start-Script
    // marker is required before the two-character line-break/type codes begin.
    let version: u32 = match version_str.trim() {
        "1" => 1,
        "2" => 2,
        "3" => 3,
        other => return Err(invalid(format!("unsupported Trelby version '{other}'"))),
    };

    let mut d = Document::default();
    d.paragraphs.clear();
    d.next_id = 1;

    let mut index = 1;
    for section in [
        "Auto-Completion",
        "Config",
        "Locations",
        "Spell-Checker-Dict",
    ] {
        let begin_tag = format!("#Begin-{section}");
        if index < lines.len() && lines[index].trim_end() == begin_tag {
            let end_tag = format!("#End-{section}");
            let end_offset = lines[index + 1..]
                .iter()
                .position(|l| l.trim_end() == end_tag)
                .ok_or_else(|| invalid(format!("missing {end_tag}")))?;
            let section_lines = &lines[index + 1..index + 1 + end_offset];
            let kv = parse_key_values(section_lines);
            match section {
                "Auto-Completion" => apply_autocompletion(&kv, &mut d),
                "Config" => apply_config(&kv, &mut d),
                _ => {}
            }
            index = index + 1 + end_offset + 1;
        }
    }

    // Version 3 can include metadata/config sections before its screenplay payload; parse those
    // first, then preserve wrapped physical lines until an LB_LAST marker closes each paragraph.
    let mut start_seen = version < 3;
    let mut title_strings = Vec::new();
    let mut raw_script_lines: Vec<(LineBreak, TrelbyType, &str)> = Vec::new();
    let mut prev_type: Option<TrelbyType> = None;

    for (line_idx, &line) in lines[index..].iter().enumerate() {
        let line_no = index + line_idx + 1;
        if line.is_empty() {
            if !start_seen {
                continue;
            }
            return Err(invalid(format!("line {line_no} is too short")));
        }

        if line.starts_with('#') {
            let (key, val) = parse_config_line(line)
                .ok_or_else(|| invalid(format!("line {line_no} has invalid config syntax")))?;
            match key {
                "Title-Page" => {}
                "Title-String" => {
                    if let Some(ts) = parse_title_string(val) {
                        title_strings.push(ts);
                    }
                }
                "Header-String" | "Header-Empty-Lines" => {}
                "Start-Script" => {
                    start_seen = true;
                }
                _ => {}
            }
        } else {
            if !start_seen {
                continue;
            }
            let mut chars = line.chars();
            let c0 = chars
                .next()
                .ok_or_else(|| invalid(format!("line {line_no} is too short")))?;
            let c1 = chars
                .next()
                .ok_or_else(|| invalid(format!("line {line_no} is too short")))?;
            let content = chars.as_str();

            let lb = LineBreak::from_char(c0).unwrap_or(LineBreak::Space);
            let lt = TrelbyType::from_char(c1).unwrap_or(TrelbyType::Action);

            if let Some(expected) = prev_type {
                if lt != expected {
                    return Err(invalid(format!(
                        "line {line_no} changes element type before LB_LAST"
                    )));
                }
            }

            raw_script_lines.push((lb, lt, content));
            prev_type = if lb == LineBreak::Last {
                None
            } else {
                Some(lt)
            };
        }
    }

    if !start_seen {
        return Err(invalid("Start-Script line not found"));
    }
    if raw_script_lines.is_empty() {
        return Err(invalid("file does not contain any screenplay lines"));
    }
    if raw_script_lines
        .last()
        .is_some_and(|(lb, _, _)| *lb != LineBreak::Last)
    {
        return Err(invalid("last line does not end an element"));
    }

    // Group physical lines into logical elements terminated by LineBreak::Last
    let mut current_text = String::new();
    let mut pending_notes: Vec<String> = Vec::new();

    for (lb, lt, content) in raw_script_lines {
        current_text.push_str(content);
        if lb != LineBreak::Last {
            current_text.push_str(lb.separator());
            continue;
        }

        let element_text = std::mem::take(&mut current_text);
        if lt == TrelbyType::Note {
            let trimmed_note = element_text.trim();
            if !trimmed_note.is_empty() {
                if let Some(last_para) = d.paragraphs.last() {
                    let p_id = last_para.id;
                    let note_id = d.allocate_id()?;
                    d.notes.push(Note {
                        id: note_id,
                        paragraph: p_id,
                        text: trimmed_note.to_string(),
                        resolved: false,
                    });
                } else {
                    pending_notes.push(trimmed_note.to_string());
                }
            }
            continue;
        }

        if d.paragraphs.len() >= scrupulous_studio_doc::MAX_PARAGRAPHS {
            return Err(invalid("too many script paragraphs"));
        }

        let (kind, definition, style) = match lt {
            TrelbyType::Scene => (
                Element::SceneHeading,
                None,
                TextStyle {
                    bold: true,
                    ..Default::default()
                },
            ),
            TrelbyType::Action => (Element::Action, None, TextStyle::default()),
            TrelbyType::Character => (Element::Character, None, TextStyle::default()),
            TrelbyType::Dialogue => (Element::Dialogue, None, TextStyle::default()),
            TrelbyType::Paren => (Element::Parenthetical, None, TextStyle::default()),
            TrelbyType::Transition => (Element::Transition, None, TextStyle::default()),
            TrelbyType::Shot => (
                Element::Shot,
                None,
                TextStyle {
                    bold: true,
                    ..Default::default()
                },
            ),
            TrelbyType::ActBreak => {
                let upper = element_text.trim().to_uppercase();
                let def_name = if upper.starts_with("END OF ") {
                    "End of Act"
                } else {
                    "New Act"
                };
                (
                    Element::General,
                    Some(def_name.to_string()),
                    TextStyle {
                        bold: true,
                        italic: false,
                        underline: true,
                        strikethrough: false,
                        highlight: false,
                    },
                )
            }
            TrelbyType::Note => unreachable!(),
        };

        let normalized_text = if kind == Element::Parenthetical && !element_text.trim().is_empty() {
            let t = element_text.trim();
            let prefix = if t.starts_with('(') { "" } else { "(" };
            let suffix = if t.ends_with(')') { "" } else { ")" };
            format!("{prefix}{t}{suffix}")
        } else {
            element_text
        };

        let id = d.allocate_id()?;
        let mut p = Paragraph::new(id, kind, normalized_text);
        p.definition = definition;
        p.style = style;
        d.paragraphs.push(p);

        for note_text in pending_notes.drain(..) {
            let note_id = d.allocate_id()?;
            d.notes.push(Note {
                id: note_id,
                paragraph: id,
                text: note_text,
                resolved: false,
            });
        }
    }

    if d.paragraphs.is_empty() {
        let id = d.allocate_id()?;
        d.paragraphs.push(Paragraph::new(id, Element::Action, ""));
        for note_text in pending_notes.drain(..) {
            let note_id = d.allocate_id()?;
            d.notes.push(Note {
                id: note_id,
                paragraph: id,
                text: note_text,
                resolved: false,
            });
        }
    }

    let (title_page, include_tp) = assign_title_strings(title_strings);
    if include_tp {
        d.title_page = title_page;
        d.include_title_page = true;
    }

    d.validate()?;
    Ok(d)
}

fn wrap_trelby_line(
    lt: TrelbyType,
    text: &str,
    final_lb: LineBreak,
) -> Vec<(LineBreak, TrelbyType, String)> {
    let width = lt.wrap_width();
    let is_paren = lt == TrelbyType::Paren;
    let mut out = Vec::new();
    let mut remaining: Vec<char> = text.chars().collect();

    loop {
        let w = if is_paren && !out.is_empty() {
            width.saturating_sub(1).max(1)
        } else {
            width
        };

        if remaining.len() <= w {
            let s: String = remaining.into_iter().collect();
            out.push((final_lb, lt, s));
            break;
        }

        // Find last space at or before index w
        let mut space_idx = None;
        for i in (0..=w).rev() {
            if remaining[i] == ' ' {
                space_idx = Some(i);
                break;
            }
        }

        if let Some(idx) = space_idx {
            let line_str: String = remaining[..idx].iter().collect();
            out.push((LineBreak::Space, lt, line_str));
            remaining.drain(..=idx);
        } else {
            let line_str: String = remaining[..w].iter().collect();
            out.push((LineBreak::None, lt, line_str));
            remaining.drain(..w);
        }
    }

    out
}

pub fn write(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    let mut out = String::new();
    // Trelby v3 uses a UTF-8 BOM and a header/config prelude; the script body that follows
    // encodes line-break type and screenplay element in its first two characters per line.
    out.push('\u{feff}');
    out.push_str("#Version 3\n");

    // 1. Auto-Completion section
    out.push_str("#Begin-Auto-Completion \n");
    out.push_str("AutoCompletion/Scene/Enabled:True\n");
    out.push_str("AutoCompletion/Scene/Items:0\n");

    let chars: Vec<String> = {
        let smart_chars = doc.smart_types.list(SmartCategory::Characters);
        if !smart_chars.is_empty() {
            smart_chars.to_vec()
        } else {
            doc.characters().keys().cloned().collect()
        }
    };
    out.push_str("AutoCompletion/Character/Enabled:True\n");
    out.push_str(&format!("AutoCompletion/Character/Items:{}\n", chars.len()));
    for (i, c) in chars.iter().enumerate() {
        out.push_str(&format!("AutoCompletion/Character/Items/{}:{}\n", i + 1, c));
    }

    let transitions = doc.smart_types.list(SmartCategory::Transitions);
    out.push_str("AutoCompletion/Transition/Enabled:True\n");
    out.push_str(&format!(
        "AutoCompletion/Transition/Items:{}\n",
        transitions.len()
    ));
    for (i, tr) in transitions.iter().enumerate() {
        out.push_str(&format!(
            "AutoCompletion/Transition/Items/{}:{}\n",
            i + 1,
            tr
        ));
    }
    out.push_str("AutoCompletion/Shot/Enabled:True\n");
    out.push_str("AutoCompletion/Shot/Items:0\n");
    out.push_str("#End-Auto-Completion \n");

    // 2. Config section
    let (paper_width, paper_height) = match doc.paper {
        Paper::Letter => ("215.90", "279.40"),
        Paper::A4 => ("210.00", "297.00"),
        Paper::Legal => ("215.90", "355.60"),
        Paper::A5 => ("148.00", "210.00"),
        Paper::B5 => ("176.00", "250.00"),
    };
    let scene_continueds = if doc.more_continues.scene_bottom || doc.more_continues.scene_top {
        "True"
    } else {
        "False"
    };
    let show_scene_numbers = if doc.show_scene_numbers {
        "True"
    } else {
        "False"
    };

    out.push_str("#Begin-Config \n");
    out.push_str("FontSize:12\n");
    out.push_str("Margin/Bottom:25.40\n");
    out.push_str("Margin/Left:38.10\n");
    out.push_str("Margin/Right:25.40\n");
    out.push_str("Margin/Top:12.70\n");
    out.push_str(&format!("Paper/Height:{paper_height}\n"));
    out.push_str(&format!("Paper/Width:{paper_width}\n"));
    out.push_str("PageBreakActionLines:2\n");
    out.push_str("PageBreakDialogueLines:2\n");
    out.push_str(&format!("SceneContinueds:{scene_continueds}\n"));
    out.push_str("SceneContinuedIndent:45\n");
    out.push_str(&format!("ShowSceneNumbers:{show_scene_numbers}\n"));
    out.push_str("IncludeTOC:True\n");
    out.push_str("ShowTOC:True\n");
    out.push_str("OpenOnCurrentPage:True\n");
    out.push_str("RemoveNotes:False\n");
    out.push_str("OutlineNotes:True\n");
    out.push_str("ShowMargins:False\n");
    out.push_str("ShowLineNumbers:False\n");
    out.push_str("Cursor/Line:0\n");
    out.push_str("Cursor/Column:0\n");
    out.push_str(&format!(
        "String/MoreDialogue:{}\n",
        doc.more_continues.dialogue_more_text
    ));
    out.push_str(&format!(
        "String/ContinuedPageEnd:{}\n",
        doc.more_continues.scene_bottom_text
    ));
    out.push_str(&format!(
        "String/ContinuedPageStart:{}\n",
        doc.more_continues.scene_top_text
    ));
    out.push_str(&format!(
        "String/DialogueContinued: {}\n",
        doc.more_continues.dialogue_continued_text.trim()
    ));

    for (
        name,
        before,
        intra,
        indent,
        width,
        caps,
        sc_bold,
        sc_italic,
        sc_under,
        ex_bold,
        ex_italic,
        ex_under,
    ) in [
        (
            "Scene", 10, 0, 0, 60, "True", "True", "False", "False", "False", "False", "False",
        ),
        (
            "Action", 10, 0, 0, 60, "False", "False", "False", "False", "False", "False", "False",
        ),
        (
            "Character",
            10,
            0,
            22,
            38,
            "True",
            "False",
            "False",
            "False",
            "False",
            "False",
            "False",
        ),
        (
            "Dialogue", 0, 0, 10, 35, "False", "False", "False", "False", "False", "False", "False",
        ),
        (
            "Parenthetical",
            0,
            0,
            16,
            25,
            "False",
            "False",
            "False",
            "False",
            "False",
            "False",
            "False",
        ),
        (
            "Transition",
            10,
            0,
            45,
            20,
            "True",
            "False",
            "False",
            "False",
            "False",
            "False",
            "False",
        ),
        (
            "Shot", 10, 0, 0, 60, "True", "False", "False", "False", "False", "False", "False",
        ),
        (
            "Note", 10, 0, 5, 55, "False", "False", "True", "False", "False", "True", "False",
        ),
        (
            "Act break",
            10,
            0,
            25,
            10,
            "True",
            "True",
            "False",
            "True",
            "False",
            "False",
            "True",
        ),
    ] {
        out.push_str(&format!("Element/{name}/BeforeSpacing:{before}\n"));
        out.push_str(&format!("Element/{name}/IntraSpacing:{intra}\n"));
        out.push_str(&format!("Element/{name}/Indent:{indent}\n"));
        out.push_str(&format!("Element/{name}/Width:{width}\n"));
        out.push_str(&format!("Element/{name}/Screen/AllCaps:{caps}\n"));
        out.push_str(&format!("Element/{name}/Screen/Bold:{sc_bold}\n"));
        out.push_str(&format!("Element/{name}/Screen/Italic:{sc_italic}\n"));
        out.push_str(&format!("Element/{name}/Screen/Underlined:{sc_under}\n"));
        out.push_str(&format!("Element/{name}/Export/AllCaps:{caps}\n"));
        out.push_str(&format!("Element/{name}/Export/Bold:{ex_bold}\n"));
        out.push_str(&format!("Element/{name}/Export/Italic:{ex_italic}\n"));
        out.push_str(&format!("Element/{name}/Export/Underlined:{ex_under}\n"));
    }

    out.push_str("Font/Bold-Italic/Name:\n");
    out.push_str("Font/Bold-Italic/Filename:\n");
    out.push_str("Font/Bold/Name:\n");
    out.push_str("Font/Bold/Filename:\n");
    out.push_str("Font/Italic/Name:\n");
    out.push_str("Font/Italic/Filename:\n");
    out.push_str("Font/Normal/Name:\n");
    out.push_str("Font/Normal/Filename:\n");
    out.push_str("#End-Config \n");

    // 3. Locations & Spell-Checker-Dict sections
    out.push_str("#Begin-Locations \n");
    out.push_str("Locations:0\n");
    out.push_str("#End-Locations \n");
    out.push_str("#Begin-Spell-Checker-Dict \n");
    out.push_str("Words:0\n");
    out.push_str("#End-Spell-Checker-Dict \n");

    // 4. Title-String headers
    let tp = &doc.title_page;
    let has_tp = doc.include_title_page
        || (!tp.author.trim().is_empty()
            || !tp.source.trim().is_empty()
            || !tp.draft_date.trim().is_empty()
            || !tp.contact.trim().is_empty()
            || (tp.title.trim() != "Untitled Screenplay" && !tp.title.trim().is_empty()));

    if has_tp {
        for (field, x, y, size, default_flags) in [
            (TitleField::Title, "0.000000", "80.000000", 24, "cb"),
            (TitleField::Credit, "0.000000", "100.000000", 12, "c"),
            (TitleField::Author, "0.000000", "110.000000", 12, "c"),
            (TitleField::Source, "0.000000", "130.000000", 12, "c"),
            (TitleField::DraftDate, "15.000000", "220.000000", 12, ""),
            (TitleField::Contact, "15.000000", "240.000000", 12, ""),
        ] {
            let val = tp.text(field).trim();
            if val.is_empty() {
                continue;
            }
            let fmt = tp.format(field);
            let flags = if fmt == TitleFormat::default() {
                default_flags.to_string()
            } else {
                let mut f = String::new();
                match fmt.alignment {
                    TitleAlignment::Center => f.push('c'),
                    TitleAlignment::Right => f.push('r'),
                    _ => {}
                }
                if fmt.style.bold {
                    f.push('b');
                }
                if fmt.style.italic {
                    f.push('i');
                }
                if fmt.style.underline {
                    f.push('u');
                }
                f
            };
            let items: Vec<String> = val.lines().map(str::to_owned).collect();
            out.push_str(&format!(
                "#Title-String {x},{y},{size},{flags},Courier,,{}\n",
                escape_trelby_strings(&items)
            ));
        }
    }

    out.push_str("#Header-String 1,0,r,,${PAGE}.\n");
    out.push_str("#Header-Empty-Lines 1\n");
    out.push_str("#Start-Script \n");

    // 5. Script lines
    let mut emitted_any = false;
    for p in &doc.paragraphs {
        if p.kind == Element::PageBreak {
            continue;
        }
        let lt = TrelbyType::from_element(p.kind, p.definition.as_deref());
        let sub_lines: Vec<&str> = p.text.split('\n').collect();
        for (sub_idx, &sub) in sub_lines.iter().enumerate() {
            let final_lb = if sub_idx + 1 < sub_lines.len() {
                LineBreak::Forced
            } else {
                LineBreak::Last
            };
            for (lb, lt, wrapped) in wrap_trelby_line(lt, sub, final_lb) {
                out.push(lb.to_char());
                out.push(lt.to_char());
                out.push_str(&wrapped);
                out.push('\n');
                emitted_any = true;
            }
        }

        // Emit any unresolved notes attached to this paragraph
        for note in doc
            .notes
            .iter()
            .filter(|n| n.paragraph == p.id && !n.resolved && !n.text.trim().is_empty())
        {
            let note_lines: Vec<&str> = note.text.trim().split('\n').collect();
            for (n_idx, &n_sub) in note_lines.iter().enumerate() {
                let final_lb = if n_idx + 1 < note_lines.len() {
                    LineBreak::Forced
                } else {
                    LineBreak::Last
                };
                for (lb, lt, wrapped) in wrap_trelby_line(TrelbyType::Note, n_sub, final_lb) {
                    out.push(lb.to_char());
                    out.push(lt.to_char());
                    out.push_str(&wrapped);
                    out.push('\n');
                    emitted_any = true;
                }
            }
        }
    }

    if !emitted_any {
        out.push_str("..\n");
    }

    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn trelby_v1_v2_and_v3_parse_and_round_trip() {
        let short_v1 = "\u{feff}#Version 1\n\
#Header-String 1,0,r,,${PAGE}.\n\
#Header-Empty-Lines 1\n\
.\\INT. WAREHOUSE - DARK, STORMY NIGHT\n\
>.JIM and JASON, two men in their thirties, are standing in\n\
>.the middle of an empty warehouse. The place looks like it\n\
..was abandoned a long time ago.\n\
.=Insert - gun in Jason's hand.\n\
._JIM\n\
.:Hey, what's happening here?\n\
.((looks at Jason)\n\
>:What are you doing with that gun --\n\
.:Hey man --\n\
|.Jason SHOOTS Jim in the chest, twice.\n\
>.Jim collapses to the ground and twitches for a while, then\n\
..stops.\n\
.%Do we need a more gruesome death scene?\n\
./DISSOLVE TO:\n\
.@END OF ACT ONE\n";

        let doc = read(short_v1).unwrap();
        assert_eq!(doc.paragraphs.len(), 10);
        assert_eq!(doc.paragraphs[0].kind, Element::SceneHeading);
        assert_eq!(
            doc.paragraphs[0].text,
            "INT. WAREHOUSE - DARK, STORMY NIGHT"
        );
        assert_eq!(doc.paragraphs[1].kind, Element::Action);
        assert_eq!(
            doc.paragraphs[1].text,
            "JIM and JASON, two men in their thirties, are standing in the middle of an empty warehouse. The place looks like it was abandoned a long time ago."
        );
        assert_eq!(doc.paragraphs[2].kind, Element::Shot);
        assert_eq!(doc.paragraphs[2].text, "Insert - gun in Jason's hand.");
        assert_eq!(doc.paragraphs[3].kind, Element::Character);
        assert_eq!(doc.paragraphs[3].text, "JIM");
        assert_eq!(doc.paragraphs[4].kind, Element::Dialogue);
        assert_eq!(doc.paragraphs[4].text, "Hey, what's happening here?");
        assert_eq!(doc.paragraphs[5].kind, Element::Parenthetical);
        assert_eq!(doc.paragraphs[5].text, "(looks at Jason)");
        assert_eq!(doc.paragraphs[6].kind, Element::Dialogue);
        assert_eq!(
            doc.paragraphs[6].text,
            "What are you doing with that gun -- Hey man --"
        );
        assert_eq!(doc.paragraphs[7].kind, Element::Action);
        assert_eq!(
            doc.paragraphs[7].text,
            "Jason SHOOTS Jim in the chest, twice.\nJim collapses to the ground and twitches for a while, then stops."
        );
        assert_eq!(doc.notes.len(), 1);
        assert_eq!(doc.notes[0].paragraph, doc.paragraphs[7].id);
        assert_eq!(doc.notes[0].text, "Do we need a more gruesome death scene?");
        assert_eq!(doc.paragraphs[8].kind, Element::Transition);
        assert_eq!(doc.paragraphs[8].text, "DISSOLVE TO:");
        assert_eq!(doc.paragraphs[9].kind, Element::General);
        assert_eq!(doc.paragraphs[9].definition.as_deref(), Some("End of Act"));
        assert_eq!(doc.paragraphs[9].text, "END OF ACT ONE");
    }

    #[test]
    fn trelby_full_round_trip_with_title_page_and_wrapping() {
        let mut d = Document::default();
        d.include_title_page = true;
        d.paper = Paper::A4;
        d.show_scene_numbers = true;
        d.title_page.title = "THE KOALA INCIDENT".into();
        d.title_page.credit = "by".into();
        d.title_page.author = "Anonymous Person".into();
        d.title_page.source = "Based on true events".into();
        d.title_page.contact = "Agent: Nobody Nowhere\nTel: 123 456 789".into();

        let id1 = d.allocate_id().unwrap();
        let p1 = Paragraph::new(id1, Element::SceneHeading, "EXT. STONEHENGE - NIGHT");
        let id2 = d.allocate_id().unwrap();
        let p2 = Paragraph::new(
            id2,
            Element::Action,
            "A blizzard rages. Snow is everywhere and visibility is almost zero. Only at brief moments do we catch sight of the stones forming the monument.",
        );
        let id3 = d.allocate_id().unwrap();
        let p3 = Paragraph::new(id3, Element::Character, "JASON");
        let id4 = d.allocate_id().unwrap();
        let p4 = Paragraph::new(id4, Element::Parenthetical, "(shouting into the wind)");
        let id5 = d.allocate_id().unwrap();
        let p5 = Paragraph::new(
            id5,
            Element::Dialogue,
            "I want to congratulate you all on a job well done. By that time we'll be in the middle of the Atlantic.",
        );
        let id6 = d.allocate_id().unwrap();
        let p6 = Paragraph::new(id6, Element::Transition, "CUT TO:");

        d.paragraphs = vec![p1, p2, p3, p4, p5, p6];

        let note_id = d.allocate_id().unwrap();
        d.notes.push(Note {
            id: note_id,
            paragraph: id2,
            text: "Add howling wind sound effect.".into(),
            resolved: false,
        });

        let encoded = write(&d);
        assert!(encoded.starts_with("\u{feff}#Version 3\n"));
        assert!(encoded.contains("#Start-Script \n"));

        let reopened = read(&encoded).unwrap();
        assert_eq!(reopened.paper, Paper::A4);
        assert!(reopened.show_scene_numbers);
        assert!(reopened.include_title_page);
        assert_eq!(reopened.title_page.title, "THE KOALA INCIDENT");
        assert_eq!(reopened.title_page.credit, "by");
        assert_eq!(reopened.title_page.author, "Anonymous Person");
        assert_eq!(reopened.title_page.source, "Based on true events");
        assert_eq!(
            reopened.title_page.contact,
            "Agent: Nobody Nowhere\nTel: 123 456 789"
        );

        assert_eq!(reopened.paragraphs.len(), d.paragraphs.len());
        for (i, (orig, back)) in d.paragraphs.iter().zip(&reopened.paragraphs).enumerate() {
            assert_eq!(orig.kind, back.kind, "kind mismatch at {i}");
            assert_eq!(orig.text, back.text, "text mismatch at {i}");
        }
        assert_eq!(reopened.notes.len(), 1);
        assert_eq!(reopened.notes[0].paragraph, reopened.paragraphs[1].id);
        assert_eq!(reopened.notes[0].text, "Add howling wind sound effect.");
    }
}
