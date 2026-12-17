use super::content_stream::parse_content_stream_with_transform;
use super::fonts::{
    build_font_info_map, build_font_object_info_map, build_page_font_info_map, parse_cmaps,
};
use super::pdf_structure::{
    collect_pages, extract_contents_ids, extract_media_box_height, extract_page_content_streams,
    extract_page_media_box_dimensions, extract_page_view_box, extract_stream_filter_names,
    index_objects, page_form_text_streams, page_has_image_xobjects, pdf_payload,
};
use std::collections::{BTreeMap, BTreeSet};

/// Summary of the PDF text signals available to the importer. These counts help distinguish
/// image-heavy PDFs from PDFs whose text exists but is not decoded by the current importer.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PdfExtractionDiagnostics {
    pub encryption: Option<String>,
    pub creator: Option<String>,
    pub creator_tool: Option<String>,
    pub producer: Option<String>,
    pub detected_application: Option<String>,
    /// Preferred page extraction order inferred from PDF metadata and embedded font names.
    pub recommended_method_order: Vec<String>,
    pub source_detection_evidence: Vec<String>,
    pub pages_with_content_streams: usize,
    pub pages_with_text_operators: usize,
    pub pages_with_decoded_text: usize,
    /// Pages with decoded text that matches strong signs of a broken ToUnicode/OCR layer.
    pub pages_with_suspicious_text_layers: usize,
    /// One-based source positions for pages requiring closer inspection.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub suspicious_text_layer_pages: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages_without_decoded_text: Vec<usize>,
    pub declared_unicode_maps: usize,
    pub unreadable_unicode_maps: usize,
    pub pages_with_image_xobjects: usize,
    pub decoded_text_characters: usize,
    pub non_whitespace_characters: usize,
    pub alphanumeric_characters: usize,
    pub replacement_characters: usize,
    pub content_stream_filters: BTreeMap<String, usize>,
}

impl PdfExtractionDiagnostics {
    pub fn status(&self, page_count: Option<usize>) -> &'static str {
        if self.encryption.is_some() {
            "encrypted_pdf_unsupported"
        } else if page_count.is_none() {
            "page_tree_unavailable"
        } else if self.pages_with_text_operators == 0 {
            if self.pages_with_image_xobjects > 0 {
                "no_text_operators_image_content_present"
            } else if self.pages_with_content_streams > 0 {
                "content_streams_without_recognized_text_operators"
            } else {
                "no_text_content_streams"
            }
        } else if self.pages_with_decoded_text == 0 {
            "text_operators_without_decodable_text"
        } else if self.pages_with_decoded_text < self.pages_with_text_operators {
            "partial_text_extraction"
        } else if self.pages_with_suspicious_text_layers > 0 {
            "suspect_text_layer"
        } else {
            "text_extracted"
        }
    }
}

/// Inspects PDF text and image signals without attempting to classify screenplay paragraphs.
pub fn extraction_diagnostics(bytes: &[u8]) -> Option<(Option<usize>, PdfExtractionDiagnostics)> {
    let bytes = pdf_payload(bytes)?;

    if let Some(encryption) = super::pdf_structure::unsupported_encryption(bytes) {
        return Some((
            None,
            PdfExtractionDiagnostics {
                encryption: Some(encryption.to_owned()),
                ..PdfExtractionDiagnostics::default()
            },
        ));
    }

    let objects = index_objects(bytes);
    let source = super::source::detect_pdf_source_profile(bytes, &objects);
    let page_ids = collect_pages(&objects);
    let page_count = (!page_ids.is_empty()).then_some(page_ids.len());
    let cmaps = parse_cmaps(&objects);
    let fallback_fonts = build_font_info_map(&objects);
    let font_info_by_id = build_font_object_info_map(&objects);
    let unicode_maps: BTreeSet<_> = font_info_by_id
        .values()
        .filter_map(|font| font.cmap_id)
        .collect();
    let mut diagnostics = PdfExtractionDiagnostics {
        creator: source.creator.clone(),
        creator_tool: source.creator_tool.clone(),
        producer: source.producer.clone(),
        detected_application: source.detected_application.clone(),
        recommended_method_order: source.method_order.clone(),
        source_detection_evidence: source.evidence.clone(),
        declared_unicode_maps: unicode_maps.len(),
        unreadable_unicode_maps: unicode_maps
            .iter()
            .filter(|id| !cmaps.contains_key(id))
            .count(),
        ..PdfExtractionDiagnostics::default()
    };

    for (index, page_id) in page_ids.into_iter().enumerate() {
        let Some(page_body) = objects.get(&page_id) else {
            diagnostics.pages_without_decoded_text.push(index + 1);
            continue;
        };
        let fonts =
            build_page_font_info_map(page_body, &objects, &font_info_by_id, &fallback_fonts);
        let content_ids = extract_contents_ids(page_body, &objects);
        if !content_ids.is_empty() {
            diagnostics.pages_with_content_streams += 1;
        }
        for content_id in &content_ids {
            if let Some(content_body) = objects.get(content_id) {
                for filter in extract_stream_filter_names(content_body) {
                    *diagnostics
                        .content_stream_filters
                        .entry(filter)
                        .or_insert(0) += 1;
                }
            }
        }
        if page_has_image_xobjects(page_body, &objects) {
            diagnostics.pages_with_image_xobjects += 1;
        }

        let streams = extract_page_content_streams(page_body, &objects);
        let media_dimensions =
            extract_page_media_box_dimensions(page_body, &objects).unwrap_or((612.0, 792.0));
        let page_box = extract_page_view_box(page_body, &objects).unwrap_or([
            0.0,
            0.0,
            media_dimensions.0,
            media_dimensions.1,
        ]);
        let page_height = page_box[3] - page_box[1];
        let page_transform = [1.0, 0.0, 0.0, 1.0, -page_box[0], -page_box[1]];
        let form_streams: Vec<_> = streams
            .iter()
            .flat_map(|stream| {
                page_form_text_streams(
                    stream,
                    page_body,
                    &objects,
                    &fonts,
                    &font_info_by_id,
                    page_transform,
                )
            })
            .collect();
        let page_height = if page_height.is_finite() && page_height > 0.0 {
            page_height
        } else {
            extract_media_box_height(page_body).unwrap_or(792.0)
        };
        if streams.iter().any(|stream| {
            super::pdf_structure::find_subsequence(stream, b"BT").is_some()
                && super::pdf_structure::find_subsequence(stream, b"ET").is_some()
        }) || !form_streams.is_empty()
        {
            diagnostics.pages_with_text_operators += 1;
        }
        let mut tokens: Vec<_> = streams
            .iter()
            .flat_map(|stream| {
                parse_content_stream_with_transform(
                    stream,
                    &fonts,
                    &cmaps,
                    page_height,
                    page_transform,
                )
            })
            .collect();
        for form in form_streams {
            tokens.extend(super::content_stream::parse_content_stream_with_transform(
                &form.content,
                &form.fonts,
                &cmaps,
                page_height,
                form.matrix,
            ));
        }
        // Measure decoding before screenplay layout removes headers and continuations.
        // A header-only production page still has successfully decoded text.
        if !tokens.is_empty() {
            diagnostics.pages_with_decoded_text += 1;
            let mut page_text = String::new();
            for token in tokens {
                diagnostics.decoded_text_characters += token.text.chars().count();
                page_text.push_str(&token.text);
                page_text.push('\n');
                for ch in token.text.chars() {
                    if !ch.is_whitespace() {
                        diagnostics.non_whitespace_characters += 1;
                    }
                    if ch.is_alphanumeric() {
                        diagnostics.alphanumeric_characters += 1;
                    }
                    if ch == '\u{fffd}' {
                        diagnostics.replacement_characters += 1;
                    }
                }
            }
            if super::text_quality::assess_text(&page_text).is_suspicious() {
                diagnostics.pages_with_suspicious_text_layers += 1;
                diagnostics.suspicious_text_layer_pages.push(index + 1);
            }
        } else {
            diagnostics.pages_without_decoded_text.push(index + 1);
        }
    }

    Some((page_count, diagnostics))
}

/// Returns the number of pages found in a PDF page tree, when available.
pub fn page_count(bytes: &[u8]) -> Option<usize> {
    let bytes = pdf_payload(bytes)?;
    let count = collect_pages(&index_objects(bytes)).len();
    (count > 0).then_some(count)
}
