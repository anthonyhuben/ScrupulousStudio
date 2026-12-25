//! Font metrics for the novel's proportional type.
use scrupulous_studio_doc::{Document, NovelFont, TextStyle};
use std::sync::OnceLock;
use ttf_parser::{Face, Tag};

fn face(doc: &Document, style: TextStyle) -> Option<&'static Face<'static>> {
    // The weight axis uses 25-unit steps from 400 through 700.
    static FACES: OnceLock<Vec<OnceLock<Option<Face<'static>>>>> = OnceLock::new();
    let family = match doc.writer_preferences.novel_font {
        NovelFont::ScrupulousNovel => 0,
        NovelFont::ScrupulousNovelSans => 1,
        NovelFont::ScrupulousAcademic => 2,
    };
    let weight = doc.writer_preferences.novel_font_weights.weight(style.bold);
    let index = (((family * 2 + usize::from(style.italic)) * 2 + usize::from(style.bold)) * 13)
        + usize::from((weight - 400) / 25);
    let slot = &FACES.get_or_init(|| (0..3 * 2 * 2 * 13).map(|_| OnceLock::new()).collect())[index];
    slot.get_or_init(|| {
        use scrupulous_studio_fonts::*;
        let font = match (family, style.italic) {
            (0, false) => NOVEL_VARIABLE_UPRIGHT,
            (0, true) => NOVEL_VARIABLE_ITALIC,
            (1, false) => NOVEL_SANS_VARIABLE_UPRIGHT,
            (1, true) => NOVEL_SANS_VARIABLE_ITALIC,
            (_, false) => ACADEMIC_VARIABLE_UPRIGHT,
            (_, true) => ACADEMIC_VARIABLE_ITALIC,
        };
        let mut face = Face::parse(font.bytes, font.index).ok()?;
        let _ = face.set_variation(Tag::from_bytes(b"wght"), f32::from(weight));
        Some(face)
    })
    .as_ref()
}

/// Advance width in points for the selected novel face.
pub fn book_text_width(doc: &Document, text: &str, size: f32, style: TextStyle) -> f32 {
    let Some(face) = face(doc, style) else {
        return text.chars().count() as f32 * size * 0.6;
    };
    let units = text
        .chars()
        .map(|ch| {
            face.glyph_index(ch)
                .and_then(|glyph| face.glyph_hor_advance(glyph))
                .map_or(f32::from(face.units_per_em()) * 0.6, f32::from)
        })
        .sum::<f32>();
    units * size / f32::from(face.units_per_em())
}

use super::{Layout, Line, LineRun};
use scrupulous_studio_doc::TitleAlignment;
use std::collections::{HashMap, HashSet};

fn line_runs(line: &Line) -> Vec<LineRun> {
    if line.runs.is_empty() {
        vec![LineRun {
            text: line.text.clone(),
            style: None,
            revision: line.revision,
        }]
    } else {
        line.runs.clone()
    }
}

/// Apply running heads, optical alignment, small capitals, and word spacing after
/// revision styles have been resolved. Source text remains unchanged.
pub(super) fn finish_book_pages(doc: &Document, layout: &mut Layout) {
    let paragraphs: HashMap<_, _> = doc.paragraphs.iter().map(|p| (p.id, p)).collect();
    let mut last_lines = HashMap::new();
    let mut first_lines = HashMap::new();
    for (page_index, page) in layout.pages.iter().enumerate() {
        for (line_index, line) in page.lines.iter().enumerate().filter(|(_, l)| !l.generated) {
            first_lines
                .entry(line.paragraph)
                .or_insert((page_index, line_index));
            last_lines.insert(line.paragraph, (page_index, line_index));
        }
    }
    let mut opening_paragraphs = HashSet::new();
    let mut after_heading = false;
    for p in &doc.paragraphs {
        if !p.kind.is_printed() || p.omitted {
            continue;
        }
        match doc.element_name(p) {
            "Chapter Title" | "Chapter Subtitle" => after_heading = true,
            "First Paragraph" | "Body Text" if after_heading => {
                opening_paragraphs.insert(p.id);
                after_heading = false;
            }
            _ => after_heading = false,
        }
    }

    let mut chapter = String::new();
    for (page_index, page) in layout.pages.iter_mut().enumerate() {
        for (line_index, line) in page.lines.iter().enumerate() {
            if !line.generated
                && first_lines.get(&line.paragraph) == Some(&(page_index, line_index))
                && let Some(p) = paragraphs.get(&line.paragraph)
                && doc.element_name(p) == "Chapter Title"
            {
                let (label, _) = doc.chapter_heading_parts(&p.text);
                chapter = label.to_uppercase();
            }
        }
        page.chapter.clone_from(&chapter);
        let mut output = Vec::new();
        for (line_index, mut line) in std::mem::take(&mut page.lines).into_iter().enumerate() {
            let Some(p) = paragraphs.get(&line.paragraph).filter(|_| !line.generated) else {
                output.push(line);
                continue;
            };
            let format = doc.element_format_ref(p);
            let is_title = format.name == "Chapter Title";
            let (_, subtitle) = doc.chapter_heading_parts(&p.text);
            let subtitle_start = subtitle
                .and_then(|s| p.text.rfind(s))
                .map(|byte| p.text[..byte].chars().count());
            let is_title_label =
                is_title && subtitle_start.is_none_or(|start| line.source_start < start);
            let small_caps = opening_paragraphs.contains(&p.id)
                && first_lines.get(&p.id) == Some(&(page_index, line_index));
            let justify = format.alignment == TitleAlignment::Justify
                && last_lines.get(&p.id) != Some(&(page_index, line_index));
            if !small_caps && !justify {
                if is_title_label {
                    line.text = line.text.to_uppercase();
                    for run in &mut line.runs {
                        run.text = run.text.to_uppercase();
                    }
                }
                let width: f32 = line_runs(&line)
                    .iter()
                    .map(|run| {
                        book_text_width(
                            doc,
                            &run.text,
                            line.font_size,
                            run.style.unwrap_or(line.style),
                        )
                    })
                    .sum();
                match format.alignment {
                    TitleAlignment::Center => {
                        line.x = (format.left + format.right) * 36.0 - width / 2.0;
                    }
                    TitleAlignment::Right => line.x = format.right * 72.0 - width,
                    _ => {}
                }
                output.push(line);
                continue;
            }

            // Keep each segment's style and revision while positioning spaces.
            let mut segments: Vec<(
                String,
                TextStyle,
                Option<scrupulous_studio_doc::Id>,
                f32,
                bool,
                usize,
            )> = Vec::new();
            let mut offset = 0;
            for run in line_runs(&line) {
                let style = run.style.unwrap_or(line.style);
                for ch in run.text.chars() {
                    let reduced = small_caps && ch.is_lowercase();
                    let space = ch.is_whitespace();
                    let size = if reduced {
                        line.font_size * 0.8
                    } else {
                        line.font_size
                    };
                    let text = if reduced {
                        ch.to_uppercase().collect::<String>()
                    } else {
                        ch.to_string()
                    };
                    if let Some(last) = segments.last_mut().filter(|last| {
                        last.1 == style
                            && last.2 == run.revision
                            && last.3 == size
                            && last.4 == space
                    }) {
                        last.0.push_str(&text);
                    } else {
                        segments.push((text, style, run.revision, size, space, offset));
                    }
                    offset += 1;
                }
            }
            let natural: f32 = segments
                .iter()
                .map(|(text, style, _, size, _, _)| book_text_width(doc, text, *size, *style))
                .sum();
            let spaces = segments.iter().filter(|segment| segment.4).count();
            let extra = if justify && spaces > 0 {
                ((format.right * 72.0 - line.x - natural) / spaces as f32).max(0.0)
            } else {
                0.0
            };
            let mut x = line.x;
            for (text, style, revision, size, space, offset) in segments {
                let width = book_text_width(doc, &text, size, style);
                let mut part = line.clone();
                part.x = x;
                part.y += (line.font_size - size) * (10.0 / 12.0);
                part.font_size = size;
                part.width = width;
                part.style = style;
                part.source_start = (line.source_start + offset).min(line.source_end);
                part.source_end = (part.source_start + text.chars().count()).min(line.source_end);
                part.text = text.clone();
                part.runs = vec![LineRun {
                    text,
                    style: Some(style),
                    revision,
                }];
                output.push(part);
                x += width + if space { extra } else { 0.0 };
            }
        }
        page.lines = output;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::{Element, Paper, Paragraph};

    fn paragraph(id: u64, name: &str, text: &str) -> Paragraph {
        let mut paragraph = Paragraph::new(id, Element::Action, text);
        paragraph.definition = Some(name.into());
        paragraph
    }

    #[test]
    fn chapter_openings_and_running_heads_follow_the_book() {
        let mut doc = Document::new_novel();
        doc.paragraphs = vec![
            paragraph(1, "Chapter Title", "Chapter I. Down the Rabbit-Hole"),
            paragraph(
                2,
                "First Paragraph",
                &"The opening words fill a line. ".repeat(20),
            ),
            paragraph(
                3,
                "Body Text",
                &"A paragraph continues across the page. ".repeat(180),
            ),
            paragraph(4, "Chapter Title", "Chapter II. The Pool"),
            paragraph(5, "First Paragraph", "A new opening."),
        ];
        let layout = super::super::paginate(&doc);
        assert!(layout.pages.len() > 2);
        assert_eq!(doc.paper, Paper::Letter);
        assert_eq!(
            (layout.pages[0].width, layout.pages[0].height),
            (612.0, 792.0)
        );
        let first = &layout.pages[0];
        assert_eq!(first.chapter, "CHAPTER I");
        assert!(first.lines.iter().any(|line| line.text == "CHAPTER I"));
        assert!(
            first
                .lines
                .iter()
                .any(|line| line.text == "Down the Rabbit-Hole")
        );
        assert!(
            first
                .lines
                .iter()
                .find(|line| line.paragraph == 1)
                .unwrap()
                .y
                > 190.0
        );
        assert!(
            layout
                .pages
                .iter()
                .skip(1)
                .any(|page| page.chapter == "CHAPTER I")
        );
        assert_eq!(layout.pages.last().unwrap().chapter, "CHAPTER II");
        assert_eq!(doc.paragraphs[0].text, "Chapter I. Down the Rabbit-Hole");
    }

    #[test]
    fn prose_is_indented_and_justified_with_small_cap_opening() {
        let mut doc = Document::new_novel();
        doc.paragraphs = vec![
            paragraph(1, "Chapter Title", "Chapter I"),
            paragraph(
                2,
                "First Paragraph",
                &"Alice was beginning to get tired of sitting by her sister. ".repeat(4),
            ),
            paragraph(
                3,
                "Body Text",
                &"The next paragraph begins with an indent. ".repeat(4),
            ),
        ];
        let layout = super::super::paginate(&doc);
        let lines = &layout.pages[0].lines;
        let opening: Vec<_> = lines.iter().filter(|line| line.paragraph == 2).collect();
        assert!(
            opening
                .iter()
                .any(|line| line.font_size < 12.0 && line.text == "LICE")
        );
        assert_eq!(opening[0].x, 108.0);
        let body = lines.iter().find(|line| line.paragraph == 3).unwrap();
        assert_eq!(body.x, 126.0);
        let first_y = body.y;
        let right = lines
            .iter()
            .filter(|line| line.paragraph == 3 && line.y == first_y)
            .map(|line| line.x + line.width)
            .fold(0.0_f32, f32::max);
        assert!((right - 504.0).abs() < 0.1);
    }

    #[test]
    fn proportional_widths_differ_for_narrow_and_wide_letters() {
        let doc = Document::new_novel();
        assert!(
            book_text_width(&doc, "WWW", 12.0, TextStyle::default())
                > book_text_width(&doc, "iii", 12.0, TextStyle::default())
        );
    }
}
