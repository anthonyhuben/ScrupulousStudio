//! Source-aware checks for content that the screenplay adapters do not import.
use crate::{ImportFormat, decode_text, zip};
use std::path::Path;

/// A human-readable format label based on file signatures and archive contents where possible.
pub fn detected_format_name(path: &Path, bytes: &[u8]) -> String {
    // This label is inferred separately from the actual import. In ambiguous cases the
    // decoder can choose a different adapter. Returning the chosen adapter from import would
    // let this label and the conversion-limit checks use the same detection decision.
    match crate::extension(path).as_str() {
        "scrupulous" => return "Scrupulous document (.scrupulous)".into(),
        "scrupulous-deck" => return "Scrupulous pitch deck (.scrupulous-deck)".into(),
        "scrupulous-board" => return "Scrupulous storyboard (.scrupulous-board)".into(),
        "scrupulous-subs" => return "Scrupulous subtitle track (.scrupulous-subs)".into(),
        "scrupulous-project" => {
            return "Scrupulous project workspace (.scrupulous-project)".into();
        }
        "scrupule" => return "Scruple Modern Screenplay (.scrupule)".into(),
        _ => {}
    }
    if crate::extension(path) == "wdz" {
        return "WriterDuet (.wdz)".into();
    }
    if matches!(crate::extension(path).as_str(), "dita" | "ditamap") {
        return "DITA topic or map".into();
    }
    if bytes.starts_with(b"%PDF-") {
        return "Screenplay PDF (.pdf)".into();
    }
    if bytes.starts_with(b"{\\rtf") || bytes.starts_with(b"\xef\xbb\xbf{\\rtf") {
        return "Rich Text Format (.rtf)".into();
    }
    if bytes.starts_with(b"PK\x03\x04")
        && zip::unpack_selected(
            bytes,
            crate::MAX_FILE_BYTES,
            crate::MAX_FILE_BYTES,
            |entry| entry == "mimetype",
        )
        .ok()
        .is_some_and(|entries| {
            zip::find_entry(&entries, "mimetype")
                .is_some_and(|mime| decode_text(mime).trim() == "application/epub+zip")
        })
    {
        return "EPUB Ebook (.epub)".into();
    }
    if bytes.starts_with(b"PK\x03\x04")
        && let Ok(paths) = zip::list_entry_paths(bytes)
    {
        if crate::highland::is_bundle(&paths) {
            return "Highland (.highland)".into();
        }
        let paths: Vec<String> = paths.iter().map(|path| path.to_ascii_lowercase()).collect();
        let has = |needle: &str| paths.iter().any(|entry| entry.contains(needle));
        if has("word/document.xml") {
            return "Microsoft Word (.docx)".into();
        }
        if paths.iter().any(|path| path == "mimetype")
            && zip::unpack_selected(bytes, 4096, 4096, |path| {
                path.eq_ignore_ascii_case("mimetype")
            })
            .ok()
            .is_some_and(|entries| {
                zip::find_entry(&entries, "mimetype").is_some_and(|mime| {
                    decode_text(mime).contains("application/vnd.oasis.opendocument.text")
                })
            })
        {
            return "OpenDocument Text (.odt)".into();
        }
        if has(".scrivx") || has("files/docs/") || has("files/data/") {
            return "Scrivener (.scriv)".into();
        }
        if has("document.xml") {
            return "Fade In Pro (.fadein)".into();
        }
        if has("script.json") && crate::writerduet::read(bytes).is_ok() {
            return "WriterDuet (.wdz)".into();
        }
        if has("script.json") || has(".sbx") {
            return "StudioBinder (.sbx)".into();
        }
        if has(".fountain") {
            return "Highland / Fountain archive".into();
        }
    }

    let text = decode_text(bytes);
    if crate::scruple::looks_like(&text) {
        return "Scruple Modern Screenplay (.scrupule)".into();
    }
    let trimmed = text.trim_start();
    if trimmed.starts_with("<") || trimmed.starts_with("<?xml") {
        if text.to_ascii_lowercase().contains("<fictionbook") {
            return "FictionBook 2 (.fb2)".into();
        }
        if crate::dita::looks_like_dita(&text) {
            return "DITA topic or map".into();
        }
        if text.contains("<FinalDraft") {
            return "Final Draft (.fdx)".into();
        }
        if text.contains("<SCHEDULE") {
            return "Open Scheduling Format (.xml)".into();
        }
        if text.contains("<screenplay") {
            return "Open Screenplay Format (.xml)".into();
        }
        if text.contains("<document") && text.contains("<paragraphs") {
            return "Open Screenplay Format / Fade In XML".into();
        }
        if text.to_ascii_lowercase().contains("<html")
            || text.to_ascii_lowercase().contains("<!doctype html")
        {
            return "HTML".into();
        }
    }
    if trimmed.starts_with("#Version ") {
        return "Trelby (.trelby)".into();
    }
    if crate::extension(path) == "txt" {
        if text.contains("\t\t\t") {
            return "Avid Script-Based Editing (.txt)".into();
        }
        if crate::fountain::looks_like_fountain(&text) {
            return "Fountain syntax (.txt)".into();
        }
        if crate::text::looks_formatted(&text) {
            return "Formatted Screenplay Text (.txt)".into();
        }
        return "Plain Text (.txt)".into();
    }

    match crate::extension(path).as_str() {
        "epub" => "EPUB Ebook (.epub)".into(),
        "fb2" => "FictionBook 2 (.fb2)".into(),
        "scrupulous" | "json" => "Scrupulous document (.scrupulous)".into(),
        "fdx" | "fdr" => "Final Draft (.fdx / .fdr)".into(),
        "fadein" => "Fade In Pro (.fadein)".into(),
        "fountain" => "Fountain (.fountain)".into(),
        "md" | "markdown" => "Markdown".into(),
        "adoc" | "asciidoc" => "AsciiDoc (.adoc)".into(),
        "org" => "Org-mode (.org)".into(),
        "rst" => "reStructuredText (.rst)".into(),
        "tex" => "LaTeX (.tex)".into(),
        "pdf" => "PDF".into(),
        "docx" => "Microsoft Word (.docx)".into(),
        "abw" => "AbiWord (.abw)".into(),
        "odt" => "OpenDocument Text (.odt)".into(),
        "rtf" => "Rich Text Format (.rtf)".into(),
        "html" | "htm" | "xhtml" | "shtml" | "mhtml" | "mht" => "HTML".into(),
        "scriv" => "Scrivener (.scriv)".into(),
        "sbx" => "StudioBinder (.sbx)".into(),
        "astx" => "Adobe Story (.astx)".into(),
        "celtx" | "cxscript" => "Celtx (.celtx)".into(),
        "highland" => "Highland (.highland)".into(),
        "wdz" => "WriterDuet (.wdz)".into(),
        "trelby" => "Trelby (.trelby)".into(),
        "txt" => "Text (.txt)".into(),
        "xml" => "XML (.xml)".into(),
        _ => "Unrecognized supported text or screenplay format".into(),
    }
}

/// Lists source features the selected importer is known to omit or flatten.
/// An empty list means no currently audited limits were found, not guaranteed lossless import.
pub fn conversion_limits(format: ImportFormat, path: &Path, bytes: &[u8]) -> Vec<String> {
    conversion_limits_with_pdf_diagnostics(format, path, bytes, None)
}

/// Lists conversion limits while reusing an existing PDF extraction analysis when available.
/// This avoids reparsing the same PDF in report-producing tools that also include structured
/// extraction diagnostics.
pub fn conversion_limits_with_pdf_diagnostics(
    format: ImportFormat,
    path: &Path,
    bytes: &[u8],
    pdf_diagnostics: Option<(Option<usize>, &crate::pdf_import::PdfExtractionDiagnostics)>,
) -> Vec<String> {
    let format = if format == ImportFormat::AnySupported {
        detected_import_format(path, bytes).unwrap_or(format)
    } else {
        format
    };
    match format {
        ImportFormat::FinalDraft => {
            // The document-only decoder drops the FDX issue list. Re-read the source here
            // to surface warnings. Carrying the issues through import would avoid this parse
            // and let callers retain the original paragraph locations and issue codes.
            crate::fdx::read_bytes(bytes)
                .map(|result| {
                    result
                        .issues
                        .into_iter()
                        .filter(|issue| issue.class != "info")
                        .map(|issue| issue.message)
                        .collect()
                })
                .unwrap_or_default()
        }
        ImportFormat::Pdf => pdf_limits(bytes, pdf_diagnostics),
        ImportFormat::Docx => docx_limits(bytes),
        ImportFormat::AbiWord => vec![
            "Embedded images, headers and footers, tables, footnotes, comments, and AbiWord-specific fields are not represented in the screenplay model; table paragraphs are flattened into the script.".into(),
            "Paragraph styles and page breaks are retained, while mixed inline formatting is flattened to paragraph-level styling.".into(),
        ],
        ImportFormat::OpenDocumentText => odt_limits(bytes),
        ImportFormat::Html => html_limits(bytes),
        ImportFormat::Dita => vec![
            "DITA maps are imported as topic-reference outlines; linked topic files and assets are not bundled or resolved. Specialized markup and tables are flattened to readable paragraph text, and mixed inline styles become paragraph-level styles.".into(),
        ],
        ImportFormat::Markdown => markdown_limits(bytes),
        ImportFormat::AsciiDoc => vec![
            "AsciiDoc attributes, macros, includes, tables, and extensions are not executed. Scrupulous imports recognized headings, paragraph roles, title metadata, page breaks, and paragraph-level emphasis; other block structures are flattened to text.".into(),
        ],
        ImportFormat::Org => vec![
            "Org Babel blocks, macros, links, includes, and export backends are not executed. Headings, TODO states, tags, title keywords, properties, basic lists, and paragraph-level emphasis are imported; tables and other block structures are flattened to text.".into(),
        ],
        ImportFormat::ReStructuredText => vec![
            "Sphinx-specific directives, substitutions, includes, and external references are not evaluated or resolved. Common headings, docinfo fields, lists, literal blocks, admonitions, and paragraph-level emphasis are imported; tables and complex inline markup are flattened to text.".into(),
        ],
        ImportFormat::Latex => vec![
            "LaTeX packages, custom macros, mathematical expressions, tables, figures, and included files are not executed. Scrupulous imports its screenplay macros, common sectioning commands, title-page text, basic environments, and paragraph-level emphasis; other commands may be omitted or flattened.".into(),
        ],
        ImportFormat::FormattedText => vec![
            "Screenplay elements are inferred from indentation and blank lines. Unusual columns or inconsistent indentation can change element classifications.".into(),
            "Plain-text screenplay imports do not retain inline styles, attached notes, exact line wrapping, or title-page field structure.".into(),
        ],
        ImportFormat::UnformattedText => vec![
            "Screenplay elements are inferred from paragraph boundaries, scene-heading prefixes, and character-cue capitalization; ambiguous lines can be classified as action or dialogue incorrectly.".into(),
            "Plain-text screenplay imports do not retain inline styles, exact line wrapping, or title-page field structure.".into(),
        ],
        ImportFormat::RichText => rtf_limits(bytes),
        ImportFormat::Scrivener => vec!["Scrivener project structure is flattened into one screenplay from its text documents; binder folders, project metadata, and attached assets are not represented as separate Scrupulous project items.".into()],
        ImportFormat::WriterDuet => vec![
            "WriterDuet's .wdz format is undocumented. Only the main script branch and title-page branch are read; collaboration history, alternate branches, comments, revision colors, dual-dialogue pairing, and production scene numbers are not retained.".into(),
            "Images are omitted. Unknown WriterDuet element types are imported as Action.".into(),
        ],
        ImportFormat::Fountain => crate::fountain::import_limits(&decode_text(bytes), false),
        ImportFormat::Scruple => vec![
            "Scruple preserves explicit screenplay element types, title-page text, scene numbers, synopses, omitted and dual-dialogue flags, paragraph styling, and styled text ranges. It does not carry revisions, attached notes, production data, scene planning, title-page layout or images, or document settings.".into(),
        ],
        ImportFormat::Highland => crate::highland::conversion_limits(bytes),
        _ => Vec::new(),
    }
}

fn pdf_limits(
    bytes: &[u8],
    pdf_diagnostics: Option<(Option<usize>, &crate::pdf_import::PdfExtractionDiagnostics)>,
) -> Vec<String> {
    let limits = vec![
        "PDF is a page-description format, not a screenplay structure. Scrupulous infers screenplay elements and reading order from positioned text; exact page layout, pagination, margins, columns, and visual design are not preserved.".into(),
        "Text-layer PDFs can retain bold, italic, and underline on individual words. Typeface, point size, color, kerning, strikethrough, and exact placement are outside the screenplay conversion.".into(),
        "Only text represented by supported PDF text-show operators and decodable font mappings can be imported. Text converted to vector outlines, hidden in unsupported streams, or exposed only through tagged structure, annotations, or form controls may be missing; unusual font encodings may produce incorrect characters or reading order.".into(),
        "Screenplay paragraph and dialogue structure is reconstructed heuristically from text coordinates. Two-column pages, overlapping text, unusual page rotations, and non-screenplay front matter can be misordered or classified incorrectly.".into(),
        "Recognized page headers, footers, continuation markers, and cast, location, set, or schedule pages can be filtered from the screenplay. Similar-looking content pages may be omitted if they match those patterns.".into(),
        "Scanned-page OCR supports directly placed JPEG, raw or Flate-, LZW-, or RunLength-compressed gray/RGB/CMYK or common ICCBased images and indexed gray/RGB/CMYK palettes, and CCITT Group 3 1D or Group 4 images when they cover an image-only or text-sparse page. Multiple rotated, skewed, or tiled images nested in Form XObjects are composed into a page image before local OCR, with contrast cleanup, scanner deskew, orientation recovery, dense-page detail passes, and word-level screenplay layout; inline images, unsupported palette base spaces, other image encodings, mixed Group 3 2D images, and PDF clipping or transparency masks may not be recognized.".into(),
        "PDF annotations, comments, bookmarks, links, attachments, interactive form data, vector artwork, and decorative images are not imported as screenplay content. Title and author can be recovered from the PDF Info dictionary or XMP metadata; creator and producer metadata are used to choose extraction hints and are reported in diagnostics.".into(),
        format!(
            "PDF input is capped at {} MiB ({} bytes).",
            crate::MAX_PDF_IMPORT_BYTES / (1024 * 1024),
            crate::MAX_PDF_IMPORT_BYTES
        ),
    ];

    if bytes.len() > crate::MAX_PDF_IMPORT_BYTES {
        let mut limits = limits;
        limits.push(format!(
            "This source contains {} bytes and exceeds the {} byte PDF limit; import is rejected before page extraction.",
            bytes.len(),
            crate::MAX_PDF_IMPORT_BYTES
        ));
        return limits;
    }

    if let Some((page_count, diagnostics)) = pdf_diagnostics {
        return pdf_limits_from_diagnostics(limits, page_count, diagnostics);
    }
    let Some((page_count, diagnostics)) = crate::pdf_import::extraction_diagnostics(bytes) else {
        let mut limits = limits;
        limits.push(
            "PDF page and text coverage could not be measured because the input bytes were unavailable or no readable PDF payload was found.".into(),
        );
        return limits;
    };

    pdf_limits_from_diagnostics(limits, page_count, &diagnostics)
}

fn pdf_limits_from_diagnostics(
    mut limits: Vec<String>,
    page_count: Option<usize>,
    diagnostics: &crate::pdf_import::PdfExtractionDiagnostics,
) -> Vec<String> {
    if let Some(application) = &diagnostics.detected_application {
        let evidence = if diagnostics.source_detection_evidence.is_empty() {
            String::new()
        } else {
            format!(
                " Evidence: {}.",
                diagnostics.source_detection_evidence.join("; ")
            )
        };
        let order = if diagnostics.recommended_method_order.is_empty() {
            String::new()
        } else {
            format!(
                " Preferred method order: {}.",
                diagnostics.recommended_method_order.join(" → ")
            )
        };
        limits.push(format!(
            "PDF metadata and font names suggest {application}.{evidence}{order} This is a heuristic; page-level text and image evidence still controls recovery."
        ));
    }

    if diagnostics.pages_with_content_streams > 0 && diagnostics.pages_with_text_operators == 0 {
        limits.push(format!(
            "Content streams were found on {} pages, but none contained recognized text operators. Unsupported compression or a different page-text representation may be preventing text extraction.",
            diagnostics.pages_with_content_streams
        ));
    } else if diagnostics.pages_with_text_operators > diagnostics.pages_with_decoded_text
        && diagnostics.pages_with_image_xobjects == 0
    {
        limits.push(format!(
            "Recognized text operators occur on {} pages, but readable text was decoded on only {}. Font mappings, text operators, or stream decoding may need investigation.",
            diagnostics.pages_with_text_operators,
            diagnostics.pages_with_decoded_text
        ));
    }

    if diagnostics.pages_with_suspicious_text_layers > 0 {
        limits.push(format!(
            "Decoded text on {} page(s) has patterns associated with a damaged PDF character map or OCR layer. On image-backed pages, import checks the page image and uses OCR to replace overlapping text that appears corrupted.",
            diagnostics.pages_with_suspicious_text_layers
        ));
    }

    if let Some(page_count) = page_count {
        if diagnostics.pages_with_decoded_text < page_count {
            limits.push(format!(
                "Selectable text was decoded on {} of {page_count} pages. The remaining pages may be blank, image-only, unsupported, or otherwise contain no recognized text.",
                diagnostics.pages_with_decoded_text
            ));
        }
        if diagnostics.pages_with_image_xobjects > 0 {
            limits.push(format!(
                "Image XObjects were detected on {} of {page_count} pages. JPEG, raw or Flate-, LZW-, or RunLength-compressed gray/RGB/CMYK including common ICCBased layouts and indexed gray/RGB/CMYK palettes, and CCITT Group 3 1D or Group 4 images can be OCRed on text-sparse pages. Multiple rotated, skewed, or tiled images nested in Form XObjects are composed into a page image; inline images, other image encodings, mixed Group 3 2D images, and PDF clipping or transparency masks may be missing.",
                diagnostics.pages_with_image_xobjects
            ));
        }
        if diagnostics.pages_with_content_streams < page_count {
            limits.push(format!(
                "Page content streams were found on {} of {page_count} pages; pages without a discovered content stream are not reconstructed from their visual appearance.",
                diagnostics.pages_with_content_streams
            ));
        }
    } else {
        limits.push(
            "The PDF page tree could not be read, so page-level text and image coverage could not be summarized.".into(),
        );
    }

    let unsupported_filters: Vec<String> = diagnostics
        .content_stream_filters
        .iter()
        .filter(|(filter, _)| {
            !matches!(
                filter.as_str(),
                "FlateDecode"
                    | "Fl"
                    | "LZWDecode"
                    | "LZW"
                    | "ASCII85Decode"
                    | "A85"
                    | "ASCIIHexDecode"
                    | "AHx"
                    | "RunLengthDecode"
                    | "RL"
            )
        })
        .map(|(filter, count)| format!("{filter} ({count})"))
        .collect();
    if !unsupported_filters.is_empty() {
        limits.push(format!(
            "Content streams use filters not decoded by the importer: {}. Flate, LZW, ASCII85, ASCIIHex, and RunLength filters are supported; other filters or unsupported filter chains may leave text unavailable.",
            unsupported_filters.join(", ")
        ));
    }

    if diagnostics.replacement_characters > 0 {
        limits.push(format!(
            "Decoded text contains {} Unicode replacement character(s), indicating one or more font mappings did not decode cleanly.",
            diagnostics.replacement_characters
        ));
    }
    if diagnostics.non_whitespace_characters > 0 {
        let ratio = diagnostics.alphanumeric_characters as f64
            / diagnostics.non_whitespace_characters as f64;
        if ratio < 0.70 {
            limits.push(format!(
                "Only {:.0}% of decoded non-whitespace characters are letters or digits. The imported wording may be garbled by unsupported or incorrect font encoding.",
                ratio * 100.0
            ));
        }
    }

    limits
}

fn detected_import_format(path: &Path, bytes: &[u8]) -> Option<ImportFormat> {
    if crate::extension(path) == "wdz" {
        return Some(ImportFormat::WriterDuet);
    }
    if bytes.starts_with(b"%PDF-") {
        return Some(ImportFormat::Pdf);
    }
    if bytes.starts_with(b"{\\rtf") || bytes.starts_with(b"\xef\xbb\xbf{\\rtf") {
        return Some(ImportFormat::RichText);
    }
    if bytes.starts_with(b"PK\x03\x04")
        && zip::unpack_selected(
            bytes,
            crate::MAX_FILE_BYTES,
            crate::MAX_FILE_BYTES,
            |entry| entry == "mimetype",
        )
        .ok()
        .is_some_and(|entries| {
            zip::find_entry(&entries, "mimetype")
                .is_some_and(|mime| decode_text(mime).trim() == "application/epub+zip")
        })
    {
        return Some(ImportFormat::Epub);
    }
    if bytes.starts_with(b"PK\x03\x04")
        && let Ok(entries) = zip::list_entry_paths(bytes)
    {
        if crate::highland::is_bundle(&entries) {
            return Some(ImportFormat::Highland);
        }
        let paths: Vec<String> = entries
            .iter()
            .map(|entry| entry.to_ascii_lowercase())
            .collect();
        let has = |needle: &str| paths.iter().any(|entry| entry.contains(needle));
        if has("word/document.xml") {
            return Some(ImportFormat::Docx);
        }
        if paths.iter().any(|path| path == "mimetype")
            && zip::unpack_selected(bytes, 4096, 4096, |path| {
                path.eq_ignore_ascii_case("mimetype")
            })
            .ok()
            .is_some_and(|entries| {
                zip::find_entry(&entries, "mimetype").is_some_and(|mime| {
                    decode_text(mime).contains("application/vnd.oasis.opendocument.text")
                })
            })
        {
            return Some(ImportFormat::OpenDocumentText);
        }
        if has(".scrivx") || has("files/docs/") || has("files/data/") {
            return Some(ImportFormat::Scrivener);
        }
        if has("document.xml") {
            return Some(ImportFormat::FadeIn);
        }
        if has("script.json") && crate::writerduet::read(bytes).is_ok() {
            return Some(ImportFormat::WriterDuet);
        }
        if has("script.json") || has(".sbx") {
            return Some(ImportFormat::StudioBinder);
        }
        if has(".fountain") {
            return Some(ImportFormat::Highland);
        }
    }

    let text = decode_text(bytes);
    if crate::scruple::looks_like(&text) {
        return Some(ImportFormat::Scruple);
    }
    if text.to_ascii_lowercase().contains("<fictionbook") {
        return Some(ImportFormat::Fb2);
    }
    if crate::dita::looks_like_dita(&text) {
        return Some(ImportFormat::Dita);
    }
    if text.to_ascii_lowercase().contains("<abiword") || text.contains("application/x-abiword") {
        return Some(ImportFormat::AbiWord);
    }
    if text.contains("<FinalDraft") {
        return Some(ImportFormat::FinalDraft);
    }
    if text.contains("<SCHEDULE") || text.contains("<screenplay") {
        return Some(ImportFormat::OpenScreenplay);
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("<html") || lower.contains("<!doctype html") || lower.contains("<body") {
        return Some(ImportFormat::Html);
    }
    if text.trim_start().starts_with("#Version ") {
        return Some(ImportFormat::Trelby);
    }
    if crate::extension(path) == "txt" {
        if text.contains("\t\t\t") {
            return None;
        }
        if crate::fountain::looks_like_fountain(&text) {
            return Some(ImportFormat::Fountain);
        }
        return Some(if crate::text::looks_formatted(&text) {
            ImportFormat::FormattedText
        } else {
            ImportFormat::UnformattedText
        });
    }
    Some(match crate::extension(path).as_str() {
        "epub" => ImportFormat::Epub,
        "fb2" => ImportFormat::Fb2,
        "fdx" | "fdr" => ImportFormat::FinalDraft,
        "fadein" => ImportFormat::FadeIn,
        "fountain" => ImportFormat::Fountain,
        "scrupule" => ImportFormat::Scruple,
        "md" | "markdown" => ImportFormat::Markdown,
        "adoc" | "asciidoc" => ImportFormat::AsciiDoc,
        "org" => ImportFormat::Org,
        "rst" => ImportFormat::ReStructuredText,
        "tex" => ImportFormat::Latex,
        "pdf" => ImportFormat::Pdf,
        "docx" => ImportFormat::Docx,
        "abw" => ImportFormat::AbiWord,
        "odt" => ImportFormat::OpenDocumentText,
        "rtf" => ImportFormat::RichText,
        "html" | "htm" | "xhtml" | "shtml" | "mhtml" | "mht" => ImportFormat::Html,
        "dita" | "ditamap" => ImportFormat::Dita,
        "scriv" => ImportFormat::Scrivener,
        "sbx" => ImportFormat::StudioBinder,
        "astx" => ImportFormat::AdobeStory,
        "celtx" | "cxscript" => ImportFormat::Celtx,
        "highland" => ImportFormat::Highland,
        "wdz" => ImportFormat::WriterDuet,
        "trelby" => ImportFormat::Trelby,
        "xml" => ImportFormat::OpenScreenplay,
        _ => return None,
    })
}

fn docx_limits(bytes: &[u8]) -> Vec<String> {
    let Ok(paths) = zip::list_entry_paths(bytes) else {
        return Vec::new();
    };
    let paths: Vec<String> = paths.iter().map(|path| path.to_ascii_lowercase()).collect();
    let mut limits = Vec::new();
    let media = paths
        .iter()
        .filter(|path| path.starts_with("word/media/"))
        .count();
    if media > 0 {
        limits.push(format!("The Word package contains {media} embedded image(s); images are not imported into the screenplay."));
    }
    for (part, label) in [
        ("word/comments.xml", "comments"),
        ("word/footnotes.xml", "footnotes"),
        ("word/endnotes.xml", "endnotes"),
    ] {
        if paths.iter().any(|path| path.ends_with(part)) {
            limits.push(format!(
                "Word {label} are stored outside the main document text and are not imported."
            ));
        }
    }
    if let Ok(entries) = zip::unpack_selected(bytes, 32 * 1024 * 1024, 16 * 1024 * 1024, |path| {
        path.to_ascii_lowercase().ends_with("word/document.xml")
    }) && zip::find_entry_matching(&entries, |path| {
        path.to_ascii_lowercase().ends_with("word/document.xml")
    })
    .is_some_and(|document| {
        let xml = decode_text(&document.data).to_ascii_lowercase();
        xml.contains("<w:hyperlink") || xml.contains("<hyperlink")
    }) {
        limits.push("Word hyperlink destinations are not retained; visible hyperlink text is imported as text.".into());
    }
    if let Ok(result) = crate::docx::read_with_diagnostics(bytes) {
        limits.extend(result.diagnostics.warnings);
    }
    limits
}

fn odt_limits(bytes: &[u8]) -> Vec<String> {
    let Ok(entries) = zip::unpack(bytes) else {
        return Vec::new();
    };
    let mut limits = Vec::new();
    let pictures = entries
        .iter()
        .filter(|entry| entry.path.to_ascii_lowercase().starts_with("pictures/"))
        .count();
    if pictures > 0 {
        limits.push(format!("The OpenDocument package contains {pictures} embedded image(s); images are not imported into the screenplay."));
    }
    if let Some(content) = zip::find_entry(&entries, "content.xml") {
        let content = decode_text(content);
        if content.contains("text:note") {
            limits.push(
                "OpenDocument footnotes and endnotes are not imported as Scrupulous notes.".into(),
            );
        }
        if content.contains("office:annotation") {
            limits.push(
                "OpenDocument comments/annotations are not imported as Scrupulous notes.".into(),
            );
        }
    }
    limits
}

fn rtf_limits(bytes: &[u8]) -> Vec<String> {
    let text = decode_text(bytes);
    let mut limits = Vec::new();
    for code_page in rtf_declared_code_pages(&text)
        .into_iter()
        .filter(|code_page| {
            !matches!(
                *code_page,
                65001 | 866 | 874 | 932 | 936 | 949 | 950 | 10000 | 1250..=1258
            )
        })
    {
        limits.push(format!(
            "RTF code page {code_page} is not supported; its text is decoded as Windows-1252."
        ));
    }
    if [
        "\\pict",
        "\\shppict",
        "\\nonshppict",
        "\\object",
        "\\objdata",
    ]
    .iter()
    .any(|control| text.contains(control))
    {
        limits.push("Embedded RTF pictures and objects are not imported.".into());
    }
    if [
        "\\header",
        "\\headerf",
        "\\headerl",
        "\\headerr",
        "\\footer",
        "\\footerf",
        "\\footerl",
        "\\footerr",
    ]
    .iter()
    .any(|control| text.contains(control))
    {
        limits.push("RTF headers and footers are not imported.".into());
    }
    if text.contains("\\footnote") || text.contains("\\annotation") {
        limits.push("RTF footnotes and comments are not imported.".into());
    }
    if text.contains("\\trowd") {
        limits.push("RTF tables are flattened to text with tab-separated cells.".into());
    }
    if text.contains("\\listtext") || text.contains("\\pntext") {
        limits.push("RTF list labels and numbering are not imported.".into());
    }
    if ["\\margl", "\\margr", "\\margt", "\\margb"]
        .iter()
        .any(|control| text.contains(control))
    {
        limits.push("RTF page margins are not retained.".into());
    }
    if text.contains("\\landscape") || text.contains("\\lndscpsxn") {
        limits.push("RTF landscape page orientation is not retained.".into());
    }
    limits
}

fn rtf_declared_code_pages(text: &str) -> Vec<u16> {
    let bytes = text.as_bytes();
    let mut code_pages = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'\\' {
            index += 1;
            continue;
        }

        let start = index + 1;
        let mut end = start;
        while bytes.get(end).is_some_and(u8::is_ascii_alphabetic) {
            end += 1;
        }
        if end == start {
            index = (index + 2).min(bytes.len());
            continue;
        }
        let word = &bytes[start..end];
        let code_page = if word == b"pc" {
            Some(437)
        } else if word == b"pca" {
            Some(850)
        } else if word == b"ansicpg" || word == b"cpg" {
            let digit_start = end + if bytes.get(end) == Some(&b'-') { 1 } else { 0 };
            let mut number_end = digit_start;
            while bytes.get(number_end).is_some_and(u8::is_ascii_digit) {
                number_end += 1;
            }
            if number_end > digit_start {
                std::str::from_utf8(&bytes[digit_start..number_end])
                    .ok()
                    .and_then(|digits| digits.parse::<u16>().ok())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(code_page) = code_page {
            code_pages.push(code_page);
        }
        index = end;
    }
    code_pages.sort_unstable();
    code_pages.dedup();
    code_pages
}

fn html_limits(bytes: &[u8]) -> Vec<String> {
    let text = decode_text(bytes).to_ascii_lowercase();
    let mut limits = Vec::new();
    let image_count = text.matches("<img").count()
        + text.matches("<svg").count()
        + text.matches("<object").count();
    if image_count > 0 {
        limits.push(format!(
            "The HTML source contains {image_count} embedded image or object element(s); these visuals are not imported into the screenplay."
        ));
    }
    if text.contains("<a ") || text.contains("<a\n") {
        limits.push(
            "HTML link destinations are not retained; visible link text is imported as screenplay text."
                .into(),
        );
    }
    limits
}

fn markdown_limits(bytes: &[u8]) -> Vec<String> {
    let text = decode_text(bytes);
    let mut limits = Vec::new();
    let image_count = text.matches("![").count();
    if image_count > 0 {
        limits.push(format!(
            "The Markdown source contains {image_count} image reference(s); alt text may be imported, but image files are not attached to the screenplay."
        ));
    }
    let link_count = text.matches("](").count();
    if link_count > image_count {
        limits.push(
            "Markdown link destinations are not retained; visible link text is imported as screenplay text."
                .into(),
        );
    }
    let lines: Vec<&str> = text.lines().collect();
    if lines.first().is_some_and(|line| line.trim() == "---")
        && lines
            .iter()
            .skip(1)
            .any(|line| matches!(line.trim(), "---" | "..."))
    {
        limits.push(
            "YAML front matter imports common scalar fields such as title, author, date, credit, source, contact, and document kind; nested objects, arrays, and other YAML values are not interpreted.".into(),
        );
    }
    if text.contains("[^") && text.contains("]:") {
        limits.push(
            "Markdown footnote definitions attach as notes to paragraphs that reference them."
                .into(),
        );
    }
    if lines.windows(2).any(|pair| {
        pair[0].contains('|')
            && pair[1].contains('|')
            && pair[1].chars().any(|character| character == '-')
    }) {
        limits.push(
            "Markdown tables are represented as editable rows with pipe-delimited cells.".into(),
        );
    }
    if text.lines().any(|line| {
        crate::markdown::list_item(line.trim_start()).is_some_and(|item| {
            matches!(item, "[ ]" | "[x]" | "[X]")
                || item.starts_with("[ ] ")
                || item.starts_with("[x] ")
                || item.starts_with("[X] ")
        })
    }) {
        limits.push(
            "Task-list checkbox state is retained as an attached note; nested task-list indentation is flattened.".into(),
        );
    }
    limits
}
