//! Read-only scene/entity analysis, using shared print pagination and stable scene IDs.
use regex::{Regex, RegexBuilder, RegexSetBuilder};
use scrupulous_studio_doc::{Color, Document, Element, Id, character_name};
use scrupulous_studio_layout::Layout;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const BUILTINS: [&str; 3] = ["Characters", "Locations", "Hashtags"];
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pattern {
    pub name: String,
    pub pattern: String,
    pub flags: String,
    pub description: String,
}
pub fn validate_patterns(patterns: &[Pattern]) -> Result<(), String> {
    if patterns.len() > 32 {
        return Err("Use at most 32 custom entity types.".into());
    }
    let mut names: BTreeSet<_> = BUILTINS.into_iter().map(str::to_uppercase).collect();
    for p in patterns {
        if p.name.trim().is_empty()
            || p.name.len() > 64
            || p.description.len() > 512
            || p.name.contains(['\n', '\0'])
        {
            return Err(
                "Give each entity type a name of 1–64 bytes and a description under 512 bytes."
                    .into(),
            );
        }
        if !names.insert(p.name.trim().to_uppercase()) {
            return Err(format!("The entity type {} already exists.", p.name));
        }
        compile_pattern(p)?;
    }
    Ok(())
}
fn compile_pattern(p: &Pattern) -> Result<Regex, String> {
    if p.flags.len() > 4
        || p.pattern.is_empty()
        || p.pattern.len() > 4096
        || p.flags.chars().any(|c| !"gims".contains(c))
    {
        return Err("Use a pattern of 1–4096 bytes and flags g, i, m or s.".into());
    }
    let re = RegexBuilder::new(&p.pattern)
        .case_insensitive(p.flags.contains('i'))
        .multi_line(p.flags.contains('m'))
        .dot_matches_new_line(p.flags.contains('s'))
        .size_limit(2 * 1024 * 1024)
        .build()
        .map_err(|e| format!("Invalid pattern for {}: {e}", p.name))?;
    if re.captures_len() < 2 {
        return Err(
            "Put the entity name in the first capture group, for example @([A-Za-z]+).".into(),
        );
    }
    Ok(re)
}
#[derive(Clone, Debug)]
pub struct Scene {
    pub id: Id,
    pub number: String,
    pub heading: String,
    pub eighths: u32,
    pub omitted: bool,
}
#[derive(Clone, Debug)]
pub struct Entity {
    pub kind: String,
    pub name: String,
    pub scenes: Vec<usize>,
    pub eighths: u32,
    pub color: Color,
}
#[derive(Clone, Debug, Default)]
pub struct Map {
    pub scenes: Vec<Scene>,
    pub entities: Vec<Entity>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Pages,
    Name,
    First,
}
impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pages => "Page Length",
            Self::Name => "Alphabetical",
            Self::First => "First Appearance",
        }
    }
}
pub fn page_length(e: u32) -> String {
    match (e / 8, e % 8) {
        (whole, 0) => whole.to_string(),
        (0, f) => format!("{f}/8"),
        (whole, f) => format!("{whole} {f}/8"),
    }
}
pub fn location_name(heading: &str) -> String {
    let mut clean = String::new();
    let mut remainder = heading;
    while let Some(at) = remainder.find("[[") {
        clean.push_str(&remainder[..at]);
        let Some(end) = remainder[at + 2..].find("]]") else {
            remainder = "";
            break;
        };
        remainder = &remainder[at + 2 + end + 2..];
    }
    clean.push_str(remainder);
    let clean = clean.trim().trim_start_matches('.').to_uppercase();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = if clean.ends_with('#') {
        clean
            .rsplit_once(" #")
            .map_or(clean.as_str(), |(head, _)| head)
    } else {
        &clean
    };
    let clean = clean
        .split_once(' ')
        .filter(|(prefix, _)| {
            matches!(
                *prefix,
                "INT." | "EXT." | "INT./EXT." | "EXT./INT." | "I/E." | "INT" | "EXT"
            )
        })
        .map_or(clean, |(_, body)| body);
    clean
        .rsplit_once(" - ")
        .map_or(clean, |(location, _)| location)
        .trim()
        .to_owned()
}
fn entity_color(kind: &str, name: &str) -> Color {
    let hash = kind
        .bytes()
        .chain(name.bytes())
        .fold(2166136261_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        });
    let hue = (hash % 360) as f32 / 60.0;
    let c = 0.62;
    let x = c * (1.0 - (hue % 2.0 - 1.0).abs());
    let (r, g, b) = match hue as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color(
        ((r + 0.18) * 255.0) as u8,
        ((g + 0.18) * 255.0) as u8,
        ((b + 0.18) * 255.0) as u8,
    )
}
pub fn analyze(doc: &Document, layout: &Layout, patterns: &[Pattern]) -> Result<Map, String> {
    validate_patterns(patterns)?;
    let source = doc.scenes();
    let mut map = Map {
        scenes: source
            .iter()
            .map(|s| Scene {
                id: s.id,
                number: s.number.clone(),
                heading: s.heading.clone(),
                eighths: 0,
                omitted: s.omitted,
            })
            .collect(),
        entities: Vec::new(),
    };
    let mut ownership = BTreeMap::new();
    for (i, s) in source.iter().enumerate() {
        for p in &doc.paragraphs[s.start..s.end] {
            ownership.insert(p.id, i);
        }
    }
    let mut starts = vec![f32::INFINITY; source.len()];
    let mut ends = vec![0.0_f32; source.len()];
    let usable = (doc.paper.size().1 - 144.0).max(1.0);
    for (page_index, page) in layout.pages.iter().enumerate() {
        for line in &page.lines {
            if line.generated {
                continue;
            }
            if let Some(&i) = ownership.get(&line.paragraph) {
                let start = page_index as f32 * usable + (line.y - 72.0).max(0.0);
                starts[i] = starts[i].min(start);
                ends[i] = ends[i].max(start + line.line_height);
            }
        }
    }
    for i in 0..source.len() {
        if starts[i].is_finite() && !source[i].omitted {
            let end = starts
                .get(i + 1)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(ends[i]);
            map.scenes[i].eighths = ((end.max(ends[i]) - starts[i]) / usable * 8.0)
                .ceil()
                .max(1.0) as u32;
        }
    }
    let talking: Vec<_> = source
        .iter()
        .filter(|s| !s.omitted)
        .flat_map(|s| &s.characters)
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mentions = RegexSetBuilder::new(talking.iter().map(|name| {
        // Boundary assertions keep Unicode names literal without expanding a large
        // negated Unicode class twice for every character in the screenplay.
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let left = if name.chars().next().is_some_and(word) {
            r"\b"
        } else {
            r"\B"
        };
        let right = if name.chars().last().is_some_and(word) {
            r"\b"
        } else {
            r"\B"
        };
        format!("{left}{}{right}", regex::escape(name))
    }))
    .case_insensitive(true)
    .size_limit(8 * 1024 * 1024)
    .build()
    .map_err(|e| format!("Cannot index character names: {e}"))?;
    let hashtags = Regex::new(r"(?:^|\s)#([A-Za-z0-9_]+)").map_err(|e| e.to_string())?;
    let customs: Vec<_> = patterns
        .iter()
        .map(compile_pattern)
        .collect::<Result<_, _>>()?;
    let mut found: BTreeMap<(String, String), BTreeSet<usize>> = BTreeMap::new();
    for (i, s) in source.iter().enumerate().filter(|(_, s)| !s.omitted) {
        let mut add = |kind: &str, name: &str| {
            let name = name.trim().to_uppercase();
            if !name.is_empty() {
                found.entry((kind.to_owned(), name)).or_default().insert(i);
            }
        };
        add("Locations", &location_name(&s.heading));
        for p in &doc.paragraphs[s.start..s.end] {
            if p.kind == Element::Character {
                add("Characters", &character_name(&p.text));
            }
            if p.kind == Element::Action {
                for n in mentions.matches(&p.text).iter() {
                    add("Characters", &talking[n]);
                }
                for cap in hashtags.captures_iter(&p.text) {
                    if let Some(name) = cap.get(1) {
                        let tail = &p.text[name.end()..];
                        // Fountain scene-number tokens, including #12.3#, are not hashtags.
                        let suffix = tail.trim_start_matches(|c: char| {
                            c.is_ascii_alphanumeric() || c == '_' || c == '.'
                        });
                        if !suffix.starts_with('#') {
                            add("Hashtags", name.as_str());
                        }
                    }
                }
            }
            for (pattern, re) in patterns.iter().zip(&customs) {
                for cap in re
                    .captures_iter(&p.text)
                    .take(if pattern.flags.contains('g') {
                        usize::MAX
                    } else {
                        1
                    })
                {
                    if let Some(name) = cap.get(1) {
                        add(pattern.name.trim(), name.as_str());
                    }
                }
            }
        }
    }
    map.entities = found
        .into_iter()
        .map(|((kind, name), scenes)| Entity {
            eighths: scenes.iter().map(|i| map.scenes[*i].eighths).sum(),
            scenes: scenes.into_iter().collect(),
            color: entity_color(&kind, &name),
            kind,
            name,
        })
        .collect();
    Ok(map)
}
impl Map {
    pub fn rows(&self, kind: Option<&str>, query: &str, sort: Sort) -> Vec<usize> {
        let query = query.trim().to_uppercase();
        let mut rows: Vec<_> = self
            .entities
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                (kind.is_none_or(|k| k == e.kind) && e.name.contains(&query)).then_some(i)
            })
            .collect();
        rows.sort_by(|a, b| {
            let a = &self.entities[*a];
            let b = &self.entities[*b];
            match sort {
                Sort::Pages => b.eighths.cmp(&a.eighths),
                Sort::Name => a.name.cmp(&b.name),
                Sort::First => a.scenes.first().cmp(&b.scenes.first()),
            }
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.kind.cmp(&b.kind))
        });
        rows
    }
    pub fn export(&self, rows: &[usize], format: &str) -> Result<Vec<u8>, String> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Row<'a> {
            r#type: &'a str,
            name: &'a str,
            page_length: String,
            eights: u32,
            first_appearance: &'a str,
            scenes: Vec<&'a str>,
        }
        let rows: Vec<_> = rows
            .iter()
            .filter_map(|i| self.entities.get(*i))
            .map(|e| Row {
                r#type: &e.kind,
                name: &e.name,
                page_length: page_length(e.eighths),
                eights: e.eighths,
                first_appearance: e
                    .scenes
                    .first()
                    .and_then(|i| self.scenes.get(*i))
                    .map_or("", |s| s.number.as_str()),
                scenes: e
                    .scenes
                    .iter()
                    .filter_map(|i| self.scenes.get(*i))
                    .map(|s| s.number.as_str())
                    .collect(),
            })
            .collect();
        if format == "json" {
            return serde_json::to_vec_pretty(&rows).map_err(|e| e.to_string());
        }
        if format != "csv" {
            return Err("Choose CSV or JSON.".into());
        }
        let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut csv = String::from("Type,Name,Page Length,Eights,First Appearance,Scenes\n");
        for r in rows {
            csv.push_str(
                &[
                    quote(r.r#type),
                    quote(r.name),
                    quote(&r.page_length),
                    quote(&r.eights.to_string()),
                    quote(r.first_appearance),
                    quote(&r.scenes.join("; ")),
                ]
                .join(","),
            );
            csv.push('\n');
        }
        Ok(csv.into_bytes())
    }
}
