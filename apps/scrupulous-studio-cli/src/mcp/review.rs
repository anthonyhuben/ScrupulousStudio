use super::{Library, Page, digest, revision};
use scrupulous_studio_doc::Document;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    screenplay_id: Option<String>,
    source_version: Option<String>,
    proposal: Value,
    page: Option<Page>,
}

pub(super) fn review(library: &Library, request: Review) -> Result<Value, String> {
    let page = request.page.unwrap_or_default().validate()?;
    let entry = library.select(request.screenplay_id.as_deref())?;
    let (original, version) = entry.snapshot()?;
    if request
        .source_version
        .as_ref()
        .is_some_and(|expected| expected != &version)
    {
        return Err("Source changed. Refresh screenplay_metadata before reviewing.".into());
    }
    let revised = revision::apply(&original, request.proposal)?;
    let mut result = changes(&original, &revised, page);
    result["screenplay_id"] = json!(entry.id);
    result["source_version"] = json!(version);
    result["summary"] = revision::summarize(&original, &revised);
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Diff {
    before: String,
    after: String,
    page: Option<Page>,
}

pub(super) fn diff(library: &Library, request: Diff) -> Result<Value, String> {
    let page = request.page.unwrap_or_default().validate()?;
    if request.before == request.after {
        return Err("Choose two different drafts.".into());
    }
    let (original, before_version) = library.select(Some(&request.before))?.snapshot()?;
    let (revised, after_version) = library.select(Some(&request.after))?.snapshot()?;
    let mut result = changes(&original, &revised, page);
    result["before"] = json!({"screenplay_id":request.before,"source_version":before_version});
    result["after"] = json!({"screenplay_id":request.after,"source_version":after_version});
    Ok(result)
}

fn changes(original: &Document, revised: &Document, page: Page) -> Value {
    let mut rows = Vec::new();
    let mut total = 0;
    // Serialize only requested records, even for whole-draft replacements.
    let mut record = |render: &dyn Fn() -> Value| {
        if total >= page.offset && rows.len() < page.limit {
            rows.push(render());
        }
        total += 1;
    };
    macro_rules! compare_records {
        ($kind:expr, $left:expr, $right:expr) => {{
            let mut prior:BTreeMap<_,_> = $left.collect();
            for (id, item) in $right {
                let old = prior.remove(&id);
                if old != Some(item) {
                    record(&|| json!({"kind":$kind,"id":id,"before":old,"after":item}));
                }
            }
            for (id,item) in prior {
                record(&|| json!({"kind":$kind,"id":id,"before":item,"after":null}));
            }
        }};
    }
    macro_rules! by_id {
        ($field:ident) => {
            compare_records!(
                stringify!($field),
                original.$field.iter().map(|p| (p.id, p)),
                revised.$field.iter().map(|p| (p.id, p))
            )
        };
    }
    by_id!(paragraphs);
    by_id!(notes);
    by_id!(beats);
    by_id!(tags);
    compare_records!(
        "production",
        original.production.iter(),
        revised.production.iter()
    );
    compare_records!(
        "scene_mappings",
        original.scene_mappings.iter(),
        revised.scene_mappings.iter()
    );
    compare_records!(
        "schedule",
        original.schedule.iter().enumerate(),
        revised.schedule.iter().enumerate()
    );
    compare_records!(
        "scene_order",
        original
            .paragraphs
            .iter()
            .filter(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
            .map(|p| &p.id)
            .enumerate(),
        revised
            .paragraphs
            .iter()
            .filter(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
            .map(|p| &p.id)
            .enumerate()
    );
    if original.story_embryo != revised.story_embryo {
        record(
            &|| json!({"kind":"story_embryo","before":original.story_embryo,"after":revised.story_embryo}),
        );
    }
    let mut result = json!({"changes":rows,"schema_version":1});
    page.report(&mut result, page.range(total), total);
    result
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Export {
    screenplay_id: Option<String>,
    source_version: String,
    format: String,
}

pub(super) fn export(library: &Library, request: Export) -> Result<Value, String> {
    use scrupulous_switcher::ExportFormat;
    let directory = library
        .revision_dir
        .as_deref()
        .ok_or("Saving is disabled.")?;
    let format = match request.format.as_str() {
        "fountain" => ExportFormat::Fountain,
        "scrupule" => ExportFormat::Scruple,
        "fdx" => ExportFormat::FinalDraft,
        "pdf" => ExportFormat::Pdf,
        "docx" => ExportFormat::Docx,
        "txt" => ExportFormat::UnformattedText,
        _ => return Err("Choose fountain, scrupule, fdx, pdf, docx or txt.".into()),
    };
    let entry = library.select(request.screenplay_id.as_deref())?;
    let (document, version) = entry.snapshot()?;
    if version != request.source_version {
        return Err("Source changed. Refresh screenplay_metadata before exporting.".into());
    }
    let bytes =
        scrupulous_switcher::encode_format(format, &document).map_err(|error| error.to_string())?;
    let hash = digest(&bytes);
    let filename = format!("{}-{}.{}", entry.id, &hash[..24], request.format);
    revision::save_copy(directory, &filename, &bytes)?;
    Ok(
        json!({"screenplay_id":entry.id,"source_version":version,"filename":filename,"bytes":bytes.len(),"sha256":hash}),
    )
}
