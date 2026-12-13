use super::model::{
    PdfDebugEvidenceLine, PdfDebugLine, PdfDebugLineDisposition, PdfDebugLineProvenance,
    PdfDebugLineStage, PdfDebugPageRecord,
};

pub(super) fn evidence_lines(lines: &[PdfDebugLine], kind: &str) -> Vec<PdfDebugEvidenceLine> {
    lines
        .iter()
        .map(|line| {
            let evidence = PdfDebugEvidenceLine {
                kind: kind.into(),
                text: line.text.clone(),
                x: line.x,
                y: line.y,
                confidence: None,
                xml_line_numbers: Vec::new(),
            };
            evidence
        })
        .collect()
}

pub(super) struct XmlTextLine {
    pub(super) physical_line: usize,
    pub(super) kind: String,
    pub(super) text: String,
    pub(super) normalized: String,
}

pub(super) fn xml_text_lines(xml: &str) -> Vec<XmlTextLine> {
    let mut in_body = false;
    let mut lines = Vec::new();
    for (line_index, line) in xml.lines().enumerate() {
        if line.contains("<body>") {
            in_body = true;
            continue;
        }
        if line.contains("</body>") {
            break;
        }
        if !in_body {
            continue;
        }
        let Some(open) = line.find('<') else {
            continue;
        };
        let Some(open_end) = line[open + 1..].find('>').map(|offset| open + 1 + offset) else {
            continue;
        };
        let Some(close) = line.rfind('<') else {
            continue;
        };
        if close <= open_end {
            continue;
        }
        let opening_tag = &line[open + 1..open_end];
        if opening_tag.starts_with('/')
            || opening_tag.starts_with('?')
            || opening_tag.starts_with('!')
        {
            continue;
        }
        let text = crate::html::decode_html_entities(&line[open_end + 1..close]);
        let normalized = normalized_text(&text);
        if normalized.is_empty() {
            continue;
        }
        lines.push(XmlTextLine {
            physical_line: line_index + 1,
            kind: opening_tag
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string(),
            text,
            normalized,
        });
    }
    lines
}

pub(super) fn normalized_text(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

pub(super) fn line_provenance(page: &PdfDebugPageRecord) -> Vec<PdfDebugLineProvenance> {
    let mut links = Vec::new();
    append_line_links(
        &mut links,
        &page.pdf_text_layer_lines,
        &page.extracted_lines,
        PdfDebugLineStage::PdfTextLayer,
        PdfDebugLineStage::Extracted,
    );
    append_line_links(
        &mut links,
        &page.ocr_recognized_lines,
        &page.extracted_lines,
        PdfDebugLineStage::OcrRecognized,
        PdfDebugLineStage::Extracted,
    );
    if let Some(layout) = &page.layout_ready_lines {
        append_line_links(
            &mut links,
            &page.extracted_lines,
            layout,
            PdfDebugLineStage::Extracted,
            PdfDebugLineStage::LayoutReady,
        );
        append_element_links(&mut links, layout, page);
    }
    links
}

fn append_line_links(
    links: &mut Vec<PdfDebugLineProvenance>,
    source: &[PdfDebugEvidenceLine],
    target: &[PdfDebugEvidenceLine],
    source_stage: PdfDebugLineStage,
    target_stage: PdfDebugLineStage,
) {
    for (source_index, line) in source.iter().enumerate() {
        let best_match = target
            .iter()
            .enumerate()
            .filter_map(|(target_index, candidate)| {
                let disposition = text_relationship(&line.text, &candidate.text)?;
                let distance = (line.y - candidate.y).abs();
                (distance <= 96.0).then_some((target_index, disposition, distance))
            })
            .min_by(|left, right| {
                relationship_rank(left.1)
                    .cmp(&relationship_rank(right.1))
                    .then_with(|| left.2.total_cmp(&right.2))
            });
        if let Some((target_index, disposition, _)) = best_match {
            links.push(PdfDebugLineProvenance {
                source_stage,
                source_line_index: source_index + 1,
                target_stage,
                target_line_indices: vec![target_index + 1],
                target_element_ids: Vec::new(),
                disposition,
                reason: None,
            });
        } else {
            links.push(PdfDebugLineProvenance {
                source_stage,
                source_line_index: source_index + 1,
                target_stage,
                target_line_indices: Vec::new(),
                target_element_ids: Vec::new(),
                disposition: PdfDebugLineDisposition::MissingAtNextStage,
                reason: Some(
                    match (source_stage, target_stage) {
                        (PdfDebugLineStage::PdfTextLayer, PdfDebugLineStage::Extracted) => {
                            "native_text_not_found_after_merge"
                        }
                        (PdfDebugLineStage::OcrRecognized, PdfDebugLineStage::Extracted) => {
                            "ocr_text_not_found_after_merge"
                        }
                        (PdfDebugLineStage::Extracted, PdfDebugLineStage::LayoutReady) => {
                            "text_not_found_after_page_cleanup"
                        }
                        _ => "text_not_found_in_next_snapshot",
                    }
                    .into(),
                ),
            });
        }
    }
}

fn append_element_links(
    links: &mut Vec<PdfDebugLineProvenance>,
    source: &[PdfDebugEvidenceLine],
    page: &PdfDebugPageRecord,
) {
    for (source_index, line) in source.iter().enumerate() {
        if matches!(
            page.body_page_status,
            Some(
                crate::pdf_import::PdfScreenplayPageStatus::BeforeBodyStart
                    | crate::pdf_import::PdfScreenplayPageStatus::FrontMatter
            )
        ) {
            links.push(PdfDebugLineProvenance {
                source_stage: PdfDebugLineStage::LayoutReady,
                source_line_index: source_index + 1,
                target_stage: PdfDebugLineStage::ScreenplayElements,
                target_line_indices: Vec::new(),
                target_element_ids: Vec::new(),
                disposition: PdfDebugLineDisposition::OutsideScreenplayBody,
                reason: Some(
                    match page.body_page_status {
                        Some(crate::pdf_import::PdfScreenplayPageStatus::BeforeBodyStart) => {
                            "page_before_body_start"
                        }
                        Some(crate::pdf_import::PdfScreenplayPageStatus::FrontMatter) => {
                            "front_matter_page"
                        }
                        _ => "outside_screenplay_body",
                    }
                    .into(),
                ),
            });
            continue;
        }
        let matches = page
            .imported_elements
            .iter()
            .filter_map(|element| {
                text_relationship(&line.text, &element.text)
                    .map(|disposition| (element.id, disposition))
            })
            .collect::<Vec<_>>();
        let exact_matches = matches
            .iter()
            .filter(|(_, disposition)| {
                matches!(
                    disposition,
                    PdfDebugLineDisposition::ExactTextMatch
                        | PdfDebugLineDisposition::NormalizedTextMatch
                )
            })
            .map(|(id, disposition)| (*id, *disposition))
            .collect::<Vec<_>>();
        let chosen = if exact_matches.is_empty() {
            matches
        } else {
            exact_matches
        };
        let mut element_ids = Vec::new();
        let mut disposition = PdfDebugLineDisposition::MissingAtNextStage;
        for (id, match_kind) in chosen {
            if !element_ids.contains(&id) {
                element_ids.push(id);
            }
            if relationship_rank(match_kind) < relationship_rank(disposition) {
                disposition = match_kind;
            }
        }
        if element_ids.is_empty() {
            disposition = PdfDebugLineDisposition::MissingAtNextStage;
        }
        links.push(PdfDebugLineProvenance {
            source_stage: PdfDebugLineStage::LayoutReady,
            source_line_index: source_index + 1,
            target_stage: PdfDebugLineStage::ScreenplayElements,
            target_line_indices: Vec::new(),
            target_element_ids: element_ids,
            disposition,
            reason: (disposition == PdfDebugLineDisposition::MissingAtNextStage)
                .then(|| "no_matching_screenplay_element_on_body_page".into()),
        });
    }
}

fn text_relationship(source: &str, target: &str) -> Option<PdfDebugLineDisposition> {
    let source = source.trim();
    let target = target.trim();
    if source == target {
        return Some(PdfDebugLineDisposition::ExactTextMatch);
    }
    let source_normalized = normalized_text(source);
    let target_normalized = normalized_text(target);
    if source_normalized.is_empty() || target_normalized.is_empty() {
        return None;
    }
    if source_normalized == target_normalized {
        return Some(PdfDebugLineDisposition::NormalizedTextMatch);
    }
    let shorter = source_normalized.len().min(target_normalized.len());
    let longer = source_normalized.len().max(target_normalized.len());
    (shorter >= 5 && longer <= shorter.saturating_mul(8))
        .then_some(PdfDebugLineDisposition::MergedOrRewritten)
        .filter(|_| {
            source_normalized.contains(&target_normalized)
                || target_normalized.contains(&source_normalized)
        })
}

fn relationship_rank(disposition: PdfDebugLineDisposition) -> u8 {
    match disposition {
        PdfDebugLineDisposition::ExactTextMatch => 0,
        PdfDebugLineDisposition::NormalizedTextMatch => 1,
        PdfDebugLineDisposition::MergedOrRewritten => 2,
        PdfDebugLineDisposition::MissingAtNextStage => 3,
        PdfDebugLineDisposition::OutsideScreenplayBody => 4,
    }
}
