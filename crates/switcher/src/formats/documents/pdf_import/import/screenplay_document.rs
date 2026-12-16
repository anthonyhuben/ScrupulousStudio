use super::super::model::LineFragment;
use super::super::screenplay::normalize_imported_document;
use super::super::title_page::extract_info_metadata;
use super::front_matter::{
    find_body_start, remove_repeated_running_headers, treatment_cover_lines,
};
use super::paragraphs::{import_body_pages_with_trace, treatment};
use crate::Result;
use crate::pdf_import::progress::ImportProgress;
use scrupulous_studio_doc::Document;
use std::collections::BTreeMap;

pub(super) fn import_screenplay_document(
    bytes: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    mut pages_lines: Vec<Vec<LineFragment>>,
    progress: &mut ImportProgress<'_>,
) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();
    let treatment_opening = treatment::opening(&pages_lines);
    let start_page_idx = if let Some((page, cover_end)) = treatment_opening {
        if cover_end > 0 {
            let cover =
                treatment_cover_lines(&pages_lines[page][..cover_end], &pages_lines[page + 1..]);
            treatment::extract_cover(&cover, &mut doc);
            pages_lines[page].drain(..cover_end);
        }
        page
    } else {
        find_body_start(&pages_lines, &mut doc)
    };
    progress.screenplay_body_start(start_page_idx)?;
    extract_info_metadata(bytes, objects, &mut doc);
    remove_repeated_running_headers(&mut pages_lines, start_page_idx, &doc.title_page.title);
    import_body_pages_with_trace(
        &mut doc,
        &pages_lines,
        start_page_idx,
        treatment_opening.is_some(),
        Some(progress),
    )?;
    normalize_imported_document(&mut doc);
    let has_imported_scene_numbers = doc.paragraphs.iter().any(|paragraph| {
        paragraph.kind == scrupulous_studio_doc::Element::SceneHeading
            && paragraph.scene_number.is_some()
    });
    if has_imported_scene_numbers {
        // Scene numbers are printed content in a PDF. Keep the captured labels stable and
        // display them in the imported document instead of silently replacing or hiding them.
        doc.show_scene_numbers = true;
        doc.scene_numbers_locked = true;
        doc.scene_number_settings.keep_existing = true;
    }
    if doc.paragraphs.is_empty()
        || doc
            .paragraphs
            .iter()
            .all(|paragraph| paragraph.text.trim().is_empty())
    {
        return Err(crate::Error::Invalid(
            "PDF text was extracted, but no body paragraphs remained after title-page and front-matter handling.".into(),
        ));
    }
    doc.validate()?;
    Ok(doc)
}
