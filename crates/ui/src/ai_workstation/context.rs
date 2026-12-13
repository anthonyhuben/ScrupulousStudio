use scrupulous_studio_doc::{Document, Element, Id, Paragraph};
use scrupulous_studio_engine::scene_draft::scene_range;
use std::hash::{DefaultHasher, Hash, Hasher};

pub fn scene_at_cursor(document: &Document, selected: Id) -> Option<Id> {
    let index = document.index(selected)?;
    document.paragraphs[..=index]
        .iter()
        .rev()
        .take_while(|p| p.kind != Element::Section)
        .find(|p| p.kind == Element::SceneHeading)
        .filter(|p| eligible_heading(p))
        .map(|p| p.id)
}

pub fn eligible_heading(paragraph: &Paragraph) -> bool {
    paragraph.kind == Element::SceneHeading
        && !paragraph.omitted
        && !paragraph.text.trim().is_empty()
}

pub struct SceneSnapshot {
    pub heading: String,
    pub fingerprint: u64,
    pub source: String,
    pub paragraphs: Vec<Paragraph>,
}

impl SceneSnapshot {
    pub fn capture(document: &Document, id: Id) -> Option<Self> {
        let range = scene_range(document, id)?;
        let paragraphs = &document.paragraphs[range];
        let heading = paragraphs.first().filter(|p| eligible_heading(p))?;
        let mut hasher = DefaultHasher::new();
        for p in paragraphs {
            (
                p.id,
                p.kind as u8,
                &p.text,
                &p.definition,
                p.omitted,
                p.dual,
            )
                .hash(&mut hasher);
        }
        let mut fragment = Document {
            paragraphs: paragraphs
                .iter()
                .skip(1)
                .filter(|p| p.kind.is_printed() && !p.omitted)
                .cloned()
                .collect(),
            element_definitions: document.element_definitions.clone(),
            writer_preferences: document.writer_preferences.clone(),
            ..Document::default()
        };
        for paragraph in &mut fragment.paragraphs {
            paragraph.scene_number = None;
            paragraph.style = document.paragraph_style(paragraph);
        }
        let source = scrupulous_switcher::fountain::write_fragment(&fragment);
        source.hash(&mut hasher);
        Some(Self {
            heading: heading.text.clone(),
            fingerprint: hasher.finish(),
            source,
            paragraphs: fragment.paragraphs,
        })
    }
}
