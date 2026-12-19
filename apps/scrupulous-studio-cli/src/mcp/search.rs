use scrupulous_studio_doc::{Document, Paragraph, Scene};
use serde_json::{Value, json};

use super::{
    Page,
    library::{Entry, Library},
};
use crate::screenplay_scene_by_id;

const MAX_QUERY_CHARS: usize = 256;
const MAX_TERMS: usize = 12;

pub(super) fn search(
    library: &Library,
    screenplay_id: Option<&str>,
    query: &str,
    page: Page,
    citations: bool,
) -> Result<Value, String> {
    let query = query.trim().to_lowercase();
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(format!(
            "Search queries can contain up to {MAX_QUERY_CHARS} characters."
        ));
    }
    let terms: Vec<_> = query
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() || terms.len() > MAX_TERMS {
        return Err(format!("Provide between 1 and {MAX_TERMS} search terms."));
    }

    let entries = match screenplay_id {
        Some(id) => vec![library.select(Some(id))?],
        None => library.all_entries(),
    };
    let mut hits = Vec::new();
    let mut unavailable = Vec::new();
    let mut read_any = false;
    for entry in entries
        .iter()
        .filter(|entry| !citations || entry.source_url.is_some())
    {
        let (document, source_version) = match entry.snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) if screenplay_id.is_some() => return Err(error),
            Err(_) => {
                unavailable.push(&entry.id);
                continue;
            }
        };
        read_any = true;
        let draft_title = entry.title(&document);
        for scene in document.scenes() {
            let paragraphs = &document.paragraphs[scene.start..scene.end];
            if let Some((rank, snippet)) = match_scene(&scene, paragraphs, &query, &terms) {
                hits.push(Hit {
                    rank,
                    id: format!("{}:{}", entry.id, scene.id),
                    entry,
                    source_version: source_version.clone(),
                    title: scene_title(draft_title, &scene),
                    heading: clip(&scene.heading, 160),
                    number: clip(&scene.number, 32),
                    scene_id: scene.id,
                    omitted: scene.omitted,
                    snippet,
                });
            }
        }
    }
    if !read_any && !unavailable.is_empty() {
        return Err(
            "The configured screenplays are unavailable. Check screenplay_list for their status."
                .into(),
        );
    }
    // Preserve library and screenplay order among results with equal relevance.
    hits.sort_by_key(|hit| std::cmp::Reverse(hit.rank));
    let range = page.range(hits.len());
    let results: Vec<_> = hits[range.clone()]
        .iter()
        .map(|hit| hit.json(citations))
        .collect();
    if citations {
        return Ok(json!({"results": results}));
    }
    Ok(json!({
        "results": results,
        "total_matches": hits.len(),
        "next_offset": (range.end < hits.len()).then_some(range.end),
        "unavailable_screenplays": unavailable,
    }))
}

struct Hit<'a> {
    rank: u8,
    id: String,
    entry: &'a Entry,
    source_version: String,
    title: String,
    heading: String,
    number: String,
    scene_id: u64,
    omitted: bool,
    snippet: String,
}

impl Hit<'_> {
    fn json(&self, citations: bool) -> Value {
        if citations {
            return json!({"id": self.id, "title": self.title, "url": self.entry.source_url});
        }
        json!({
            "id": self.id,
            "title": self.title,
            "screenplay_id": self.entry.id,
            "source_version": self.source_version,
            "scene_id": self.scene_id,
            "number": self.number,
            "heading": self.heading,
            "snippet": self.snippet,
            "omitted": self.omitted,
            "url": self.entry.source_url,
        })
    }
}

fn match_scene(
    scene: &Scene,
    paragraphs: &[Paragraph],
    query: &str,
    terms: &[&str],
) -> Option<(u8, String)> {
    let heading = scene.heading.to_lowercase();
    let mut matched = [false; MAX_TERMS];
    let mut best = None;
    let chunks = [scene.synopsis.as_str(), scene.heading.as_str()]
        .into_iter()
        .chain(paragraphs.iter().map(|paragraph| paragraph.text.as_str()));
    for chunk in chunks {
        let lower = chunk.to_lowercase();
        if best.as_ref().is_some_and(|(phrase, _)| *phrase)
            && matched[..terms.len()].iter().all(|v| *v)
        {
            break;
        }
        let phrase_at = lower.find(query);
        let mut first_match = None;
        for (index, term) in terms.iter().enumerate() {
            if let Some(at) = lower.find(term) {
                matched[index] = true;
                first_match = Some(first_match.map_or(at, |prior: usize| prior.min(at)));
            }
        }
        if let Some(at) = phrase_at.or(first_match) {
            let is_phrase = phrase_at.is_some();
            if best.is_none() || (is_phrase && best.as_ref().is_some_and(|(prior, _)| !prior)) {
                let start = lower[..at].chars().count().saturating_sub(40);
                let excerpt = clip(
                    &chunk.chars().skip(start).take(241).collect::<String>(),
                    240,
                );
                best = Some((
                    is_phrase,
                    if start == 0 {
                        excerpt
                    } else {
                        format!("…{excerpt}")
                    },
                ));
            }
        }
    }
    if !matched[..terms.len()].iter().all(|value| *value) {
        return None;
    }
    best.map(|(phrase, snippet)| {
        let rank = if heading.contains(query) {
            3
        } else if phrase {
            2
        } else {
            1
        };
        (rank, snippet)
    })
}

pub(super) fn fetch(library: &Library, id: &str) -> Result<Value, String> {
    let Some((screenplay_id, scene_id)) = id.split_once(':') else {
        return Err("Provide the exact id returned by search.".into());
    };
    let scene_id = scene_id
        .parse::<u64>()
        .map_err(|_| "Provide the exact id returned by search.")?;
    if id != format!("{screenplay_id}:{scene_id}") {
        return Err("Provide the exact id returned by search.".into());
    }
    let entry = library.select(Some(screenplay_id))?;
    let url = entry
        .source_url
        .as_deref()
        .ok_or("The matching screenplay has no configured source URL.")?;
    let document = entry.load()?;
    let scene = screenplay_scene_by_id(&document, scene_id)?;
    let title = scene_title(entry.title(&document), &scene);
    let mut fragment: Document = document;
    fragment.paragraphs = fragment.paragraphs[scene.start..scene.end].to_vec();
    fragment.include_title_page = false;
    let text = scrupulous_switcher::fountain::write_fragment(&fragment);
    Ok(json!({"id": id, "title": title, "text": text, "url": url}))
}

fn scene_title(draft_title: &str, scene: &Scene) -> String {
    format!("{} — {}", clip(draft_title, 120), clip(&scene.heading, 160))
}

pub(super) fn clip(value: &str, max_chars: usize) -> String {
    match value.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value.to_owned(),
    }
}
