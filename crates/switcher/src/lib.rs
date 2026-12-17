//! Import, export, and format conversion for screenplays and novels.
//!
//! [`decode`] opens by filename and may probe the contents when the suffix is
//! ambiguous. [`decode_format`] starts with the caller's selected importer.
//! Use [`encode_format_with_options`] when the user chooses a specific export.
//! A suffix such as `.txt`, `.rtf`, or `.xml` can name several different exports.
// Format implementations are grouped by support type under `src/formats/`.
#[path = "formats/documents/abiword.rs"]
pub mod abiword;
#[path = "formats/screenplay/adobe_story.rs"]
pub mod adobe_story;
#[path = "formats/media/animated_js/mod.rs"]
pub mod animated_js;
#[path = "formats/text/asciidoc.rs"]
pub mod asciidoc;
#[path = "formats/text/asciidoc_import.rs"]
pub mod asciidoc_import;
#[path = "formats/production/avid.rs"]
pub mod avid;
#[path = "formats/media/cbz.rs"]
pub mod cbz;
#[path = "formats/media/cbz_import.rs"]
pub mod cbz_import;
#[path = "formats/screenplay/celtx.rs"]
pub mod celtx;
#[path = "formats/clipboard/mod.rs"]
pub mod clipboard;
#[path = "formats/text/dita.rs"]
pub mod dita;
#[path = "formats/documents/docx/mod.rs"]
pub mod docx;
#[path = "formats/documents/epub.rs"]
pub mod epub;
#[path = "formats/screenplay/fadein/mod.rs"]
pub mod fadein;
#[path = "formats/documents/fb2.rs"]
pub mod fb2;
#[path = "formats/screenplay/fdx/mod.rs"]
pub mod fdx;
#[path = "formats/screenplay/fountain/mod.rs"]
pub mod fountain;
pub mod gender_report;
#[path = "formats/screenplay/highland/mod.rs"]
pub mod highland;
#[path = "formats/text/html/mod.rs"]
pub mod html;
pub mod import_probe;
pub mod import_report;
mod import_text;
#[path = "formats/text/latex.rs"]
pub mod latex;
#[path = "formats/text/latex_import.rs"]
pub mod latex_import;
#[path = "formats/text/markdown.rs"]
pub mod markdown;
#[path = "formats/text/markup.rs"]
mod markup;
pub mod noto_emoji;
#[path = "formats/documents/odt.rs"]
pub mod odt;
#[path = "formats/text/org.rs"]
pub mod org;
#[path = "formats/text/osf.rs"]
pub mod osf;
#[path = "formats/media/page_images_zip.rs"]
pub mod page_images_zip;
#[path = "formats/documents/pdf/mod.rs"]
pub mod pdf;
#[path = "formats/documents/pdf_debug/mod.rs"]
pub mod pdf_debug;
#[path = "formats/documents/pdf_import/mod.rs"]
pub mod pdf_import;
#[path = "formats/media/png_import.rs"]
pub mod png_import;
#[path = "formats/text/rst.rs"]
pub mod rst;
#[path = "formats/documents/rtf/mod.rs"]
pub mod rtf;
#[path = "formats/production/scheduling.rs"]
pub mod scheduling;
pub mod screenplay_recovery;
#[path = "formats/media/screenplay_svg.rs"]
pub mod screenplay_svg;
#[path = "formats/screenplay/scrivener.rs"]
pub mod scrivener;
#[path = "formats/screenplay/scruple.rs"]
pub mod scruple;
#[path = "formats/subtitles/srt.rs"]
pub mod srt;
#[path = "formats/production/studiobinder.rs"]
pub mod studiobinder;
#[path = "formats/subtitles/subtitle.rs"]
pub mod subtitle;
#[path = "formats/media/svg.rs"]
pub mod svg;
#[path = "formats/text/text.rs"]
pub mod text;
#[path = "formats/screenplay/trelby.rs"]
pub mod trelby;
pub mod typography;
#[path = "formats/text/typst.rs"]
pub mod typst;
#[path = "formats/screenplay/writerduet.rs"]
pub mod writerduet;
#[path = "formats/media/zip.rs"]
pub mod zip;

use import_probe::{
    ImportAdapter,
    ImportBasis::{Content, Explicit, Extension, Fallback},
    ImportTrace,
    OtherImportAdapter::{AvidScript, ImageScan, Native as NativeAdapter, Scheduling},
};
pub use scrupulous_studio_doc::Document;
use scrupulous_studio_doc::{MAX_FILE_BYTES, Paper};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::Path,
};

/// PDFs and source scans are often substantially larger than text-based screenplay files.
pub const MAX_PDF_IMPORT_BYTES: usize = 128 * 1024 * 1024;
/// Compressed comic archives retain a lower source size budget than PDF scans.
pub const MAX_CBZ_IMPORT_BYTES: usize = 64 * 1024 * 1024;

/// Encode native Scrupulous JSON as a compact gzip stream.
pub fn encode_native_json<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    use flate2::{Compression, write::GzEncoder};

    let json = serde_json::to_vec(value)?;
    if json.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(
            "Native Scrupulous file exceeds 16 MiB".into(),
        ));
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&json)
        .map_err(|error| Error::Invalid(error.to_string()))?;
    let bytes = encoder
        .finish()
        .map_err(|error| Error::Invalid(error.to_string()))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(
            "Native Scrupulous file exceeds 16 MiB".into(),
        ));
    }
    Ok(bytes)
}

/// Decode gzip-compressed native JSON.
pub fn decode_native_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(
            "Native Scrupulous file exceeds 16 MiB".into(),
        ));
    }
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Err(Error::Invalid(
            "Native Scrupulous files must use gzip-compressed JSON".into(),
        ));
    }
    let decoder = flate2::read::GzDecoder::new(bytes);
    let mut json = Vec::new();
    // The stored payload and its expanded JSON have independent size checks. Reading one
    // byte beyond the JSON limit lets us reject oversized documents without expanding them fully.
    decoder
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut json)
        .map_err(|error| Error::Invalid(error.to_string()))?;
    if json.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(
            "Native Scrupulous file exceeds 16 MiB".into(),
        ));
    }
    serde_json::from_slice(&json).map_err(Error::from)
}

pub(crate) fn decode_native_document(bytes: &[u8]) -> Result<Document> {
    let native: Native = decode_native_json(bytes)?;
    // ScriptCraft is the persisted schema identifier shared by the current single-document
    // extensions. Workspace archives have their own envelope and are opened by Studio.
    if native.format != "ScriptCraft" || native.version != 2 {
        return Err(Error::Invalid("Unsupported Scrupulous file version".into()));
    }
    let mut document = native.document;
    // Older schema-2 files may not include the production fields introduced later;
    // migrate them before validation so native imports share one in-memory shape.
    document.migrate_production(false);
    document.validate()?;
    Ok(document)
}

/// Returns the native single-document extension best suited to this document's mode.
pub fn native_document_extension(document: &Document) -> &'static str {
    match document.kind {
        scrupulous_studio_doc::DocumentKind::PitchDeck => "scrupulous-deck",
        scrupulous_studio_doc::DocumentKind::Storyboard => "scrupulous-board",
        _ if document
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.subtitle_timing.is_some()) =>
        {
            "scrupulous-subs"
        }
        _ => "scrupulous",
    }
}

/// Returns whether an extension belongs to the native single-document family.
pub fn is_native_document_extension(extension: &str) -> bool {
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "scrupulous" | "scrupulous-deck" | "scrupulous-board" | "scrupulous-subs"
    )
}

fn decode_native_document_for_extension(bytes: &[u8], extension: &str) -> Result<Document> {
    let document = decode_native_document(bytes)?;
    validate_native_document_extension(extension, &document)?;
    Ok(document)
}

fn validate_native_document_extension(extension: &str, document: &Document) -> Result<()> {
    let matches_mode = match extension {
        "scrupulous-deck" => document.kind == scrupulous_studio_doc::DocumentKind::PitchDeck,
        "scrupulous-board" => document.kind == scrupulous_studio_doc::DocumentKind::Storyboard,
        "scrupulous-subs" => document
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.subtitle_timing.is_some()),
        _ => true,
    };
    if matches_mode {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "The .{extension} format does not match this document type"
        )))
    }
}

/// Returns the source-file size limit used by ordinary path-based imports.
pub fn max_input_bytes(path: &Path) -> usize {
    if matches!(extension(path).as_str(), "pdf" | "png" | "cbz") {
        MAX_PDF_IMPORT_BYTES
    } else {
        MAX_FILE_BYTES
    }
}

/// Returns the bounded input size used when adaptive detection is enabled.
/// Unknown extensions may contain supported image or PDF documents, which use
/// the larger existing document-import limit.
pub fn max_input_bytes_with_adaptive_document_extension(
    path: &Path,
    adaptive_document_extension: bool,
) -> usize {
    if adaptive_document_extension {
        MAX_PDF_IMPORT_BYTES
    } else {
        max_input_bytes(path)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Model(#[from] scrupulous_studio_doc::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

/// Civil date for a whole number of days since the Unix epoch.
pub(crate) fn utc_date_parts(days: u64) -> (i64, i64, i64) {
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Native {
    format: String,
    version: u32,
    document: Document,
}

/// A concrete export choice. Keep it alongside the output path because the same filename
/// suffix can represent different serializers, such as screenplay XML and scheduling XML.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExportFormat {
    AvidScript,
    AdobeStory,
    Celtx,
    Ebook,
    Fb2,
    FadeIn,
    FinalDraft,
    FinalDraft11,
    #[serde(alias = "FinalDraft12And13")]
    FinalDraft12,
    FinalDraft13,
    FinalDraftNative,
    FinalDraft12Native,
    FinalDraft13Native,
    FormattedText,
    Fountain,
    SimplifiedFountain,
    Scruple,
    Html,
    Dita,
    Latex,
    Typst,
    AsciiDoc,
    Org,
    ReStructuredText,
    Markdown,
    Docx,
    Highland,
    OpenScheduling,
    StudioBinder,
    RichText,
    Scrivener,
    Trelby,
    WriterDuet,
    UnformattedText,
    OpenScreenplay,
    OpenDocumentText,
    Pdf,
    Png,
    Cbz,
    SubRip,
    WebVtt,
    AdvancedSubStationAlpha,
    SubStationAlpha,
    ZipWebp,
    ZipPng,
    ZipJpeg,
    ZipSvg,
    #[serde(rename = "ScriptCraft")]
    ScrupulousStudio,
    AbiWord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportLineEnding {
    Lf,
    CrLf,
}

impl ExportFormat {
    pub fn is_native_fdx(self) -> bool {
        matches!(
            self,
            Self::FinalDraftNative | Self::FinalDraft12Native | Self::FinalDraft13Native
        )
    }

    pub fn is_fdx(self) -> bool {
        matches!(
            self,
            Self::FinalDraft
                | Self::FinalDraft11
                | Self::FinalDraft12
                | Self::FinalDraft13
                | Self::FinalDraftNative
                | Self::FinalDraft12Native
                | Self::FinalDraft13Native
        )
    }

    /// Formats whose complete payload is UTF-8 text and can use newline/BOM controls.
    pub fn supports_text_export_options(self) -> bool {
        matches!(
            self,
            Self::AvidScript
                | Self::FinalDraft
                | Self::FinalDraft11
                | Self::FinalDraft12
                | Self::FinalDraft13
                | Self::FinalDraftNative
                | Self::FinalDraft12Native
                | Self::FinalDraft13Native
                | Self::AbiWord
                | Self::FormattedText
                | Self::Fountain
                | Self::SimplifiedFountain
                | Self::Scruple
                | Self::Html
                | Self::Dita
                | Self::Latex
                | Self::Typst
                | Self::AsciiDoc
                | Self::Org
                | Self::ReStructuredText
                | Self::Markdown
                | Self::OpenScheduling
                | Self::Trelby
                | Self::UnformattedText
                | Self::OpenScreenplay
                | Self::SubRip
                | Self::WebVtt
                | Self::AdvancedSubStationAlpha
                | Self::SubStationAlpha
        )
    }

    /// Export formats grouped for the File > Export menus.
    pub const GROUPS: &'static [(&'static str, &'static [ExportFormat])] = &[
        (
            "Screenplay software",
            &[
                ExportFormat::FinalDraft11,
                ExportFormat::FinalDraft12,
                ExportFormat::FinalDraft13,
                ExportFormat::FinalDraftNative,
                ExportFormat::FinalDraft12Native,
                ExportFormat::FinalDraft13Native,
                ExportFormat::WriterDuet,
                ExportFormat::FadeIn,
                ExportFormat::Celtx,
                ExportFormat::Highland,
                ExportFormat::Scrivener,
                ExportFormat::Trelby,
                ExportFormat::AdobeStory,
                ExportFormat::ScrupulousStudio,
            ],
        ),
        (
            "Documents and ebooks",
            &[
                ExportFormat::Pdf,
                ExportFormat::Docx,
                ExportFormat::Ebook,
                ExportFormat::Fb2,
                ExportFormat::OpenDocumentText,
                ExportFormat::RichText,
                ExportFormat::AbiWord,
            ],
        ),
        (
            "Page images",
            &[
                ExportFormat::Png,
                ExportFormat::ZipJpeg,
                ExportFormat::Cbz,
                ExportFormat::ZipWebp,
                ExportFormat::ZipPng,
                ExportFormat::ZipSvg,
            ],
        ),
        (
            "Text and interchange",
            &[
                ExportFormat::Scruple,
                ExportFormat::Fountain,
                ExportFormat::SimplifiedFountain,
                ExportFormat::Markdown,
                ExportFormat::Html,
                ExportFormat::Dita,
                ExportFormat::FormattedText,
                ExportFormat::UnformattedText,
                ExportFormat::OpenScreenplay,
                ExportFormat::Latex,
                ExportFormat::AsciiDoc,
                ExportFormat::Org,
                ExportFormat::ReStructuredText,
                ExportFormat::Typst,
            ],
        ),
        (
            "Production",
            &[
                ExportFormat::AvidScript,
                ExportFormat::StudioBinder,
                ExportFormat::OpenScheduling,
            ],
        ),
    ];

    /// Export formats grouped for Novel documents.
    pub const NOVEL_GROUPS: &'static [(&'static str, &'static [ExportFormat])] = &[
        (
            "Documents and ebooks",
            &[
                ExportFormat::Ebook,
                ExportFormat::Fb2,
                ExportFormat::Docx,
                ExportFormat::Pdf,
                ExportFormat::OpenDocumentText,
                ExportFormat::Scrivener,
                ExportFormat::RichText,
                ExportFormat::AbiWord,
            ],
        ),
        (
            "Page images",
            &[
                ExportFormat::Png,
                ExportFormat::ZipJpeg,
                ExportFormat::Cbz,
                ExportFormat::ZipWebp,
                ExportFormat::ZipPng,
            ],
        ),
        (
            "Text and interchange",
            &[
                ExportFormat::Markdown,
                ExportFormat::Html,
                ExportFormat::Dita,
                ExportFormat::UnformattedText,
                ExportFormat::FormattedText,
                ExportFormat::Latex,
                ExportFormat::AsciiDoc,
                ExportFormat::Org,
                ExportFormat::ReStructuredText,
                ExportFormat::Typst,
            ],
        ),
        ("Native", &[ExportFormat::ScrupulousStudio]),
    ];

    /// Export formats grouped for MLA-style Academic Writing documents.
    pub const ACADEMIC_GROUPS: &'static [(&'static str, &'static [ExportFormat])] = &[
        (
            "Documents",
            &[
                ExportFormat::Docx,
                ExportFormat::Pdf,
                ExportFormat::OpenDocumentText,
                ExportFormat::RichText,
                ExportFormat::AbiWord,
            ],
        ),
        ("Page images", &[ExportFormat::Png]),
        (
            "Text and interchange",
            &[
                ExportFormat::Markdown,
                ExportFormat::Html,
                ExportFormat::Dita,
                ExportFormat::UnformattedText,
                ExportFormat::FormattedText,
                ExportFormat::Latex,
                ExportFormat::AsciiDoc,
                ExportFormat::Org,
                ExportFormat::ReStructuredText,
                ExportFormat::Typst,
            ],
        ),
        ("Native", &[ExportFormat::ScrupulousStudio]),
    ];

    /// Union of all export formats, used by static native menus that remain open while documents
    /// change. Unsupported entries are disabled based on the active document kind.
    pub const ALL_GROUPS: &'static [(&'static str, &'static [ExportFormat])] = &[
        (
            "Screenplay software",
            &[
                ExportFormat::FinalDraft11,
                ExportFormat::FinalDraft12,
                ExportFormat::FinalDraft13,
                ExportFormat::FinalDraftNative,
                ExportFormat::FinalDraft12Native,
                ExportFormat::FinalDraft13Native,
                ExportFormat::WriterDuet,
                ExportFormat::FadeIn,
                ExportFormat::Celtx,
                ExportFormat::Highland,
                ExportFormat::Trelby,
                ExportFormat::AdobeStory,
            ],
        ),
        (
            "Documents and ebooks",
            &[
                ExportFormat::Pdf,
                ExportFormat::Docx,
                ExportFormat::Ebook,
                ExportFormat::Fb2,
                ExportFormat::OpenDocumentText,
                ExportFormat::RichText,
                ExportFormat::Scrivener,
                ExportFormat::AbiWord,
            ],
        ),
        (
            "Page images",
            &[
                ExportFormat::Png,
                ExportFormat::ZipJpeg,
                ExportFormat::Cbz,
                ExportFormat::ZipWebp,
                ExportFormat::ZipPng,
                ExportFormat::ZipSvg,
            ],
        ),
        (
            "Text and interchange",
            &[
                ExportFormat::Scruple,
                ExportFormat::Fountain,
                ExportFormat::SimplifiedFountain,
                ExportFormat::Markdown,
                ExportFormat::Html,
                ExportFormat::Dita,
                ExportFormat::FormattedText,
                ExportFormat::UnformattedText,
                ExportFormat::OpenScreenplay,
                ExportFormat::Latex,
                ExportFormat::AsciiDoc,
                ExportFormat::Org,
                ExportFormat::ReStructuredText,
                ExportFormat::Typst,
            ],
        ),
        (
            "Production",
            &[
                ExportFormat::AvidScript,
                ExportFormat::StudioBinder,
                ExportFormat::OpenScheduling,
            ],
        ),
        ("Native", &[ExportFormat::ScrupulousStudio]),
    ];

    pub fn groups_for(
        kind: scrupulous_studio_doc::DocumentKind,
    ) -> &'static [(&'static str, &'static [ExportFormat])] {
        if kind.is_academic_writing() {
            Self::ACADEMIC_GROUPS
        } else if kind.is_novel() {
            Self::NOVEL_GROUPS
        } else {
            Self::GROUPS
        }
    }

    pub fn supports_document_kind(self, kind: scrupulous_studio_doc::DocumentKind) -> bool {
        use scrupulous_studio_doc::DocumentKind;
        if kind.is_academic_writing() {
            return Self::ACADEMIC_GROUPS
                .iter()
                .any(|(_, formats)| formats.contains(&self));
        }
        if kind.is_long_form() {
            return matches!(
                self,
                ExportFormat::Ebook
                    | ExportFormat::Fb2
                    | ExportFormat::FormattedText
                    | ExportFormat::Html
                    | ExportFormat::Dita
                    | ExportFormat::Latex
                    | ExportFormat::Typst
                    | ExportFormat::AsciiDoc
                    | ExportFormat::Org
                    | ExportFormat::ReStructuredText
                    | ExportFormat::Markdown
                    | ExportFormat::Docx
                    | ExportFormat::AbiWord
                    | ExportFormat::Scrivener
                    | ExportFormat::RichText
                    | ExportFormat::UnformattedText
                    | ExportFormat::OpenDocumentText
                    | ExportFormat::Pdf
                    | ExportFormat::Png
                    | ExportFormat::Cbz
                    | ExportFormat::ZipWebp
                    | ExportFormat::ZipPng
                    | ExportFormat::ZipJpeg
                    | ExportFormat::ScrupulousStudio
            );
        }
        match kind {
            DocumentKind::Screenplay => true,
            _ => self == ExportFormat::ScrupulousStudio,
        }
    }

    pub const ALL: &'static [ExportFormat] = &[
        ExportFormat::AvidScript,
        ExportFormat::AdobeStory,
        ExportFormat::Celtx,
        ExportFormat::Ebook,
        ExportFormat::Fb2,
        ExportFormat::FadeIn,
        ExportFormat::FinalDraft,
        ExportFormat::FinalDraft11,
        ExportFormat::FinalDraft12,
        ExportFormat::FinalDraft13,
        ExportFormat::FinalDraftNative,
        ExportFormat::FinalDraft12Native,
        ExportFormat::FinalDraft13Native,
        ExportFormat::FormattedText,
        ExportFormat::Fountain,
        ExportFormat::SimplifiedFountain,
        ExportFormat::Scruple,
        ExportFormat::Html,
        ExportFormat::Dita,
        ExportFormat::Latex,
        ExportFormat::Typst,
        ExportFormat::AsciiDoc,
        ExportFormat::Org,
        ExportFormat::ReStructuredText,
        ExportFormat::Markdown,
        ExportFormat::Docx,
        ExportFormat::Highland,
        ExportFormat::OpenScheduling,
        ExportFormat::StudioBinder,
        ExportFormat::RichText,
        ExportFormat::Scrivener,
        ExportFormat::Trelby,
        ExportFormat::WriterDuet,
        ExportFormat::UnformattedText,
        ExportFormat::OpenScreenplay,
        ExportFormat::OpenDocumentText,
        ExportFormat::Pdf,
        ExportFormat::Png,
        ExportFormat::Cbz,
        ExportFormat::SubRip,
        ExportFormat::WebVtt,
        ExportFormat::AdvancedSubStationAlpha,
        ExportFormat::SubStationAlpha,
        ExportFormat::ZipWebp,
        ExportFormat::ZipPng,
        ExportFormat::ZipJpeg,
        ExportFormat::ZipSvg,
        ExportFormat::ScrupulousStudio,
        ExportFormat::AbiWord,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::AvidScript => "Avid Script-Based Editing (.txt)",
            ExportFormat::AdobeStory => "Adobe Story (.astx)",
            ExportFormat::Celtx => "Celtx (.celtx)",
            ExportFormat::Ebook => "Ebook (.epub)",
            ExportFormat::Fb2 => "FictionBook 2 (.fb2)",
            ExportFormat::FadeIn => "Fade In Pro (.fadein)",
            ExportFormat::FinalDraft => "Final Draft (.fdx)",
            ExportFormat::FinalDraft11 => "Final Draft 11 (.fdx)",
            ExportFormat::FinalDraft12 => "Final Draft 12 (.fdx)",
            ExportFormat::FinalDraft13 => "Final Draft 13 (.fdx)",
            ExportFormat::FinalDraftNative => "Final Draft Native (.fdx)",
            ExportFormat::FinalDraft12Native => "Final Draft 12 Native (.fdx)",
            ExportFormat::FinalDraft13Native => "Final Draft 13 Native (.fdx)",
            ExportFormat::FormattedText => "Formatted Text (.txt)",
            ExportFormat::Fountain => "Fountain (.fountain)",
            ExportFormat::SimplifiedFountain => "Simplified Fountain (.fountain)",
            ExportFormat::Scruple => "Scruple Modern Screenplay (.scrupule)",
            ExportFormat::Html => "HTML (.html)",
            ExportFormat::Dita => "DITA Topic (.dita)",
            ExportFormat::Latex => "LaTeX (.tex)",
            ExportFormat::Typst => "Typst (.typ)",
            ExportFormat::AsciiDoc => "AsciiDoc (.adoc)",
            ExportFormat::Org => "Org-mode (.org)",
            ExportFormat::ReStructuredText => "reStructuredText (.rst)",
            ExportFormat::Markdown => "Markdown (.markdown)",
            ExportFormat::Docx => "Microsoft Word (.docx)",
            ExportFormat::AbiWord => "AbiWord (.abw)",
            ExportFormat::Highland => "Highland (.highland)",
            ExportFormat::WriterDuet => "WriterDuet (.wdz)",
            ExportFormat::OpenScheduling => "Open Scheduling Format (.xml)",
            ExportFormat::StudioBinder => "StudioBinder (.sbx)",
            ExportFormat::RichText => "Rich Text Format (.rtf)",
            ExportFormat::Scrivener => "Scrivener (Import and Split) (.rtf)",
            ExportFormat::Trelby => "Trelby (.trelby)",
            ExportFormat::UnformattedText => "Unformatted Text (.txt)",
            ExportFormat::OpenScreenplay => "XML (Open Screenplay Format) (.xml)",
            ExportFormat::OpenDocumentText => "LibreOffice Writer (.odt)",
            ExportFormat::Pdf => "PDF (.pdf)",
            ExportFormat::Png => "PNG page images (.png)",
            ExportFormat::Cbz => "Comic Book Archive (.cbz, lossy WebP pages)",
            ExportFormat::SubRip => "SubRip subtitles (.srt)",
            ExportFormat::WebVtt => "WebVTT subtitles (.vtt)",
            ExportFormat::AdvancedSubStationAlpha => "Advanced SubStation Alpha (.ass)",
            ExportFormat::SubStationAlpha => "SubStation Alpha (.ssa)",
            ExportFormat::ZipWebp => "WebP page images (.zip)",
            ExportFormat::ZipPng => "PNG page images (.zip)",
            ExportFormat::ZipJpeg => "JPG page images (.zip)",
            ExportFormat::ZipSvg => "SVG page images (.zip)",
            ExportFormat::ScrupulousStudio => "Scrupulous Document (.scrupulous)",
        }
    }

    /// Returns the default extension. Several distinct exports intentionally share an extension
    /// (TXT, XML, RTF, ZIP), so callers must carry the selected `ExportFormat` until encoding.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::AvidScript => "txt",
            ExportFormat::AdobeStory => "astx",
            ExportFormat::Celtx => "celtx",
            ExportFormat::Ebook => "epub",
            ExportFormat::Fb2 => "fb2",
            ExportFormat::FadeIn => "fadein",
            ExportFormat::FinalDraft => "fdx",
            ExportFormat::FinalDraft11
            | ExportFormat::FinalDraft12
            | ExportFormat::FinalDraft13
            | ExportFormat::FinalDraftNative
            | ExportFormat::FinalDraft12Native
            | ExportFormat::FinalDraft13Native => "fdx",
            ExportFormat::FormattedText => "txt",
            ExportFormat::Fountain | ExportFormat::SimplifiedFountain => "fountain",
            ExportFormat::Scruple => "scrupule",
            ExportFormat::Html => "html",
            ExportFormat::Dita => "dita",
            ExportFormat::Latex => "tex",
            ExportFormat::Typst => "typ",
            ExportFormat::AsciiDoc => "adoc",
            ExportFormat::Org => "org",
            ExportFormat::ReStructuredText => "rst",
            ExportFormat::Markdown => "markdown",
            ExportFormat::Docx => "docx",
            ExportFormat::AbiWord => "abw",
            ExportFormat::Highland => "highland",
            ExportFormat::WriterDuet => "wdz",
            ExportFormat::OpenScheduling => "xml",
            ExportFormat::StudioBinder => "sbx",
            ExportFormat::RichText => "rtf",
            ExportFormat::Scrivener => "rtf",
            ExportFormat::Trelby => "trelby",
            ExportFormat::UnformattedText => "txt",
            ExportFormat::OpenScreenplay => "xml",
            ExportFormat::OpenDocumentText => "odt",
            ExportFormat::Pdf => "pdf",
            ExportFormat::Png => "png",
            ExportFormat::Cbz => "cbz",
            ExportFormat::SubRip => "srt",
            ExportFormat::WebVtt => "vtt",
            ExportFormat::AdvancedSubStationAlpha => "ass",
            ExportFormat::SubStationAlpha => "ssa",
            ExportFormat::ZipWebp
            | ExportFormat::ZipPng
            | ExportFormat::ZipJpeg
            | ExportFormat::ZipSvg => "zip",
            ExportFormat::ScrupulousStudio => "scrupulous",
        }
    }

    pub fn default_filename(self) -> &'static str {
        match self {
            ExportFormat::AvidScript => "Screenplay_Avid.txt",
            ExportFormat::AdobeStory => "Screenplay.astx",
            ExportFormat::Celtx => "Screenplay.celtx",
            ExportFormat::Ebook => "Screenplay.epub",
            ExportFormat::Fb2 => "Screenplay.fb2",
            ExportFormat::FadeIn => "Screenplay.fadein",
            ExportFormat::FinalDraft => "Screenplay.fdx",
            ExportFormat::FinalDraft11 => "Screenplay_Final_Draft_11.fdx",
            ExportFormat::FinalDraft12 => "Screenplay_Final_Draft_12.fdx",
            ExportFormat::FinalDraft13 => "Screenplay_Final_Draft_13.fdx",
            ExportFormat::FinalDraftNative => "Screenplay_Final_Draft_Native.fdx",
            ExportFormat::FinalDraft12Native => "Screenplay_Final_Draft_12_Native.fdx",
            ExportFormat::FinalDraft13Native => "Screenplay_Final_Draft_13_Native.fdx",
            ExportFormat::FormattedText => "Screenplay_Formatted.txt",
            ExportFormat::Fountain => "Screenplay.fountain",
            ExportFormat::SimplifiedFountain => "Screenplay_Simplified.fountain",
            ExportFormat::Scruple => "Screenplay.scrupule",
            ExportFormat::Html => "Screenplay.html",
            ExportFormat::Dita => "Screenplay.dita",
            ExportFormat::Latex => "Screenplay.tex",
            ExportFormat::Typst => "Screenplay.typ",
            ExportFormat::AsciiDoc => "Screenplay.adoc",
            ExportFormat::Org => "Screenplay.org",
            ExportFormat::ReStructuredText => "Screenplay.rst",
            ExportFormat::Markdown => "Screenplay.markdown",
            ExportFormat::Docx => "Screenplay.docx",
            ExportFormat::AbiWord => "Screenplay.abw",
            ExportFormat::Highland => "Screenplay.highland",
            ExportFormat::WriterDuet => "Screenplay.wdz",
            ExportFormat::OpenScheduling => "Screenplay_Schedule.xml",
            ExportFormat::StudioBinder => "Screenplay.sbx",
            ExportFormat::RichText => "Screenplay.rtf",
            ExportFormat::Scrivener => "Screenplay_Scrivener_Split.rtf",
            ExportFormat::Trelby => "Screenplay.trelby",
            ExportFormat::UnformattedText => "Screenplay_Plain.txt",
            ExportFormat::OpenScreenplay => "Screenplay_OSF.xml",
            ExportFormat::OpenDocumentText => "Screenplay.odt",
            ExportFormat::Pdf => "Screenplay.pdf",
            ExportFormat::Png => "Screenplay_Page.png",
            ExportFormat::Cbz => "Screenplay.cbz",
            ExportFormat::SubRip => "Subtitles.srt",
            ExportFormat::WebVtt => "Subtitles.vtt",
            ExportFormat::AdvancedSubStationAlpha => "Subtitles.ass",
            ExportFormat::SubStationAlpha => "Subtitles.ssa",
            ExportFormat::ZipWebp => "Screenplay_Pages_WebP.zip",
            ExportFormat::ZipPng => "Screenplay_Pages_PNG.zip",
            ExportFormat::ZipJpeg => "Screenplay_Pages_JPG.zip",
            ExportFormat::ZipSvg => "Screenplay_Pages_SVG.zip",
            ExportFormat::ScrupulousStudio => "Screenplay.scrupulous",
        }
    }

    /// Returns the image format for page-image ZIP exports.
    pub fn page_image_archive_format(self) -> Option<page_images_zip::PageImageFormat> {
        match self {
            ExportFormat::ZipWebp => Some(page_images_zip::PageImageFormat::Webp),
            ExportFormat::ZipPng => Some(page_images_zip::PageImageFormat::Png),
            ExportFormat::ZipJpeg => Some(page_images_zip::PageImageFormat::Jpeg),
            _ => None,
        }
    }
}

/// Optional controls for export. Most affect a temporary document before encoding. Text
/// line endings and the UTF-8 BOM are applied to the finished byte stream.
/// [`Self::for_format`] supplies the controls and defaults exposed for a format/document pair.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentExportOptions {
    pub apply_smart_apostrophes: Option<bool>,
    pub include_title_page: Option<bool>,
    pub include_notes: Option<bool>,
    pub include_scene_numbers: Option<bool>,
    pub preserve_inline_formatting: Option<bool>,
    pub include_outline_elements: Option<bool>,
    pub preserve_page_breaks: Option<bool>,
    /// Recalculate the page labels and eighths stored in FDX scene properties.
    pub recalculate_fdx_scenes: Option<bool>,
    pub include_navigation_links: Option<bool>,
    pub paper_size: Option<Paper>,
    pub chapters_start_new_page: Option<bool>,
    pub scrivener_split_at_scene_headings: Option<bool>,
    /// Include notes marked resolved when notes are exported.
    pub include_resolved_notes: Option<bool>,
    /// Keep scenes marked omitted in the exported screenplay.
    pub include_omitted_scenes: Option<bool>,
    /// Export formatted screenplay text using the paginated page grid.
    pub page_layout_text: Option<bool>,
    /// Text-file newline convention, for formats that serialize as UTF-8 text.
    pub text_line_ending: Option<ExportLineEnding>,
    /// Prefix textual exports with a UTF-8 byte-order mark.
    pub utf8_bom: Option<bool>,
}

impl DocumentExportOptions {
    /// Builds the controls supported by this format/document pair; `None` means the option
    /// should not be shown because the target format has no reliable representation for it.
    pub fn for_format(format: ExportFormat, document: &Document) -> Self {
        use ExportFormat::*;
        let novel = document.kind.is_novel();
        let screenplay = document.kind.is_screenplay();
        let has_title_page_option = match format {
            FadeIn | FinalDraft | FinalDraft11 | FinalDraft12 | FinalDraft13 | FinalDraftNative
            | FinalDraft12Native | FinalDraft13Native | Fountain | SimplifiedFountain | Scruple
            | Highland | Html | Typst | Docx | AbiWord | OpenDocumentText | RichText
            | Scrivener | Latex | AsciiDoc | Markdown | ScrupulousStudio | WriterDuet => true,
            Ebook => true,
            FormattedText | UnformattedText => true,
            _ => false,
        };
        let has_scene_numbers = screenplay
            && matches!(
                format,
                FadeIn
                    | FinalDraft
                    | FinalDraft11
                    | FinalDraft12
                    | FinalDraft13
                    | FinalDraftNative
                    | FinalDraft12Native
                    | FinalDraft13Native
                    | Fountain
                    | SimplifiedFountain
                    | Scruple
                    | Highland
                    | Html
                    | Dita
                    | Latex
                    | Typst
                    | AsciiDoc
                    | RichText
                    | Scrivener
                    | AvidScript
                    | FormattedText
                    | UnformattedText
                    | OpenScreenplay
                    | StudioBinder
            );
        let has_outline = matches!(
            format,
            AvidScript
                | Ebook
                | Fb2
                | FadeIn
                | FinalDraft
                | FinalDraft11
                | FinalDraft12
                | FinalDraft13
                | FinalDraftNative
                | FinalDraft12Native
                | FinalDraft13Native
                | Fountain
                | SimplifiedFountain
                | Scruple
                | Highland
                | Html
                | Dita
                | Latex
                | Typst
                | AsciiDoc
                | Markdown
                | Docx
                | OpenDocumentText
                | Scrivener
                | StudioBinder
                | Trelby
                | WriterDuet
                | OpenScreenplay
                | ScrupulousStudio
                | AbiWord
        );
        let has_page_breaks = matches!(
            format,
            FadeIn
                | FinalDraft
                | FinalDraft11
                | FinalDraft12
                | FinalDraft13
                | FinalDraftNative
                | FinalDraft12Native
                | FinalDraft13Native
                | Fountain
                | SimplifiedFountain
                | Scruple
                | Highland
                | FormattedText
                | AvidScript
                | Html
                | Dita
                | Latex
                | Typst
                | AsciiDoc
                | Markdown
                | Docx
                | OpenDocumentText
                | RichText
                | Scrivener
                | OpenScreenplay
                | StudioBinder
                | WriterDuet
                | ScrupulousStudio
                | AbiWord
                | UnformattedText
                | Fb2
        );
        let has_chapter_page_control = novel
            && matches!(
                format,
                Ebook
                    | Html
                    | Typst
                    | Docx
                    | AbiWord
                    | OpenDocumentText
                    | RichText
                    | Scrivener
                    | ScrupulousStudio
            );
        let has_paper_size_control = (format == FormattedText && !novel)
            || matches!(
                format,
                FadeIn
                    | FinalDraft
                    | FinalDraft11
                    | FinalDraft12
                    | FinalDraft13
                    | FinalDraftNative
                    | FinalDraft12Native
                    | FinalDraft13Native
                    | Html
                    | Latex
                    | Typst
                    | Docx
                    | AbiWord
                    | OpenDocumentText
                    | RichText
                    | Scrivener
                    | Trelby
                    | ScrupulousStudio
            );
        let supports_text_options = format.supports_text_export_options();
        // Only these formats have a supported attached-note mapping; other text exports can
        // include notes as a labeled appendix if the user selects that option.
        let native_notes = matches!(
            format,
            FadeIn
                | FinalDraft
                | FinalDraft11
                | FinalDraft12
                | FinalDraft13
                | FinalDraftNative
                | FinalDraft12Native
                | FinalDraft13Native
                | Fountain
                | SimplifiedFountain
                | Highland
        );

        Self {
            apply_smart_apostrophes: Some(document.writer_preferences.smart_quotes),
            include_title_page: has_title_page_option.then_some(if format == Ebook && !novel {
                true
            } else {
                document.include_title_page
            }),
            include_notes: Some(native_notes || format == ScrupulousStudio),
            // These formats can carry an explicit scene number with its display turned off.
            include_scene_numbers: has_scene_numbers.then_some(
                document.show_scene_numbers
                    || (format.is_fdx()
                        || matches!(format, Fountain | SimplifiedFountain | Scruple | Highland))
                        && document.paragraphs.iter().any(|p| p.scene_number.is_some()),
            ),
            preserve_inline_formatting: (!matches!(
                format,
                AvidScript | FormattedText | OpenScheduling | StudioBinder | UnformattedText
            ))
            .then_some(true),
            include_outline_elements: has_outline.then_some(true),
            preserve_page_breaks: has_page_breaks.then_some(true),
            recalculate_fdx_scenes: format.is_fdx().then_some(false),
            include_navigation_links: matches!(format, Ebook | Html).then_some(true),
            paper_size: has_paper_size_control.then_some(document.paper),
            chapters_start_new_page: has_chapter_page_control.then(|| {
                document
                    .element_definitions
                    .iter()
                    .find(|definition| definition.name == "Chapter Title")
                    .is_none_or(|definition| definition.start_new_page)
            }),
            scrivener_split_at_scene_headings: (format == Scrivener).then_some(true),
            include_resolved_notes: Some(true),
            include_omitted_scenes: screenplay.then_some(true),
            page_layout_text: (format == FormattedText && screenplay).then_some(false),
            text_line_ending: supports_text_options.then_some(ExportLineEnding::Lf),
            utf8_bom: supports_text_options.then_some(false),
        }
    }
}

pub const ALL_SUPPORTED_EXTENSIONS: &[&str] = &[
    "scrupulous",
    "scrupulous-deck",
    "scrupulous-board",
    "scrupulous-subs",
    "scrupulous-project",
    "fadein",
    "fdx",
    "fdr",
    "fountain",
    "scrupule",
    "adoc",
    "asciidoc",
    "org",
    "rst",
    "tex",
    "md",
    "markdown",
    "trelby",
    "txt",
    "html",
    "dita",
    "ditamap",
    "htm",
    "xhtml",
    "shtml",
    "mhtml",
    "mht",
    "rtf",
    "docx",
    "abw",
    "odt",
    "sbx",
    "astx",
    "celtx",
    "cxscript",
    "epub",
    "fb2",
    "highland",
    "wdz",
    "pdf",
    "png",
    "cbz",
    "xml",
    "scriv",
    "srt",
    "vtt",
    "ass",
    "ssa",
    "sub",
    "json",
    "sami",
    "smi",
    "sbv",
    "ttml",
    "dfxp",
    "lrc",
    "mpl2",
    "scc",
    "stl",
    "rt",
    "qtxt",
    "aqt",
    "pjs",
    "vplayer",
    "dks",
    "ttxt",
    "tts",
    "scr",
    "ultrastar",
    "subviewer",
    "mpsub",
    "pac",
    "rac",
];

/// Whether the extension is already handled by a concrete Scrupulous import path.
pub fn is_supported_input_extension(extension: &str) -> bool {
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "scrupulous-recovery" | "scrupulous-project-recovery"
    ) || ALL_SUPPORTED_EXTENSIONS
        .iter()
        .any(|supported| supported.eq_ignore_ascii_case(extension))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AdaptiveImportStage {
    CheckingSignatures,
    CheckingDocumentText,
    CheckingMarkupText,
    CheckingScreenplayText,
    CheckingTimedText,
    ImportingDetectedFormat,
    ScanningImagePages,
}

impl AdaptiveImportStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::CheckingSignatures => "Checking file signatures",
            Self::CheckingDocumentText => "Checking document structure",
            Self::CheckingMarkupText => "Checking markup structure",
            Self::CheckingScreenplayText => "Checking screenplay structure",
            Self::CheckingTimedText => "Checking timed text",
            Self::ImportingDetectedFormat => "Importing detected content",
            Self::ScanningImagePages => "Recognizing pages in image archive",
        }
    }
}

/// An import choice from the UI or API. Some choices cover a family of formats, such as
/// `SubRip` for timed-text subtitles. Others select workflows, such as `AnySupported` for detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImportFormat {
    Celtx,
    Epub,
    Fb2,
    FadeIn,
    FinalDraft,
    FormattedText,
    Fountain,
    Scruple,
    Highland,
    WriterDuet,
    Html,
    Dita,
    Markdown,
    AsciiDoc,
    Org,
    ReStructuredText,
    Latex,
    Docx,
    AbiWord,
    OpenDocumentText,
    RichText,
    Pdf,
    Png,
    Cbz,
    Debugging,
    PdfDebugBundle,
    Scrivener,
    SubRip,
    StudioBinder,
    Trelby,
    UnformattedText,
    OpenScreenplay,
    AdobeStory,
    AnySupported,
}

impl ImportFormat {
    /// Import formats grouped for the File > Import menus.
    pub const GROUPS: &'static [(&'static str, &'static [ImportFormat])] = &[
        (
            "Screenplay software",
            &[
                ImportFormat::FinalDraft,
                ImportFormat::WriterDuet,
                ImportFormat::FadeIn,
                ImportFormat::Celtx,
                ImportFormat::Highland,
                ImportFormat::Scrivener,
                ImportFormat::StudioBinder,
                ImportFormat::Trelby,
                ImportFormat::AdobeStory,
            ],
        ),
        (
            "Documents and ebooks",
            &[
                ImportFormat::Pdf,
                ImportFormat::Docx,
                ImportFormat::Epub,
                ImportFormat::Fb2,
                ImportFormat::OpenDocumentText,
                ImportFormat::RichText,
                ImportFormat::Png,
                ImportFormat::Cbz,
                ImportFormat::AbiWord,
            ],
        ),
        (
            "Text and interchange",
            &[
                ImportFormat::Fountain,
                ImportFormat::Scruple,
                ImportFormat::Markdown,
                ImportFormat::AsciiDoc,
                ImportFormat::Org,
                ImportFormat::ReStructuredText,
                ImportFormat::Latex,
                ImportFormat::UnformattedText,
                ImportFormat::FormattedText,
                ImportFormat::Html,
                ImportFormat::Dita,
                ImportFormat::OpenScreenplay,
            ],
        ),
        ("Video and subtitles", &[ImportFormat::SubRip]),
        (
            "PDF tools",
            &[ImportFormat::Debugging, ImportFormat::PdfDebugBundle],
        ),
    ];

    pub const ALL: &'static [ImportFormat] = &[
        ImportFormat::Celtx,
        ImportFormat::Epub,
        ImportFormat::Fb2,
        ImportFormat::FadeIn,
        ImportFormat::FinalDraft,
        ImportFormat::FormattedText,
        ImportFormat::Fountain,
        ImportFormat::Scruple,
        ImportFormat::Highland,
        ImportFormat::WriterDuet,
        ImportFormat::Html,
        ImportFormat::Dita,
        ImportFormat::Markdown,
        ImportFormat::AsciiDoc,
        ImportFormat::Org,
        ImportFormat::ReStructuredText,
        ImportFormat::Latex,
        ImportFormat::Docx,
        ImportFormat::AbiWord,
        ImportFormat::OpenDocumentText,
        ImportFormat::RichText,
        ImportFormat::Pdf,
        ImportFormat::Png,
        ImportFormat::Cbz,
        ImportFormat::Debugging,
        ImportFormat::PdfDebugBundle,
        ImportFormat::Scrivener,
        ImportFormat::SubRip,
        ImportFormat::StudioBinder,
        ImportFormat::Trelby,
        ImportFormat::UnformattedText,
        ImportFormat::OpenScreenplay,
        ImportFormat::AdobeStory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ImportFormat::Celtx => "Celtx (.celtx)",
            ImportFormat::Epub => "EPUB Ebook (.epub)",
            ImportFormat::Fb2 => "FictionBook 2 (.fb2)",
            ImportFormat::FadeIn => "Fade In Pro (.fadein)",
            ImportFormat::FinalDraft => "Final Draft (.fdx)",
            ImportFormat::FormattedText => "Formatted Text (.txt)",
            ImportFormat::Fountain => "Fountain (.fountain)",
            ImportFormat::Scruple => "Scruple Modern Screenplay (.scrupule)",
            ImportFormat::Highland => "Highland (.highland)",
            ImportFormat::WriterDuet => "WriterDuet (.wdz)",
            ImportFormat::Html => "HTML (.html)",
            ImportFormat::Dita => "DITA Topic or Map (.dita, .ditamap)",
            ImportFormat::Markdown => "Markdown (.md, .markdown)",
            ImportFormat::AsciiDoc => "AsciiDoc (.adoc, .asciidoc)",
            ImportFormat::Org => "Org-mode (.org)",
            ImportFormat::ReStructuredText => "reStructuredText (.rst)",
            ImportFormat::Latex => "LaTeX (.tex)",
            ImportFormat::Docx => "Microsoft Word (.docx)",
            ImportFormat::AbiWord => "AbiWord (.abw)",
            ImportFormat::OpenDocumentText => "LibreOffice Writer (.odt)",
            ImportFormat::RichText => "Rich Text Format (.rtf)",
            ImportFormat::Pdf => "Screenplay PDF (.pdf)",
            ImportFormat::Png => "Screenplay PNG image (.png)",
            ImportFormat::Cbz => "Comic Book Archive (.cbz)",
            ImportFormat::Debugging => "Debugging...",
            ImportFormat::PdfDebugBundle => "PDF Import Debug Bundle (.jsonl)",
            ImportFormat::Scrivener => "Scrivener (.scriv)",
            ImportFormat::SubRip => "Timed Text Subtitles (SRT, VTT, ASS, and more)",
            ImportFormat::StudioBinder => "StudioBinder (.sbx)",
            ImportFormat::Trelby => "Trelby (.trelby)",
            ImportFormat::UnformattedText => "Unformatted Text (.txt)",
            ImportFormat::OpenScreenplay => "XML (Open Screenplay Format) (.xml)",
            ImportFormat::AdobeStory => "Adobe Story (.astx)",
            ImportFormat::AnySupported => "Any Supported Document...",
        }
    }

    /// Returns chooser suffixes, not a complete parser signature. Shared extensions such as
    /// `.txt`, `.rtf`, and `.xml` still need structural detection after the user picks a file.
    pub fn filter_extensions(self) -> &'static [&'static str] {
        match self {
            ImportFormat::Celtx => &["celtx", "cxscript"],
            ImportFormat::Epub => &["epub"],
            ImportFormat::Fb2 => &["fb2"],
            ImportFormat::FadeIn => &["fadein"],
            ImportFormat::FinalDraft => &["fdx", "fdr"],
            ImportFormat::FormattedText => &["txt"],
            ImportFormat::Fountain => &["fountain"],
            ImportFormat::Scruple => &["scrupule"],
            ImportFormat::Highland => &["highland"],
            ImportFormat::WriterDuet => &["wdz"],
            ImportFormat::Html => &["html", "htm", "xhtml", "shtml", "mhtml", "mht"],
            ImportFormat::Dita => &["dita", "ditamap"],
            ImportFormat::Markdown => &["md", "markdown"],
            ImportFormat::AsciiDoc => &["adoc", "asciidoc"],
            ImportFormat::Org => &["org"],
            ImportFormat::ReStructuredText => &["rst"],
            ImportFormat::Latex => &["tex"],
            ImportFormat::Docx => &["docx"],
            ImportFormat::AbiWord => &["abw"],
            ImportFormat::OpenDocumentText => &["odt"],
            ImportFormat::RichText => &["rtf"],
            ImportFormat::Pdf => &["pdf"],
            ImportFormat::Png => &["png"],
            ImportFormat::Cbz => &["cbz"],
            ImportFormat::Debugging => &["pdf"],
            ImportFormat::PdfDebugBundle => &["jsonl", "json"],
            ImportFormat::Scrivener => &["scriv", "rtf"],
            ImportFormat::SubRip => subtitle::SUPPORTED_TEXT_EXTENSIONS,
            ImportFormat::StudioBinder => &["sbx"],
            ImportFormat::Trelby => &["trelby"],
            ImportFormat::UnformattedText => &["txt"],
            ImportFormat::OpenScreenplay => &["xml"],
            ImportFormat::AdobeStory => &["astx"],
            ImportFormat::AnySupported => ALL_SUPPORTED_EXTENSIONS,
        }
    }

    /// The concrete export format corresponding to this import option, when one exists.
    /// `AnySupported`, `Debugging`, and `PdfDebugBundle` are import-only workflows/formats.
    /// This mapping identifies a related export. For example, Scrivener project imports map
    /// to split-ready RTF, and several subtitle inputs map to SubRip.
    pub const fn export_format(self) -> Option<ExportFormat> {
        Some(match self {
            ImportFormat::AdobeStory => ExportFormat::AdobeStory,
            ImportFormat::Celtx => ExportFormat::Celtx,
            ImportFormat::Epub => ExportFormat::Ebook,
            ImportFormat::Fb2 => ExportFormat::Fb2,
            ImportFormat::FadeIn => ExportFormat::FadeIn,
            ImportFormat::FinalDraft => ExportFormat::FinalDraft,
            ImportFormat::FormattedText => ExportFormat::FormattedText,
            ImportFormat::Fountain => ExportFormat::Fountain,
            ImportFormat::Scruple => ExportFormat::Scruple,
            ImportFormat::Highland => ExportFormat::Highland,
            ImportFormat::WriterDuet => ExportFormat::WriterDuet,
            ImportFormat::Html => ExportFormat::Html,
            ImportFormat::Dita => ExportFormat::Dita,
            ImportFormat::Markdown => ExportFormat::Markdown,
            ImportFormat::AsciiDoc => ExportFormat::AsciiDoc,
            ImportFormat::Org => ExportFormat::Org,
            ImportFormat::ReStructuredText => ExportFormat::ReStructuredText,
            ImportFormat::Latex => ExportFormat::Latex,
            ImportFormat::Docx => ExportFormat::Docx,
            ImportFormat::AbiWord => ExportFormat::AbiWord,
            ImportFormat::OpenDocumentText => ExportFormat::OpenDocumentText,
            ImportFormat::RichText => ExportFormat::RichText,
            ImportFormat::Pdf => ExportFormat::Pdf,
            ImportFormat::Png => ExportFormat::Png,
            ImportFormat::Cbz => ExportFormat::Cbz,
            ImportFormat::SubRip => ExportFormat::SubRip,
            ImportFormat::Scrivener => ExportFormat::Scrivener,
            ImportFormat::StudioBinder => ExportFormat::StudioBinder,
            ImportFormat::Trelby => ExportFormat::Trelby,
            ImportFormat::UnformattedText => ExportFormat::UnformattedText,
            ImportFormat::OpenScreenplay => ExportFormat::OpenScreenplay,
            ImportFormat::AnySupported | ImportFormat::Debugging | ImportFormat::PdfDebugBundle => {
                return None;
            }
        })
    }
}

fn decode_utf16_le(bytes: &[u8]) -> String {
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    char::decode_utf16(u16s)
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    char::decode_utf16(u16s)
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Decodes raw text bytes into a String with universal encoding detection:
/// 1. UTF-8 BOM (`0xEF, 0xBB, 0xBF`) is stripped and remaining bytes decoded as UTF-8.
/// 2. UTF-16 LE BOM (`0xFF, 0xFE`) is decoded as UTF-16 LE.
/// 3. UTF-16 BE BOM (`0xFE, 0xFF`) is decoded as UTF-16 BE.
/// 4. Heuristic UTF-16 LE/BE without BOM (alternating ASCII null bytes).
/// 5. Valid UTF-8 without BOM.
/// 6. Fallback to Windows-1252 / ISO-8859-1 (via `html::windows_1252`), preserving smart quotes, dashes, and accented characters.
pub fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        let body = &bytes[3..];
        if let Ok(s) = std::str::from_utf8(body) {
            return s.to_string();
        }
        return String::from_utf8_lossy(body).into_owned();
    }
    if bytes.starts_with(&[0xff, 0xfe]) {
        return decode_utf16_le(&bytes[2..]);
    }
    if bytes.starts_with(&[0xfe, 0xff]) {
        return decode_utf16_be(&bytes[2..]);
    }
    // Heuristic UTF-16 detection without BOM
    if bytes.len() >= 4 && bytes.len() % 2 == 0 {
        if bytes[1] == 0 && bytes[3] == 0 {
            let s = decode_utf16_le(bytes);
            if s.chars()
                .take(200)
                .all(|c| !c.is_control() || c == '\n' || c == '\r' || c == '\t')
            {
                return s;
            }
        } else if bytes[0] == 0 && bytes[2] == 0 {
            let s = decode_utf16_be(bytes);
            if s.chars()
                .take(200)
                .all(|c| !c.is_control() || c == '\n' || c == '\r' || c == '\t')
            {
                return s;
            }
        }
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    // Fallback: Windows-1252 / ISO-8859-1 mapping
    bytes.iter().map(|&b| html::windows_1252(b)).collect()
}

/// Sniffs the format of arbitrary file bytes and decodes it into a `Document`.
/// Used as universal format detection and as fallback when an extension is missing or misleading.
pub fn sniff_and_decode(bytes: &[u8], path_hint: Option<&Path>) -> Result<Document> {
    let mut trace = ImportTrace::default();
    let mut document = sniff_document_traced(bytes, path_hint, &mut trace)?;
    if let Some(path) = path_hint {
        markup::set_include_directory(&mut document, path);
    }
    finish_import_selected(document, bytes, trace.selected)
}

fn read_markdown_or_detected_fountain(
    source: &str,
    fountain_hint: bool,
    markdown_basis: import_probe::ImportBasis,
    trace: &mut ImportTrace<'_>,
) -> Result<Document> {
    if fountain_hint {
        trace.attempt(Extension, ImportFormat::Fountain, fountain::read(source))
    } else if matches!(
        fountain::detect_import(source).application,
        fountain::FountainApplication::Beat | fountain::FountainApplication::Obsidian
    ) {
        trace.attempt(Content, ImportFormat::Fountain, fountain::read(source))
    } else {
        trace.attempt(
            markdown_basis,
            ImportFormat::Markdown,
            markdown::read(source),
        )
    }
}

fn sniff_document(bytes: &[u8], path_hint: Option<&Path>) -> Result<Document> {
    sniff_document_traced(bytes, path_hint, &mut ImportTrace::default())
}

fn sniff_document_traced(
    bytes: &[u8],
    path_hint: Option<&Path>,
    trace: &mut ImportTrace<'_>,
) -> Result<Document> {
    // Prefer unambiguous signatures first. The path hint is still useful for formats
    // such as CBZ and plain text whose bytes do not identify a unique container.
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return trace.attempt(Content, NativeAdapter, decode_native_document(bytes));
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut document = trace.attempt(Content, ImportFormat::Png, png_import::read(bytes))?;
        if document.title_page.title.trim().is_empty() {
            set_import_title_from_path(&mut document, path_hint);
        }
        return Ok(document);
    }
    if path_hint.is_some_and(|path| extension(path) == "cbz") {
        let mut document = trace.attempt(Extension, ImportFormat::Cbz, cbz_import::read(bytes))?;
        if document.title_page.title.trim().is_empty() {
            set_import_title_from_path(&mut document, path_hint);
        }
        return Ok(document);
    }
    if path_hint.is_some_and(|path| extension(path) == "fb2") {
        let mut document = trace.attempt(Extension, ImportFormat::Fb2, fb2::read(bytes))?;
        if matches!(document.title_page.title.trim(), "" | "Untitled Novel") {
            set_import_title_from_path(&mut document, path_hint);
        }
        return Ok(document);
    }
    let is_pdf =
        bytes.starts_with(b"%PDF") || path_hint.is_some_and(|path| extension(path) == "pdf");
    let is_png = bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || path_hint.is_some_and(|path| extension(path) == "png");
    let max_bytes = if is_pdf || is_png {
        MAX_PDF_IMPORT_BYTES
    } else {
        MAX_FILE_BYTES
    };
    if bytes.len() > max_bytes {
        return Err(Error::Invalid(format!(
            "File exceeds {} MiB limit",
            max_bytes / (1024 * 1024)
        )));
    }
    if bytes.is_empty() {
        return Ok(Document::default());
    }

    let leading_text = decode_text(bytes);
    if scruple::looks_like(&leading_text) {
        return trace.attempt(Content, ImportFormat::Scruple, scruple::read(&leading_text));
    }
    if leading_text
        .trim_start_matches('\u{feff}')
        .to_ascii_lowercase()
        .contains("<fictionbook")
    {
        if let Ok(document) = trace.attempt(Content, ImportFormat::Fb2, fb2::read(bytes)) {
            return Ok(document);
        }
    }

    if bytes.starts_with(b"PK\x03\x04") {
        if path_hint.is_some_and(|path| extension(path) == "epub") {
            return trace.attempt(Extension, ImportFormat::Epub, epub::read(bytes));
        }
        let entries = zip::unpack_selected(bytes, MAX_FILE_BYTES, MAX_FILE_BYTES, |path| {
            path == "mimetype"
        });
        if entries.is_ok_and(|entries| {
            zip::find_entry(&entries, "mimetype")
                .is_some_and(|value| decode_text(value).trim() == "application/epub+zip")
        }) {
            return trace.attempt(Content, ImportFormat::Epub, epub::read(bytes));
        }
    }

    if let Some(path) = path_hint {
        let ext = extension(path);
        if matches!(ext.as_str(), "adoc" | "asciidoc") {
            return trace.attempt(
                Extension,
                ImportFormat::AsciiDoc,
                asciidoc_import::read(&decode_text(bytes)),
            );
        }
        if ext == "org" {
            return trace.attempt(Extension, ImportFormat::Org, org::read(&decode_text(bytes)));
        }
        if ext == "rst" {
            return trace.attempt(
                Extension,
                ImportFormat::ReStructuredText,
                rst::read(&decode_text(bytes)),
            );
        }
        if ext == "tex" {
            return trace.attempt(
                Extension,
                ImportFormat::Latex,
                latex_import::read(&decode_text(bytes)),
            );
        }
        if matches!(ext.as_str(), "docx" | "odt") && bytes.starts_with(b"PK\x03\x04") {
            let opened = if ext == "odt" {
                trace.attempt(Extension, ImportFormat::OpenDocumentText, odt::read(bytes))
            } else {
                trace.attempt(Extension, ImportFormat::Docx, docx::read(bytes))
            };
            if let Ok(doc) = opened {
                doc.validate()?;
                return Ok(doc);
            }
        }
    }

    // 1. ZIP Containers (PK\x03\x04)
    if bytes.starts_with(b"PK\x03\x04") {
        let paths = zip::list_entry_paths(bytes).unwrap_or_default();
        // The ZIP signature identifies the container. Entry names identify common packages
        // without inflating attachments. Check for a Highland bundle before a generic probe
        // can mistake one of its attached scripts for the primary document.
        if highland::is_bundle(&paths) {
            return trace.attempt(Content, ImportFormat::Highland, highland::read(bytes));
        }
        if paths
            .iter()
            .any(|path| path.to_ascii_lowercase().ends_with("word/document.xml"))
        {
            let doc = trace.attempt(Content, ImportFormat::Docx, docx::read(bytes))?;
            doc.validate()?;
            return Ok(doc);
        }
        if paths.iter().any(|path| fadein::is_document_xml(path))
            && let Ok(doc) = trace.attempt(Content, ImportFormat::FadeIn, fadein::read(bytes))
        {
            return Ok(doc);
        }
        if paths.iter().any(|path| {
            path.eq_ignore_ascii_case("script.json")
                || path.to_ascii_lowercase().ends_with("/script.json")
        }) && let Ok(doc) =
            trace.attempt(Content, ImportFormat::WriterDuet, writerduet::read(bytes))
        {
            doc.validate()?;
            return Ok(doc);
        }
        // Legacy archives can carry their script under varying paths, so this fallback
        // inflates entries within an explicit budget. Probing manifests and selecting only
        // candidate document parts here would reduce work on asset-heavy archives.
        if let Ok(entries) =
            zip::unpack_selected(bytes, MAX_FILE_BYTES * 4, MAX_FILE_BYTES * 4, |_| true)
        {
            if zip::find_entry(&entries, "mimetype").is_some_and(|value| {
                matches!(
                    decode_text(value).trim(),
                    "application/vnd.oasis.opendocument.text"
                        | "application/vnd.oasis.opendocument.text-template"
                        | "application/vnd.oasis.opendocument.text-master"
                )
            }) {
                if let Ok(doc) =
                    trace.attempt(Content, ImportFormat::OpenDocumentText, odt::read(bytes))
                {
                    doc.validate()?;
                    return Ok(doc);
                }
            }
            // Check Word .docx
            if zip::find_entry_matching(&entries, |p| p.ends_with("word/document.xml")).is_some() {
                if let Ok(doc) = trace.attempt(Content, ImportFormat::Docx, docx::read(bytes)) {
                    doc.validate()?;
                    return Ok(doc);
                }
            }
            // Check StudioBinder .sbx
            if zip::find_entry_matching(&entries, |p| {
                p.ends_with("script.json") || p.ends_with(".sbx")
            })
            .is_some()
            {
                if let Ok(doc) = trace.attempt(
                    Content,
                    ImportFormat::StudioBinder,
                    studiobinder::read(bytes),
                ) {
                    doc.validate()?;
                    return Ok(doc);
                }
            }
            // Check embedded FDX
            if let Some(entry) = zip::find_entry_matching(&entries, |p| p.ends_with(".fdx")) {
                if let Ok(imported) = trace.attempt(
                    Content,
                    ImportFormat::FinalDraft,
                    fdx::read_bytes(&entry.data),
                ) {
                    let doc = imported.document;
                    doc.validate()?;
                    return Ok(doc);
                }
            }
            // Check Scrivener
            if zip::find_entry_matching(&entries, |p| {
                p.ends_with(".scrivx") || p.contains("Files/Data/") || p.contains("Files/Docs/")
            })
            .is_some()
            {
                if let Ok(doc) = trace.attempt(
                    Content,
                    ImportFormat::Scrivener,
                    scrivener::read_bytes(bytes),
                ) {
                    doc.validate()?;
                    return Ok(doc);
                }
            }
            // Check Highland / Fountain zip
            if let Ok(doc) = trace.attempt(Fallback, ImportFormat::Highland, highland::read(bytes))
            {
                doc.validate()?;
                return Ok(doc);
            }
            // Check Celtx
            if let Ok(doc) = trace.attempt(Fallback, ImportFormat::Celtx, celtx::read(bytes)) {
                doc.validate()?;
                return Ok(doc);
            }
            // Check Adobe Story
            if let Ok(doc) =
                trace.attempt(Fallback, ImportFormat::AdobeStory, adobe_story::read(bytes))
            {
                doc.validate()?;
                return Ok(doc);
            }
            // Check any .fountain or .txt in zip
            if let Some(entry) = zip::find_entry_matching(&entries, |p| {
                p.ends_with(".fountain") || p.ends_with(".txt")
            }) {
                let text = decode_text(&entry.data);
                if let Ok(doc) =
                    trace.attempt(Content, ImportFormat::Fountain, fountain::read(&text))
                {
                    doc.validate()?;
                    return Ok(doc);
                }
            }
        }
        return Err(Error::Invalid("Unrecognized zip archive format".into()));
    }

    // 2. PDF Documents (%PDF-)
    if bytes.starts_with(b"%PDF-") {
        let doc = trace.attempt(Content, ImportFormat::Pdf, pdf_import::read(bytes))?;
        doc.validate()?;
        return Ok(doc);
    }

    // 3. RTF Documents
    if bytes.starts_with(b"{\\rtf") || bytes.starts_with(b"\xef\xbb\xbf{\\rtf") {
        let doc = trace.attempt(Content, ImportFormat::RichText, rtf::read_bytes(bytes))?;
        doc.validate()?;
        return Ok(doc);
    }

    if let Some(ext) = path_hint
        .map(extension)
        .filter(|ext| subtitle::is_supported_extension(ext))
    {
        match trace.attempt(
            Extension,
            ImportFormat::SubRip,
            subtitle::read_bytes_with_extension(bytes, &ext),
        ) {
            Ok(mut doc) => {
                set_import_title_from_path(&mut doc, path_hint);
                doc.validate()?;
                return Ok(doc);
            }
            Err(_) if matches!(ext.as_str(), "xml" | "json" | "txt") => {}
            Err(error) => return Err(error),
        }
    }

    let universal_text = decode_text(bytes);
    if path_hint.is_some_and(|path| matches!(extension(path).as_str(), "adoc" | "asciidoc")) {
        return trace.attempt(
            Extension,
            ImportFormat::AsciiDoc,
            asciidoc_import::read(&universal_text),
        );
    }
    if path_hint.is_some_and(|path| extension(path) == "org") {
        return trace.attempt(Extension, ImportFormat::Org, org::read(&universal_text));
    }
    if path_hint.is_some_and(|path| extension(path) == "rst") {
        return trace.attempt(
            Extension,
            ImportFormat::ReStructuredText,
            rst::read(&universal_text),
        );
    }
    if path_hint.is_some_and(|path| extension(path) == "tex") {
        return trace.attempt(
            Extension,
            ImportFormat::Latex,
            latex_import::read(&universal_text),
        );
    }
    if looks_like_latex(&universal_text) {
        return trace.attempt(
            Content,
            ImportFormat::Latex,
            latex_import::read(&universal_text),
        );
    }
    if looks_like_asciidoc(&universal_text) {
        return trace.attempt(
            Content,
            ImportFormat::AsciiDoc,
            asciidoc_import::read(&universal_text),
        );
    }
    if looks_like_org(&universal_text) {
        return trace.attempt(Content, ImportFormat::Org, org::read(&universal_text));
    }
    if looks_like_rst(&universal_text) {
        return trace.attempt(
            Content,
            ImportFormat::ReStructuredText,
            rst::read(&universal_text),
        );
    }
    if fadein::looks_like_xml(&universal_text) {
        return trace.attempt(
            Content,
            ImportFormat::FadeIn,
            fadein::read_xml(&universal_text),
        );
    }
    if dita::looks_like_dita(&universal_text) {
        return trace.attempt(Content, ImportFormat::Dita, dita::read(&universal_text));
    }
    if subtitle::looks_like(&universal_text) {
        let mut doc = trace.attempt(
            Content,
            ImportFormat::SubRip,
            subtitle::read(&universal_text),
        )?;
        set_import_title_from_path(&mut doc, path_hint);
        doc.validate()?;
        return Ok(doc);
    }

    // AbiWord AWML can contain HTML-like table tags, so identify its document root before the
    // broader HTML signature checks below.
    let abiword_probe = universal_text
        .chars()
        .take(4096)
        .collect::<String>()
        .to_ascii_lowercase();
    if abiword_probe.contains("<abiword") || abiword_probe.contains("application/x-abiword") {
        let doc = trace.attempt(
            Content,
            ImportFormat::AbiWord,
            abiword::read(&universal_text),
        )?;
        doc.validate()?;
        return Ok(doc);
    }

    // 4. HTML signatures
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        if let Ok(doc) = trace.attempt(Fallback, ImportFormat::Html, html::read_bytes(bytes)) {
            doc.validate()?;
            return Ok(doc);
        }
    }
    let html_prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_ascii_lowercase();
    if html_prefix.contains("<html")
        || html_prefix.contains("<!doctype html")
        || html_prefix.contains("<body")
        || html_prefix.contains("<pre")
        || html_prefix.contains("<table")
        || html_prefix.contains("<center")
        || html_prefix.contains("divtype")
        || html_prefix.contains("data-element=")
        || (html_prefix.contains("mime-version:") && html_prefix.contains("text/html"))
    {
        if let Ok(doc) = trace.attempt(Content, ImportFormat::Html, html::read_bytes(bytes)) {
            doc.validate()?;
            return Ok(doc);
        }
    }

    if path_hint
        .map(extension)
        .is_some_and(|ext| matches!(ext.as_str(), "md" | "markdown"))
    {
        let doc = trace.attempt(
            Extension,
            ImportFormat::Markdown,
            markdown::read(&decode_text(bytes)),
        )?;
        doc.validate()?;
        return Ok(doc);
    }
    // 5. Universal text decoding. Text files share weak signatures, so use the extension
    // when available and then try increasingly general screenplay heuristics below.
    let text = decode_text(bytes);
    let trimmed = text.trim_start();

    // Check RTF after trimming whitespace
    if trimmed.starts_with("{\\rtf") {
        let doc = trace.attempt(Content, ImportFormat::RichText, rtf::read_bytes(bytes))?;
        doc.validate()?;
        return Ok(doc);
    }

    // Check Trelby (#Version 1, 2, or 3)
    if trimmed.starts_with("#Version ") {
        if let Ok(doc) = trace.attempt(Content, ImportFormat::Trelby, trelby::read(&text)) {
            doc.validate()?;
            return Ok(doc);
        }
    }

    // Reject obsolete uncompressed Scrupulous JSON rather than treating it as screenplay text.
    if trimmed.starts_with('{') {
        if serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|value| {
                value
                    .get("format")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
            .is_some_and(|format| {
                matches!(
                    format.as_str(),
                    "ScriptCraft" | "ScriptCraft Workspace" | "ScriptCraft Projects"
                )
            })
        {
            return Err(Error::Invalid(
                "Legacy uncompressed Scrupulous files are not supported".into(),
            ));
        }
        if text.contains("\"scenes\"")
            || text.contains("\"elements\"")
            || text.contains("\"script\"")
        {
            if let Ok(doc) = trace.attempt(
                Content,
                ImportFormat::StudioBinder,
                studiobinder::parse_sbx_json(&text),
            ) {
                doc.validate()?;
                return Ok(doc);
            }
        }
    }

    // Check XML variants
    if trimmed.starts_with('<') || text.contains("<?xml") {
        if text.contains("<FinalDraft") {
            let doc = trace
                .attempt(Content, ImportFormat::FinalDraft, fdx::read_bytes(bytes))?
                .document;
            doc.validate()?;
            return Ok(doc);
        }
        if text.contains("<SCHEDULE") {
            let doc = trace.attempt(Content, Scheduling, scheduling::read(&text))?;
            doc.validate()?;
            return Ok(doc);
        }
        if text.contains("<screenplay")
            || (text.contains("<document") && text.contains("<paragraphs"))
        {
            let doc = trace.attempt(Content, ImportFormat::OpenScreenplay, osf::read(&text))?;
            doc.validate()?;
            return Ok(doc);
        }
        if text.contains("<w:document")
            || text.contains("wordprocessingml/")
        {
            let doc = trace.attempt(Content, ImportFormat::Docx, docx::read_xml(&text))?;
            doc.validate()?;
            return Ok(doc);
        }
        if text.contains("<story") || (text.contains("<script") && text.contains("ns.adobe.com")) {
            let doc = trace.attempt(
                Content,
                ImportFormat::AdobeStory,
                adobe_story::parse_astx_xml(&text),
            )?;
            doc.validate()?;
            return Ok(doc);
        }
        if text.contains("<html")
            || text.contains("<HTML")
            || text.contains("<!DOCTYPE")
            || text.contains("<body")
            || text.contains("<p ")
            || text.contains("<div ")
        {
            if let Ok(doc) = trace.attempt(Content, ImportFormat::Html, html::read(&text)) {
                doc.validate()?;
                return Ok(doc);
            }
        }
    }

    // Check Avid Script Editing format
    if text.contains("\t\t\t") {
        if let Ok(doc) = trace.attempt(Content, AvidScript, avid::read(&text)) {
            doc.validate()?;
            return Ok(doc);
        }
    }

    // Prefer column-aware screenplay text when the source has repeated screenplay indents.
    if text::looks_formatted(&text) {
        if let Ok(doc) = trace.attempt(
            Content,
            ImportFormat::FormattedText,
            text::read_formatted(&text),
        ) {
            doc.validate()?;
            return Ok(doc);
        }
    }

    // Only route `.txt`-style input through Fountain when explicit Fountain syntax is present.
    if fountain::looks_like_fountain(&text)
        && let Ok(doc) = trace.attempt(Content, ImportFormat::Fountain, fountain::read(&text))
        && !doc.paragraphs.is_empty()
    {
        doc.validate()?;
        return Ok(doc);
    }

    // Final fallback: plain text. `read_formatted` is intentionally not a fallback here:
    // it is permissive and would turn ordinary prose into action paragraphs before the
    // paragraph-based screenplay heuristics could run.
    let doc = trace.attempt(
        Fallback,
        ImportFormat::UnformattedText,
        text::read_unformatted(&text),
    )?;
    doc.validate()?;
    Ok(doc)
}

fn looks_like_latex(text: &str) -> bool {
    let prefix = text.trim_start().chars().take(8192).collect::<String>();
    prefix.contains("\\documentclass")
        || (prefix.contains("\\begin{document}") && prefix.contains("\\end{document}"))
}

fn looks_like_asciidoc(text: &str) -> bool {
    let prefix = text.chars().take(8192).collect::<String>();
    prefix.contains("[.screenplay-element.")
        || prefix.contains("[.novel-paragraph.")
        || prefix.contains("[.title-page-field.")
        || (prefix
            .lines()
            .any(|line| line.trim() == ":doctype: article" || line.trim() == ":doctype: book")
            && prefix.lines().any(|line| line.starts_with("= ")))
}

fn looks_like_org(text: &str) -> bool {
    let prefix = text.chars().take(8192).collect::<String>();
    let upper = prefix.to_ascii_uppercase();
    upper.contains("#+TODO:")
        || upper.contains("#+SEQ_TODO:")
        || upper.contains("#+SCRIPTCRAFT_KIND:")
        || upper.contains(":PROPERTIES:")
        || prefix.lines().any(|line| {
            let line = line.trim();
            line.starts_with('*')
                && line
                    .as_bytes()
                    .get(line.chars().take_while(|ch| *ch == '*').count())
                    == Some(&b' ')
                && line.rsplit_once(' ').is_some_and(|(_, tags)| {
                    tags.starts_with(':') && tags.ends_with(':') && tags.matches(':').count() >= 2
                })
        })
}

fn looks_like_rst(text: &str) -> bool {
    let prefix = text.chars().take(8192).collect::<String>();
    let lines = prefix.lines().map(str::trim).collect::<Vec<_>>();
    let has_directive = lines.iter().any(|line| {
        line.starts_with(".. code-block::")
            || line.starts_with(".. sourcecode::")
            || line.starts_with(".. toctree::")
            || line.starts_with(".. title::")
            || line.starts_with(".. meta::")
            || line.starts_with(".. note::")
            || line.starts_with(".. warning::")
            || line.starts_with(".. scriptcraft-kind:")
            || line.starts_with(".. scriptcraft-title:")
            || line.starts_with(".. scriptcraft-kind::")
    });
    let has_docinfo = lines
        .iter()
        .any(|line| line.starts_with(":title:") || line.starts_with(":author:"));
    let has_section_adornment = lines.iter().any(|line| {
        line.len() >= 3
            && line.chars().all(|character| {
                matches!(
                    character,
                    '=' | '-' | '~' | '^' | '"' | '#' | '*' | '+' | '`' | ':' | '.' | '_'
                )
            })
    });
    has_directive || (has_docinfo && has_section_adornment)
}

fn set_import_title_from_path(document: &mut Document, path: Option<&Path>) {
    if let Some(name) = path
        .and_then(Path::file_stem)
        .filter(|name| !name.is_empty())
    {
        document.title_page.title = name.to_string_lossy().into_owned();
    }
}

/// Opens bytes using the source filename and, where applicable, content signatures.
/// The path also supplies a fallback title for formats that lack one. Callers that read
/// from disk can use [`max_input_bytes`] to set their read budget before loading the file.
pub fn decode(path: &Path, bytes: &[u8]) -> Result<Document> {
    let mut trace = ImportTrace::default();
    let mut document = decode_document(path, bytes, &mut trace)?;
    markup::set_include_directory(&mut document, path);
    finish_import_selected(document, bytes, trace.selected)
}

fn finish_import(document: Document, bytes: &[u8]) -> Result<Document> {
    finish_import_selected(document, bytes, None)
}

fn finish_import_selected(
    document: Document,
    bytes: &[u8],
    selected: Option<ImportAdapter>,
) -> Result<Document> {
    finish_import_traced(document, bytes, selected, None)
}

fn finish_import_traced(
    mut document: Document,
    bytes: &[u8],
    selected: Option<ImportAdapter>,
    mut trace: Option<&mut import_probe::ImportFinalization>,
) -> Result<Document> {
    let native = bytes.starts_with(&[0x1f, 0x8b]);
    if !native && document.highland_source.is_none() {
        scrupulous_studio_doc::emphasis::mark_imported_document(&mut document);
        if let Some(record) = &mut trace {
            record.ran_emphasis_recovery = true;
        }
    }
    // These readers have already assigned screenplay types from native syntax.
    if !native
        && document.fdx_source.is_none()
        && document.highland_source.is_none()
        && !matches!(
            selected,
            Some(ImportAdapter::Format(
                ImportFormat::Fountain
                    | ImportFormat::Highland
                    | ImportFormat::Html
                    | ImportFormat::Scruple
            ))
        )
        && !bytes.starts_with(b"%PDF")
        && !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        let before = trace
            .as_ref()
            .map(|_| document.paragraphs.iter().map(|p| p.kind).collect());
        text::classify_imported_screenplay(&mut document);
        if let Some((record, before)) = trace.as_mut().zip(before) {
            record.ran_screenplay_classification = true;
            record.record_classification(before, &document);
        }
    }
    // Native opens must restore the saved editing state exactly.
    if !native {
        typography::normalize_imported_ellipses(&mut document)?;
        let before = document.paragraphs.len();
        omit_cuts_before_scene_headings(&mut document);
        if let Some(record) = &mut trace {
            record.ran_ellipsis_normalization = true;
            record.removed_redundant_cuts = before - document.paragraphs.len();
        }
    }
    if let Some(record) = trace {
        record.validation_started = true;
    }
    document.validate()?;
    Ok(document)
}

fn omit_cuts_before_scene_headings(doc: &mut Document) {
    use scrupulous_studio_doc::{Element, emphasis};

    // Decide adjacency against the original sequence so removing one cut
    // cannot make an earlier transition eligible.
    let redundant_cuts: std::collections::BTreeSet<_> = doc
        .paragraphs
        .windows(2)
        .filter(|pair| {
            pair[0].kind == Element::Transition
                && pair[1].kind == Element::SceneHeading
                && emphasis::plain_text(&pair[0].text)
                    .trim()
                    .eq_ignore_ascii_case("CUT TO:")
        })
        .map(|pair| pair[0].id)
        .collect();
    if !redundant_cuts.is_empty() {
        doc.paragraphs.retain(|p| !redundant_cuts.contains(&p.id));
    }
}

fn decode_document(path: &Path, bytes: &[u8], trace: &mut ImportTrace<'_>) -> Result<Document> {
    let ext = extension(path);
    if is_legacy_scriptcraft_extension(&ext) {
        return Err(Error::Invalid(
            "Files using the .scriptcraft extension family are no longer supported.".into(),
        ));
    }
    if matches!(
        ext.as_str(),
        "scrupulous-project" | "scrupulous-project-recovery"
    ) {
        return Err(Error::Invalid(
            "Workspace files must be opened as projects".into(),
        ));
    }
    let is_png = ext == "png" || bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    let is_cbz = ext == "cbz";
    let max_bytes = if ext == "pdf" || bytes.starts_with(b"%PDF") || is_png || is_cbz {
        MAX_PDF_IMPORT_BYTES
    } else {
        MAX_FILE_BYTES
    };
    if bytes.len() > max_bytes {
        return Err(Error::Invalid(format!(
            "File exceeds {} MiB limit",
            max_bytes / (1024 * 1024)
        )));
    }

    if is_cbz {
        let mut document = trace.attempt(Extension, ImportFormat::Cbz, cbz_import::read(bytes))?;
        if document.title_page.title.trim().is_empty() {
            set_import_title_from_path(&mut document, Some(path));
        }
        return Ok(document);
    }

    // A recognizable signature can correct a misleading suffix. Known ZIP-backed document
    // suffixes in this list go to their adapter first, where package rules can narrow the search.
    if bytes.starts_with(b"PK\x03\x04")
        && !matches!(
            ext.as_str(),
            "fadein"
                | "docx"
                | "odt"
                | "sbx"
                | "celtx"
                | "cxscript"
                | "highland"
                | "wdz"
                | "scriv"
                | "astx"
        )
    {
        return sniff_document_traced(bytes, Some(path), trace);
    }
    if bytes.starts_with(b"%PDF-") && ext != "pdf" {
        return trace.attempt(Content, ImportFormat::Pdf, pdf_import::read(bytes));
    }
    if is_png {
        let mut document = trace.attempt(
            if ext == "png" { Extension } else { Content },
            ImportFormat::Png,
            png_import::read(bytes),
        )?;
        if document.title_page.title.trim().is_empty() {
            set_import_title_from_path(&mut document, Some(path));
        }
        return Ok(document);
    }
    if (bytes.starts_with(b"{\\rtf") || bytes.starts_with(b"\xef\xbb\xbf{\\rtf")) && ext != "rtf" {
        return trace.attempt(Content, ImportFormat::RichText, rtf::read_bytes(bytes));
    }

    if matches!(
        ext.as_str(),
        "html" | "htm" | "xhtml" | "shtml" | "mhtml" | "mht"
    ) {
        let doc = trace
            .attempt(Extension, ImportFormat::Html, html::read_bytes(bytes))
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?;
        doc.validate()?;
        return Ok(doc);
    }

    if matches!(ext.as_str(), "dita" | "ditamap") {
        let mut doc = trace.attempt(Extension, ImportFormat::Dita, dita::read_bytes(bytes))?;
        if doc.title_page.title.trim().is_empty() {
            set_import_title_from_path(&mut doc, Some(path));
        }
        doc.validate()?;
        return Ok(doc);
    }

    if matches!(ext.as_str(), "md" | "markdown") {
        let doc = trace.attempt(
            Extension,
            ImportFormat::Markdown,
            markdown::read(&decode_text(bytes)),
        )?;
        doc.validate()?;
        return Ok(doc);
    }

    if matches!(ext.as_str(), "adoc" | "asciidoc") {
        let doc = trace.attempt(
            Extension,
            ImportFormat::AsciiDoc,
            asciidoc_import::read(&decode_text(bytes)),
        )?;
        doc.validate()?;
        return Ok(doc);
    }
    if ext == "rst" {
        let doc = trace.attempt(
            Extension,
            ImportFormat::ReStructuredText,
            rst::read(&decode_text(bytes)),
        )?;
        doc.validate()?;
        return Ok(doc);
    }
    if ext == "org" {
        let doc = trace.attempt(Extension, ImportFormat::Org, org::read(&decode_text(bytes)))?;
        doc.validate()?;
        return Ok(doc);
    }
    if ext == "tex" {
        let doc = trace.attempt(
            Extension,
            ImportFormat::Latex,
            latex_import::read(&decode_text(bytes)),
        )?;
        doc.validate()?;
        return Ok(doc);
    }

    if subtitle::is_supported_extension(&ext) {
        // Some subtitle formats use general-purpose suffixes. If cue parsing fails for XML,
        // JSON or TXT, continue to the regular document readers for that suffix.
        match trace.attempt(
            Extension,
            ImportFormat::SubRip,
            subtitle::read_bytes_with_extension(bytes, &ext),
        ) {
            Ok(mut doc) => {
                set_import_title_from_path(&mut doc, Some(path));
                doc.validate()?;
                return Ok(doc);
            }
            Err(_) if matches!(ext.as_str(), "xml" | "json" | "txt") => {}
            Err(error) => return Err(error),
        }
    }

    let doc = match ext.as_str() {
        "pdf" if pdf_header_offset(bytes).is_some() => {
            trace.attempt(Extension, ImportFormat::Pdf, pdf_import::read(bytes))?
        }
        "pdf" => trace
            .attempt(Extension, ImportFormat::Pdf, pdf_import::read(bytes))
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        "epub" => trace.attempt(Extension, ImportFormat::Epub, epub::read(bytes))?,
        "fb2" => {
            let mut document = trace.attempt(Extension, ImportFormat::Fb2, fb2::read(bytes))?;
            if matches!(document.title_page.title.trim(), "" | "Untitled Novel") {
                set_import_title_from_path(&mut document, Some(path));
            }
            document
        }
        "astx" => trace
            .attempt(
                Extension,
                ImportFormat::AdobeStory,
                adobe_story::read(bytes),
            )
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        "celtx" | "cxscript" => trace
            .attempt(Extension, ImportFormat::Celtx, celtx::read(bytes))
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        "highland" => trace.attempt(Extension, ImportFormat::Highland, highland::read(bytes))?,
        "wdz" => trace.attempt(Extension, ImportFormat::WriterDuet, writerduet::read(bytes))?,
        "scriv" => trace
            .attempt(
                Extension,
                ImportFormat::Scrivener,
                scrivener::read_bytes(bytes),
            )
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        "abw" => trace
            .attempt(Extension, ImportFormat::AbiWord, abiword::read_bytes(bytes))
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        "docx" => trace
            .attempt(Extension, ImportFormat::Docx, docx::read(bytes))
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        "odt" => trace
            .attempt(Extension, ImportFormat::OpenDocumentText, odt::read(bytes))
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        "fadein" => trace.attempt(Extension, ImportFormat::FadeIn, fadein::read(bytes))?,
        "sbx" => trace
            .attempt(
                Extension,
                ImportFormat::StudioBinder,
                studiobinder::read(bytes),
            )
            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
        _ => {
            let text = decode_text(bytes);
            match ext.as_str() {
                "scrupulous" | "json" | "scrupulous-recovery" => {
                    trace.attempt(Extension, NativeAdapter, decode_native_document(bytes))?
                }
                "scrupulous-deck" | "scrupulous-board" | "scrupulous-subs" => trace.attempt(
                    Extension,
                    NativeAdapter,
                    decode_native_document_for_extension(bytes, &ext),
                )?,
                "fdx" => trace
                    .attempt(Extension, ImportFormat::FinalDraft, fdx::read_bytes(bytes))
                    .map(|imported| imported.document)
                    .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
                "fdr" => trace
                    .attempt(Extension, ImportFormat::FinalDraft, fdx::read_bytes(bytes))
                    .map(|imported| imported.document)
                    .or_else(|_| {
                        trace.attempt(
                            Fallback,
                            ImportFormat::FormattedText,
                            text::read_formatted(&text),
                        )
                    })
                    .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
                "fountain" => trace
                    .attempt(Extension, ImportFormat::Fountain, fountain::read(&text))
                    .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
                "scrupule" => {
                    trace.attempt(Extension, ImportFormat::Scruple, scruple::read(&text))?
                }
                "md" | "markdown" => {
                    let fountain_hint = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".fountain.md"));
                    read_markdown_or_detected_fountain(&text, fountain_hint, Extension, trace)?
                }
                "adoc" | "asciidoc" => trace.attempt(
                    Extension,
                    ImportFormat::AsciiDoc,
                    asciidoc_import::read(&text),
                )?,
                "tex" => {
                    trace.attempt(Extension, ImportFormat::Latex, latex_import::read(&text))?
                }
                "trelby" => trace
                    .attempt(Extension, ImportFormat::Trelby, trelby::read(&text))
                    .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
                "txt" => {
                    // A .txt can be XML, RTF, Trelby, Avid, formatted screenplay text,
                    // Fountain, or ordinary prose. Try stronger structural clues first;
                    // the final fallback treats blank-line-separated blocks as action.
                    if text.contains("<FinalDraft")
                        || text.trim_start().starts_with("{\\rtf")
                        || text.trim_start().starts_with("#Version ")
                        || text.contains("<screenplay")
                        || text.contains("<html")
                    {
                        sniff_document_traced(bytes, Some(path), trace)?
                    } else if text.contains("\t\t\t") {
                        trace
                            .attempt(Content, AvidScript, avid::read(&text))
                            .or_else(|_| {
                                trace.attempt(
                                    Fallback,
                                    ImportFormat::Fountain,
                                    fountain::read(&text),
                                )
                            })
                            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?
                    } else if text::looks_formatted(&text) {
                        trace
                            .attempt(
                                Content,
                                ImportFormat::FormattedText,
                                text::read_formatted(&text),
                            )
                            .or_else(|_| {
                                trace.attempt(
                                    Fallback,
                                    ImportFormat::Fountain,
                                    fountain::read(&text),
                                )
                            })
                            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?
                    } else if fountain::looks_like_fountain(&text) {
                        trace
                            .attempt(Content, ImportFormat::Fountain, fountain::read(&text))
                            .or_else(|_| {
                                trace.attempt(
                                    Fallback,
                                    ImportFormat::UnformattedText,
                                    text::read_unformatted(&text),
                                )
                            })
                            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?
                    } else {
                        trace
                            .attempt(
                                Fallback,
                                ImportFormat::UnformattedText,
                                text::read_unformatted(&text),
                            )
                            .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?
                    }
                }
                "rtf" => trace
                    .attempt(Extension, ImportFormat::RichText, rtf::read_bytes(bytes))
                    .or_else(|_| sniff_document_traced(bytes, Some(path), trace))?,
                "xml" if fadein::looks_like_xml(&text) => {
                    trace.attempt(Content, ImportFormat::FadeIn, fadein::read_xml(&text))?
                }
                "xml" => {
                    let res = if text.contains("<FinalDraft") {
                        trace
                            .attempt(Content, ImportFormat::FinalDraft, fdx::read_bytes(bytes))
                            .map(|imported| imported.document)
                    } else if text.contains("<SCHEDULE") {
                        trace.attempt(Content, Scheduling, scheduling::read(&text))
                    } else if text.contains("<screenplay") {
                        trace.attempt(Content, ImportFormat::OpenScreenplay, osf::read(&text))
                    } else if text.contains("<story") {
                        trace.attempt(Content, ImportFormat::AdobeStory, adobe_story::read(bytes))
                    } else if text.contains("<w:document") || text.contains("wordprocessingml/") {
                        trace.attempt(Content, ImportFormat::Docx, docx::read_xml(&text))
                    } else {
                        trace.attempt(Extension, ImportFormat::OpenScreenplay, osf::read(&text))
                    };
                    res.or_else(|_| sniff_document_traced(bytes, Some(path), trace))?
                }
                _ => sniff_document_traced(bytes, Some(path), trace)?,
            }
        }
    };
    doc.validate()?;
    Ok(doc)
}

/// Decodes a document using the existing importers, then checks text-like
/// content for additional Markdown, Fountain, screenplay, or timed-text signals
/// when adaptive import is enabled. Non-text supported formats keep their
/// established importer.
pub fn decode_with_adaptive_document_extension(
    path: &Path,
    bytes: &[u8],
    enabled: bool,
) -> Result<Document> {
    decode_with_adaptive_document_extension_and_progress(path, bytes, enabled, |_| true)
}

/// Adaptive import variant that reports scan phases and checks cancellation during image-archive
/// OCR. Returning `false` from the observer stops the scan.
pub fn decode_with_adaptive_document_extension_and_progress<F>(
    path: &Path,
    bytes: &[u8],
    enabled: bool,
    observe: F,
) -> Result<Document>
where
    F: FnMut(AdaptiveImportStage) -> bool,
{
    let mut trace = ImportTrace::default();
    let mut document = decode_adaptive_document(path, bytes, enabled, observe, &mut trace)?;
    markup::set_include_directory(&mut document, path);
    finish_import_selected(document, bytes, trace.selected)
}

fn decode_adaptive_document<F>(
    path: &Path,
    bytes: &[u8],
    enabled: bool,
    mut observe: F,
    trace: &mut ImportTrace<'_>,
) -> Result<Document>
where
    F: FnMut(AdaptiveImportStage) -> bool,
{
    let ext = extension(path);
    if is_legacy_scriptcraft_extension(&ext) {
        return Err(Error::Invalid(
            "Files using the .scriptcraft extension family are no longer supported.".into(),
        ));
    }
    let adaptive_text_extension =
        matches!(ext.as_str(), "md" | "markdown" | "fountain" | "fdr" | "txt")
            || (subtitle::is_supported_extension(&ext) && !matches!(ext.as_str(), "json" | "xml"));
    let native_extension = is_native_document_extension(&ext)
        || matches!(
            ext.as_str(),
            "scrupulous-project" | "scrupulous-project-recovery"
        );
    // Adaptive probing is for ambiguous text and unknown suffixes. Preserve the ordinary
    // routing for known structured formats and native documents.
    if !enabled
        || (native_extension || (is_supported_input_extension(&ext) && !adaptive_text_extension))
    {
        return decode_document(path, bytes, trace);
    }
    if !observe(AdaptiveImportStage::CheckingSignatures) {
        return Err(Error::Invalid("Adaptive import cancelled".into()));
    }

    let text_input = is_adaptive_text(bytes);
    let pdf_header_offset = pdf_header_offset(bytes);
    let adaptive_image = png_import::adaptive_image_format(bytes).is_some();
    let recognized_container = pdf_header_offset.is_some()
        || bytes.starts_with(b"PK\x03\x04")
        || adaptive_image
        || bytes.starts_with(b"{\\rtf")
        || bytes.starts_with(b"\xef\xbb\xbf{\\rtf")
        || bytes.starts_with(b"\x1f\x8b");
    if !text_input && !recognized_container {
        if is_supported_input_extension(&ext) {
            return decode_document(path, bytes, trace);
        }
        return Err(Error::Invalid(
            "The file does not contain a recognizable document structure".into(),
        ));
    }

    // PDF permits a short preamble before its header. Adaptive mode also
    // accepts the bounded header search used by document readers.
    if pdf_header_offset.is_some() && !bytes.starts_with(b"%PDF") {
        if bytes.len() > MAX_PDF_IMPORT_BYTES {
            return Err(Error::Invalid(format!(
                "File exceeds {} MiB limit",
                MAX_PDF_IMPORT_BYTES / (1024 * 1024)
            )));
        }
        if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
            return Err(Error::Invalid("Adaptive import cancelled".into()));
        }
        let mut document = trace.attempt(Content, ImportFormat::Pdf, pdf_import::read(bytes))?;
        if needs_import_title_fallback(&document) {
            set_import_title_from_path(&mut document, Some(path));
        }
        document.validate()?;
        return Ok(document);
    }

    if adaptive_image {
        if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
            return Err(Error::Invalid("Adaptive import cancelled".into()));
        }
        let mut document =
            trace.attempt(Content, ImageScan, png_import::read_adaptive_image(bytes))?;
        if needs_import_title_fallback(&document) {
            set_import_title_from_path(&mut document, Some(path));
        }
        document.validate()?;
        return Ok(document);
    }

    if !text_input {
        if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
            return Err(Error::Invalid("Adaptive import cancelled".into()));
        }
        return decode_adaptive_container(path, bytes, &mut observe, trace);
    }
    if !observe(AdaptiveImportStage::CheckingDocumentText) {
        return Err(Error::Invalid("Adaptive import cancelled".into()));
    }

    let source = decode_text(bytes);
    let prefix = source.trim_start().chars().take(512).collect::<String>();
    if !observe(AdaptiveImportStage::CheckingMarkupText) {
        return Err(Error::Invalid("Adaptive import cancelled".into()));
    }
    if prefix.starts_with('<')
        || prefix.starts_with("{\\rtf")
        || prefix.to_ascii_lowercase().contains("<!doctype html")
    {
        if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
            return Err(Error::Invalid("Adaptive import cancelled".into()));
        }
        return decode_adaptive_container(path, bytes, &mut observe, trace);
    }
    // Fountain has its own meaning for several Markdown delimiters, including
    // section markers and double brackets. Honor the declared text format here.
    if ext == "fountain" {
        if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
            return Err(Error::Invalid("Adaptive import cancelled".into()));
        }
        return decode_document(path, bytes, trace);
    }

    if !observe(AdaptiveImportStage::CheckingScreenplayText) {
        return Err(Error::Invalid("Adaptive import cancelled".into()));
    }
    let markdown_like = looks_like_adaptive_markdown(&source);
    let fountain_like = looks_like_adaptive_fountain(&source);
    let formatted_text = text::looks_formatted(&source);
    let avid_text = source.contains("\t\t\t") && avid::read(&source).is_ok();

    if !observe(AdaptiveImportStage::CheckingTimedText) {
        return Err(Error::Invalid("Adaptive import cancelled".into()));
    }
    let timed_text_like = subtitle::looks_like(&source);
    if let Some(signals) = &mut trace.adaptive_text_signals {
        **signals = Some(import_probe::AdaptiveTextSignals {
            markdown: markdown_like,
            fountain: fountain_like,
            formatted_screenplay: formatted_text,
            avid_script: avid_text,
            timed_text: timed_text_like,
        });
    }
    if timed_text_like {
        if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
            return Err(Error::Invalid("Adaptive import cancelled".into()));
        }
        if let Some(mixed) = adaptive_mixed_subtitle_document(&source).transpose() {
            let mut mixed = trace.attempt(Content, ImportFormat::SubRip, mixed)?;
            if needs_import_title_fallback(&mixed) {
                set_import_title_from_path(&mut mixed, Some(path));
            }
            mixed.validate()?;
            return Ok(mixed);
        }
        return decode_adaptive_container(path, bytes, &mut observe, trace);
    }

    if !markdown_like && !fountain_like && !formatted_text && !avid_text {
        if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
            return Err(Error::Invalid("Adaptive import cancelled".into()));
        }
        return decode_adaptive_container(path, bytes, &mut observe, trace);
    }
    if !observe(AdaptiveImportStage::ImportingDetectedFormat) {
        return Err(Error::Invalid("Adaptive import cancelled".into()));
    }

    let mixed_markup_screenplay = (markdown_like && (fountain_like || formatted_text || avid_text))
        || (avid_text && fountain_like);
    let parsed = if mixed_markup_screenplay {
        // Normalize screenplay blocks before handing the mixed source to the Markdown reader
        // so one import can retain both screenplay structure and Markdown formatting.
        trace.attempt(
            Content,
            ImportFormat::Markdown,
            markdown::read(&normalize_mixed_markup_screenplay(&source, avid_text)),
        )
    } else if markdown_like {
        trace.attempt(Content, ImportFormat::Markdown, markdown::read(&source))
    } else if fountain_like {
        trace.attempt(Content, ImportFormat::Fountain, fountain::read(&source))
    } else if avid_text {
        trace.attempt(Content, AvidScript, avid::read(&source))
    } else if formatted_text {
        trace.attempt(
            Content,
            ImportFormat::FormattedText,
            text::read_formatted(&source),
        )
    } else {
        return decode_adaptive_container(path, bytes, &mut observe, trace);
    };
    let mut document =
        parsed.or_else(|_| decode_adaptive_container(path, bytes, &mut observe, trace))?;
    if needs_import_title_fallback(&document) {
        set_import_title_from_path(&mut document, Some(path));
    }
    document.validate()?;
    Ok(document)
}

fn decode_adaptive_container<F>(
    path: &Path,
    bytes: &[u8],
    observe: &mut F,
    trace: &mut ImportTrace<'_>,
) -> Result<Document>
where
    F: FnMut(AdaptiveImportStage) -> bool,
{
    match decode_document(path, bytes, trace) {
        Ok(mut document) => {
            if needs_import_title_fallback(&document) {
                set_import_title_from_path(&mut document, Some(path));
            }
            document.validate()?;
            Ok(document)
        }
        Err(decode_error) if bytes.starts_with(b"PK\x03\x04") => {
            let observer = std::cell::RefCell::new(observe);
            let was_cancelled = std::cell::Cell::new(false);
            let scanned = cbz_import::read_with_updates_and_cancellation(
                bytes,
                |_| true,
                || {
                    let proceed = observer.borrow_mut()(AdaptiveImportStage::ScanningImagePages);
                    if !proceed {
                        was_cancelled.set(true);
                    }
                    proceed
                },
            );
            let mut document = trace
                .attempt(Fallback, ImportFormat::Cbz, scanned)
                .map_err(|error| {
                    if was_cancelled.get() {
                        error
                    } else {
                        decode_error
                    }
                })?;
            if needs_import_title_fallback(&document) {
                set_import_title_from_path(&mut document, Some(path));
            }
            document.validate()?;
            Ok(document)
        }
        Err(error) => Err(error),
    }
}

fn needs_import_title_fallback(document: &Document) -> bool {
    matches!(
        document.title_page.title.trim(),
        "" | "Untitled Screenplay" | "Untitled Subtitles"
    )
}

fn pdf_header_offset(bytes: &[u8]) -> Option<usize> {
    bytes
        .get(..bytes.len().min(1024))?
        .windows(5)
        .position(|window| window == b"%PDF-")
}

fn is_adaptive_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.starts_with(b"%PDF") || bytes.starts_with(b"PK\x03\x04") {
        return false;
    }
    let has_utf16_bom = bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]);
    let looks_like_utf16_without_bom = bytes.len() >= 4
        && bytes.len().is_multiple_of(2)
        && ((bytes[1] == 0 && bytes[3] == 0) || (bytes[0] == 0 && bytes[2] == 0));
    if bytes.contains(&0) && !has_utf16_bom && !looks_like_utf16_without_bom {
        return false;
    }
    let text = decode_text(bytes);
    let total = text.chars().count().max(1);
    let controls = text
        .chars()
        .filter(|character| character.is_control() && !matches!(*character, '\n' | '\r' | '\t'))
        .count();
    controls * 100 <= total
}

fn looks_like_adaptive_markdown(source: &str) -> bool {
    source.lines().any(|line| {
        let line = line.trim_start();
        let trimmed = line.trim();
        let heading = {
            let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
            (1..=6).contains(&hashes)
                && line
                    .as_bytes()
                    .get(hashes)
                    .is_some_and(u8::is_ascii_whitespace)
                && !line[hashes..].trim().is_empty()
        };
        heading
            || trimmed.starts_with("> ")
            || markdown::list_item(trimmed).is_some()
            || trimmed.starts_with("```")
            || trimmed.starts_with("~~~")
            || matches!(trimmed, "---" | "***" | "___")
            || has_adaptive_markdown_emphasis(trimmed)
            || (trimmed.contains('[') && trimmed.contains("]("))
    })
}

fn has_adaptive_markdown_emphasis(line: &str) -> bool {
    ["**", "__", "*", "_"].into_iter().any(|delimiter| {
        line.split_once(delimiter)
            .and_then(|(_, after_open)| after_open.split_once(delimiter))
            .is_some_and(|(contents, _)| {
                contents.chars().any(char::is_alphanumeric)
                    && contents
                        .chars()
                        .next()
                        .is_some_and(|character| !character.is_whitespace())
                    && contents
                        .chars()
                        .next_back()
                        .is_some_and(|character| !character.is_whitespace())
            })
    })
}

fn looks_like_adaptive_fountain(source: &str) -> bool {
    let lines: Vec<&str> = source.lines().collect();
    let mut has_scene_heading = false;
    let mut has_forced_fountain_syntax = false;
    let mut has_title_metadata = false;
    let mut character_cues = 0;
    let mut has_transition = false;

    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if is_adaptive_scene_heading(line)
            || line
                .strip_prefix('.')
                .is_some_and(is_adaptive_scene_heading)
        {
            has_scene_heading = true;
        }
        if is_fountain_title_metadata(line) {
            has_title_metadata = true;
        }
        if line.starts_with(['@', '!'])
            || line.starts_with("[[")
            || line.starts_with("/*")
            || line.starts_with('#') && !is_adaptive_markdown_block(line)
            || line.starts_with('>') && line.ends_with('<')
            || line.ends_with(" ^")
        {
            has_forced_fountain_syntax = true;
        }
        if is_adaptive_character_cue(line)
            && lines[index + 1..]
                .iter()
                .find(|next| !next.trim().is_empty())
                .is_some_and(|next| {
                    !is_adaptive_character_cue(next) && !next.trim().starts_with('#')
                })
        {
            character_cues += 1;
        }
        let upper = line.to_ascii_uppercase();
        if upper.ends_with(" TO:")
            || matches!(upper.as_str(), "FADE IN:" | "FADE OUT." | "FADE TO BLACK.")
        {
            has_transition = true;
        }
    }

    has_scene_heading
        || has_forced_fountain_syntax
        || has_title_metadata
        || character_cues >= 2
        || (character_cues > 0 && has_transition)
}

fn is_fountain_title_metadata(line: &str) -> bool {
    line.split_once(':').is_some_and(|(key, _)| {
        matches!(
            key.trim().to_ascii_lowercase().as_str(),
            "title"
                | "credit"
                | "author"
                | "authors"
                | "source"
                | "draft date"
                | "date"
                | "contact"
                | "info"
                | "copyright"
                | "notes"
                | "revision"
                | "format"
                | "font"
        )
    })
}

fn is_adaptive_character_cue(line: &str) -> bool {
    let line = line.trim().trim_end_matches('^');
    let name = line.split('(').next().unwrap_or(line).trim();
    let letters = name.chars().filter(|character| character.is_alphabetic());
    let count = letters.clone().count();
    count > 0
        && count <= 36
        && !name.to_ascii_uppercase().starts_with("SCENE ")
        && !name.to_ascii_uppercase().starts_with("ACT ")
        && letters.clone().all(|character| !character.is_lowercase())
        && name.chars().all(|character| {
            character.is_alphanumeric()
                || matches!(character, ' ' | '\'' | '’' | '.' | '-' | '&' | '_')
        })
}

fn is_adaptive_scene_heading(line: &str) -> bool {
    let line = line.trim().to_ascii_uppercase();
    [
        "INT.",
        "EXT.",
        "EST.",
        "INT./EXT.",
        "INT/EXT.",
        "EXT/INT.",
        "I/E.",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
}

fn is_adaptive_markdown_block(line: &str) -> bool {
    let trimmed = line.trim_start().trim();
    let hashes = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    (1..=6).contains(&hashes)
        && trimmed
            .as_bytes()
            .get(hashes)
            .is_some_and(u8::is_ascii_whitespace)
        || trimmed.starts_with("> ")
        || markdown::list_item(trimmed).is_some()
        || trimmed.starts_with("```")
        || trimmed.starts_with("~~~")
        || matches!(trimmed, "---" | "***" | "___")
}

fn normalize_mixed_markup_screenplay(source: &str, avid_text: bool) -> String {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut output = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            output.push(String::new());
            index += 1;
            continue;
        }
        if avid_text {
            let tab_indent = line
                .chars()
                .take_while(|character| *character == '\t')
                .count();
            if tab_indent > 0 {
                if trimmed == "--- PAGE BREAK ---" {
                    output.push("---".to_owned());
                } else if tab_indent >= 3 {
                    output.push(format!("**{trimmed}**"));
                } else if tab_indent == 2 && trimmed.starts_with('(') {
                    output.push(format!("*{trimmed}*"));
                } else if tab_indent == 2 {
                    output.push(format!("> {trimmed}"));
                } else {
                    output.push(trimmed.to_owned());
                }
                index += 1;
                continue;
            }
            if let Some((number, heading)) = trimmed.split_once('\t')
                && !number.trim().is_empty()
                && number
                    .trim()
                    .chars()
                    .all(|character| character.is_ascii_digit())
                && is_adaptive_scene_heading(heading)
            {
                output.push(format!("## {}", heading.trim()));
                index += 1;
                continue;
            }
        }
        if is_adaptive_scene_heading(trimmed) {
            output.push(format!("## {trimmed}"));
            index += 1;
            continue;
        }
        if let Some(forced) = trimmed.strip_prefix('.')
            && is_adaptive_scene_heading(forced)
        {
            output.push(format!("## {}", forced.trim_start()));
            index += 1;
            continue;
        }
        if let Some(action) = trimmed.strip_prefix('!') {
            output.push(action.to_owned());
            index += 1;
            continue;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let metadata = match key.trim().to_ascii_lowercase().as_str() {
                "title" => Some(format!("# {}", value.trim())),
                "credit" => Some(format!("**Credit:** {}", value.trim())),
                "author" | "authors" => Some(format!("**Author:** {}", value.trim())),
                "source" => Some(format!("**Source:** {}", value.trim())),
                "draft date" | "date" => Some(format!("**Draft date:** {}", value.trim())),
                "contact" => Some(format!("**Contact:** {}", value.trim())),
                _ => None,
            };
            if let Some(metadata) = metadata {
                output.push(metadata);
                index += 1;
                continue;
            }
        }
        let cue_name = trimmed.strip_prefix('@').unwrap_or(trimmed);
        if is_adaptive_character_cue(cue_name)
            && !trimmed.starts_with(['#', '>', '-', '+', '*'])
            && lines[index + 1..]
                .iter()
                .find(|next| !next.trim().is_empty())
                .is_some_and(|next| {
                    !is_adaptive_character_cue(next)
                        && !is_adaptive_scene_heading(next)
                        && !is_adaptive_markdown_block(next)
                })
        {
            output.push(format!("**{}**", cue_name.trim_end_matches('^')));
            index += 1;
            while index < lines.len() && !lines[index].trim().is_empty() {
                let dialogue = lines[index].trim();
                if is_adaptive_scene_heading(dialogue)
                    || is_adaptive_character_cue(dialogue)
                    || is_adaptive_markdown_block(dialogue)
                {
                    break;
                }
                output.push(if dialogue.starts_with('>') {
                    dialogue.to_owned()
                } else {
                    format!("> {dialogue}")
                });
                index += 1;
            }
            continue;
        }
        let upper = trimmed.to_ascii_uppercase();
        if upper.ends_with(" TO:")
            || matches!(upper.as_str(), "FADE IN:" | "FADE OUT." | "FADE TO BLACK.")
        {
            output.push(format!("**{trimmed}**"));
        } else {
            output.push(line.to_owned());
        }
        index += 1;
    }
    output.join("\n")
}

fn adaptive_mixed_subtitle_document(source: &str) -> Result<Option<Document>> {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut parts = Vec::new();
    let mut has_cues = false;
    let mut has_document_text = false;
    for block in normalized.split("\n\n") {
        let block = block.trim();
        if block.is_empty() || is_adaptive_subtitle_header(block) {
            continue;
        }
        if looks_like_adaptive_subtitle_cue(block)
            && let Ok(document) = subtitle::read(block)
        {
            parts.push(AdaptiveMixedPart::Subtitles(document));
            has_cues = true;
        } else {
            parts.push(AdaptiveMixedPart::Text(block.to_owned()));
            has_document_text = true;
        }
    }
    if !has_cues || !has_document_text {
        return Ok(None);
    }

    let mut document = Document::default();
    document.paragraphs.clear();
    document.title_page.title.clear();
    let mut has_text_title = false;
    for part in parts {
        let imported = match part {
            AdaptiveMixedPart::Subtitles(document) => document,
            AdaptiveMixedPart::Text(text) => adaptive_text_document(&text)?,
        };
        let imported_title = imported.title_page.title.trim();
        let has_imported_title = !imported_title.is_empty()
            && !matches!(imported_title, "Untitled Subtitles" | "Untitled Screenplay");
        if !has_text_title && has_imported_title {
            document.title_page = imported.title_page.clone();
            document.include_title_page = imported.include_title_page;
            has_text_title = true;
        } else if has_imported_title {
            let id = document.allocate_id()?;
            document
                .paragraphs
                .push(scrupulous_studio_doc::Paragraph::new(
                    id,
                    scrupulous_studio_doc::Element::Section,
                    imported.title_page.title.clone(),
                ));
        }
        for paragraph in imported.paragraphs {
            let id = document.allocate_id()?;
            let mut paragraph = paragraph.clone();
            paragraph.id = id;
            document.paragraphs.push(paragraph);
        }
    }
    document.validate()?;
    Ok(Some(document))
}

enum AdaptiveMixedPart {
    Subtitles(Document),
    Text(String),
}

fn is_adaptive_subtitle_header(block: &str) -> bool {
    let upper = block.trim().to_ascii_uppercase();
    upper == "WEBVTT"
        || upper.starts_with("WEBVTT ")
        || upper == "NOTE"
        || upper.starts_with("NOTE ")
        || upper.starts_with("NOTE\n")
        || upper.starts_with("STYLE\n")
        || upper.starts_with("REGION\n")
}

fn looks_like_adaptive_subtitle_cue(block: &str) -> bool {
    block.contains("-->")
        || block.lines().any(|line| {
            let line = line.trim();
            line.starts_with("[00:") || line.starts_with("[0:")
        })
}

fn adaptive_text_document(source: &str) -> Result<Document> {
    let markdown_like = looks_like_adaptive_markdown(source);
    let fountain_like = looks_like_adaptive_fountain(source);
    let avid_text = source.contains("\t\t\t") && avid::read(source).is_ok();
    let formatted_text = text::looks_formatted(source);
    if (markdown_like && (fountain_like || formatted_text || avid_text))
        || (avid_text && fountain_like)
    {
        markdown::read(&normalize_mixed_markup_screenplay(source, avid_text))
    } else if markdown_like {
        markdown::read(source)
    } else if fountain_like {
        fountain::read(source)
    } else if avid_text {
        avid::read(source)
    } else if formatted_text {
        text::read_formatted(source)
    } else {
        text::read_unformatted(source)
    }
}

/// Encodes using the default serializer for a filename suffix, such as formatted text for
/// `.txt` or Open Screenplay Format for `.xml`. Use [`encode_export`] to apply the writer's
/// typography preference or [`encode_format`] to choose among exports with a shared suffix.
pub fn encode(path: &Path, doc: &Document) -> Result<Vec<u8>> {
    doc.validate()?;
    let ext = extension(path);
    if is_legacy_scriptcraft_extension(&ext) {
        return Err(Error::Invalid(
            "The .scriptcraft file family is no longer supported; save as .scrupulous instead."
                .into(),
        ));
    }
    let native = matches!(
        ext.as_str(),
        "scrupulous"
            | "scrupulous-deck"
            | "scrupulous-board"
            | "scrupulous-subs"
            | "json"
            | "scrupulous-recovery"
    );
    if matches!(
        ext.as_str(),
        "scrupulous-deck" | "scrupulous-board" | "scrupulous-subs"
    ) {
        validate_native_document_extension(&ext, doc)?;
    }
    let long_form_export = matches!(
        ext.as_str(),
        "pdf"
            | "epub"
            | "fb2"
            | "abw"
            | "docx"
            | "odt"
            | "rtf"
            | "html"
            | "htm"
            | "dita"
            | "md"
            | "markdown"
            | "txt"
            | "tex"
            | "typ"
            | "adoc"
            | "asciidoc"
            | "org"
            | "rst"
    );
    if !native && !(doc.kind.is_screenplay() || (doc.kind.is_long_form() && long_form_export)) {
        return Err(Error::Invalid(format!(
            "Exporting .{ext} is not supported for {} documents.",
            doc.kind.label()
        )));
    }
    let bytes = match ext.as_str() {
        // These suffixes, including the filename-based .json output, all write the same
        // gzip-compressed single-document envelope. Mode-specific suffixes were checked above.
        "scrupulous"
        | "scrupulous-deck"
        | "scrupulous-board"
        | "scrupulous-subs"
        | "json"
        | "scrupulous-recovery" => encode_native_json(&Native {
            format: "ScriptCraft".into(),
            version: 2,
            document: doc.clone(),
        })?,
        "srt" => subtitle::write_srt(doc).into_bytes(),
        "vtt" => subtitle::write_vtt(doc).into_bytes(),
        "ass" => subtitle::write_ass(doc).into_bytes(),
        "ssa" => subtitle::write_ssa(doc).into_bytes(),
        "fdx" => fdx::write(doc)?.into_bytes(),
        "abw" => abiword::write(doc)?,
        "fountain" => fountain::write(doc).into_bytes(),
        "scrupule" => scruple::write(doc)?.into_bytes(),
        "md" | "markdown" => markdown::write(doc).into_bytes(),
        "trelby" => trelby::write(doc).into_bytes(),
        "txt" => text::write_formatted(doc).into_bytes(),
        "pdf" => pdf::write(doc)?,
        "html" | "htm" => html::write(doc).into_bytes(),
        "dita" => dita::write(doc).into_bytes(),
        "tex" => latex::write(doc).into_bytes(),
        "typ" => typst::write(doc).into_bytes(),
        "adoc" | "asciidoc" => asciidoc::write(doc).into_bytes(),
        "org" => org::write(doc).into_bytes(),
        "rst" => rst::write(doc).into_bytes(),
        "rtf" => rtf::write(doc).into_bytes(),
        "epub" => epub::write(doc)?,
        "fb2" => fb2::write(doc)?,
        "xml" => osf::write(doc).into_bytes(),
        "fadein" => fadein::write(doc)?,
        "docx" => docx::write(doc)?,
        "odt" => odt::write(doc)?,
        "sbx" => studiobinder::write(doc)?,
        "astx" => adobe_story::write(doc)?,
        "celtx" => celtx::write(doc)?,
        "cxscript" => celtx::write_cxscript(doc)?.into_bytes(),
        "highland" => highland::write(doc)?,
        "wdz" => writerduet::write(doc)?,
        _ => {
            return Err(Error::Invalid(
                "Save as .scrupulous, .scrupulous-deck, .scrupulous-board, .scrupulous-subs, .srt, .vtt, .ass, .ssa, .fdx, .abw, .fadein, .fountain, .scrupule, .markdown, .trelby, .txt, .pdf, .html, .dita, .tex, .typ, .adoc, .rtf, .epub, .fb2, .docx, .sbx, .astx, .celtx, .cxscript, .highland, .wdz, or .xml"
                    .into(),
            ));
        }
    };
    // This output-size check belongs to filename-based saves. The explicit dispatcher uses
    // individual serializer limits. Sharing the limit policy would make size acceptance more
    // predictable when callers switch between the two APIs.
    if !matches!(
        ext.as_str(),
        "pdf"
            | "epub"
            | "fb2"
            | "docx"
            | "odt"
            | "sbx"
            | "fadein"
            | "astx"
            | "celtx"
            | "highland"
            | "wdz"
    ) && bytes.len() > MAX_FILE_BYTES
    {
        return Err(Error::Invalid(
            "Serialized document exceeds 16 MiB limit".into(),
        ));
    }
    Ok(bytes)
}

fn is_legacy_scriptcraft_extension(extension: &str) -> bool {
    matches!(
        extension,
        "scriptcraft"
            | "scriptcraft-deck"
            | "scriptcraft-board"
            | "scriptcraft-subs"
            | "scriptcraft-project"
            | "scriptcraft-recovery"
            | "scriptcraft-project-recovery"
            | "scriptcraft-media"
    )
}

/// Encodes a file export using the document's smart quote preference.
pub fn encode_export(path: &Path, doc: &Document) -> Result<Vec<u8>> {
    let document = typography::export_document(doc)?;
    encode(path, &document)
}

/// Converts source bytes using the same filename-based import and export as Scrupulous Studio.
/// The paths provide format and filename context. The caller reads and saves the document bytes.
///
/// ```
/// use std::path::Path;
///
/// let fdx = scrupulous_switcher::convert(
///     Path::new("example.fountain"),
///     b"INT. LAB - DAY\n\nThe door opens.\n",
///     Path::new("example.fdx"),
/// )?;
/// let document = scrupulous_switcher::decode(Path::new("example.fdx"), &fdx)?;
/// assert_eq!(document.paragraphs[0].text, "INT. LAB - DAY");
/// # Ok::<(), scrupulous_switcher::Error>(())
/// ```
pub fn convert(input: &Path, bytes: &[u8], output: &Path) -> Result<Vec<u8>> {
    let document = decode(input, bytes)?;
    encode_export(output, &document)
}

pub(crate) fn project_export_emphasis(document: &Document) -> std::borrow::Cow<'_, Document> {
    use scrupulous_studio_doc::emphasis;
    use std::borrow::Cow;

    if document
        .fdx_source
        .as_ref()
        .is_some_and(|source| !source.editable_emphasis)
        || !document
            .paragraphs
            .iter()
            .any(|paragraph| emphasis::may_contain(&paragraph.text))
    {
        return Cow::Borrowed(document);
    }
    let mut copy = document.clone();
    emphasis::project_document(&mut copy, true);
    Cow::Owned(copy)
}

pub(crate) fn export_style_runs(
    document: &Document,
    paragraph: &scrupulous_studio_doc::Paragraph,
    base: scrupulous_studio_doc::TextStyle,
) -> Vec<(String, scrupulous_studio_doc::TextStyle)> {
    use scrupulous_studio_doc::{TextStyleRange, emphasis};

    let mut runs: Vec<(String, _)> = Vec::new();
    let mut push = |offset, character, inline| {
        let style = emphasis::combine(
            TextStyleRange::at(&paragraph.style_ranges, offset).unwrap_or(base),
            inline,
        );
        if let Some((text, _)) = runs.last_mut().filter(|(_, previous)| *previous == style) {
            text.push(character);
        } else {
            runs.push((character.to_string(), style));
        }
    };
    if !emphasis::may_contain(&paragraph.text)
        || document
            .fdx_source
            .as_ref()
            .is_some_and(|source| !source.editable_emphasis)
    {
        for (offset, character) in paragraph.text.chars().enumerate() {
            push(offset, character, Default::default());
        }
    } else {
        for item in emphasis::styled_chars(&paragraph.text) {
            push(item.source, item.character, item.style);
        }
    }
    if runs.is_empty() {
        runs.push((String::new(), base));
    }
    runs
}

/// Exports a concrete format using the writer's typography preference and encoder defaults.
/// Use [`encode_format_with_options`] for controls that filter content or change text bytes.
pub fn encode_format(format: ExportFormat, doc: &Document) -> Result<Vec<u8>> {
    let document = typography::export_document(doc)?;
    if format == ExportFormat::FadeIn {
        // Preserve Fade In's automatic title-page choice on the default path. This early
        // return also skips the common document-kind check below. Moving that check above
        // this branch would align eligibility while keeping the title-page choice intact.
        return fadein::write(document.as_ref());
    }
    let options = DocumentExportOptions::for_format(format, doc);
    encode_format_prepared(format, document.as_ref(), &options)
}

/// Encodes an export after applying the selected format's options to a temporary document copy.
pub fn encode_format_with_options(
    format: ExportFormat,
    doc: &Document,
    options: &DocumentExportOptions,
) -> Result<Vec<u8>> {
    // Export controls operate on a temporary projection of the document. The live editor model
    // keeps its notes, scene numbers, formatting, and paragraph references after the save.
    let mut document = if let Some(apply_smart_apostrophes) = options.apply_smart_apostrophes
        && apply_smart_apostrophes != doc.writer_preferences.smart_quotes
    {
        let mut source = doc.clone();
        source.writer_preferences.smart_quotes = apply_smart_apostrophes;
        typography::export_document(&source)?.into_owned()
    } else {
        typography::export_document(doc)?.into_owned()
    };

    if let Some(include_title_page) = options.include_title_page {
        document.include_title_page = include_title_page;
    }
    if options.include_notes == Some(false) {
        document.notes.clear();
    } else if options.include_resolved_notes == Some(false) {
        document.notes.retain(|note| !note.resolved);
    }
    if options.include_scene_numbers == Some(false) {
        document.show_scene_numbers = false;
        document.scene_numbers_locked = false;
        for paragraph in &mut document.paragraphs {
            paragraph.scene_number = None;
        }
    }
    if options.preserve_inline_formatting == Some(false) {
        let defaults: Vec<_> = document
            .paragraphs
            .iter()
            .map(|paragraph| document.element_format_ref(paragraph).style)
            .collect();
        for (paragraph, style) in document.paragraphs.iter_mut().zip(defaults) {
            paragraph.style = style;
            paragraph.style_override = false;
            paragraph.style_ranges.clear();
        }
        scrupulous_studio_doc::emphasis::project_document(&mut document, false);
    }
    if options.include_outline_elements == Some(false) {
        document.paragraphs.retain(|paragraph| {
            !matches!(
                paragraph.kind,
                scrupulous_studio_doc::Element::Section | scrupulous_studio_doc::Element::Synopsis
            )
        });
        if matches!(
            format,
            ExportFormat::Fountain
                | ExportFormat::SimplifiedFountain
                | ExportFormat::Scruple
                | ExportFormat::Highland
        ) {
            for paragraph in &mut document.paragraphs {
                paragraph.synopsis.clear();
            }
        }
    }
    if options.include_omitted_scenes == Some(false) {
        // Omission is scene-scoped: remove the omitted heading and following body paragraphs
        // through the next heading, while also dropping any individually omitted paragraphs.
        let mut inside_omitted_scene = false;
        document.paragraphs.retain(|paragraph| {
            if paragraph.kind == scrupulous_studio_doc::Element::SceneHeading {
                inside_omitted_scene = paragraph.omitted;
                !paragraph.omitted
            } else {
                !inside_omitted_scene && !paragraph.omitted
            }
        });
    }
    if options.preserve_page_breaks == Some(false) {
        document
            .paragraphs
            .retain(|paragraph| paragraph.kind != scrupulous_studio_doc::Element::PageBreak);
    }
    if let Some(paper_size) = options.paper_size {
        document.paper = paper_size;
    }
    // Reconcile IDs after all paragraph filters so serializers can validate the export copy
    // and still retain metadata associated with surviving paragraphs and scenes.
    prune_export_references(&mut document);
    if let Some(chapters_start_new_page) = options.chapters_start_new_page {
        if document.kind.is_novel() {
            for definition in &mut document.element_definitions {
                if matches!(definition.name.as_str(), "Chapter Title" | "Part Heading") {
                    definition.start_new_page = chapters_start_new_page;
                }
            }
        }
    }

    if options.include_notes == Some(true)
        && !matches!(
            format,
            ExportFormat::FadeIn
                | ExportFormat::FinalDraft
                | ExportFormat::FinalDraft11
                | ExportFormat::FinalDraft12
                | ExportFormat::FinalDraft13
                | ExportFormat::FinalDraftNative
                | ExportFormat::FinalDraft12Native
                | ExportFormat::FinalDraft13Native
                | ExportFormat::Fountain
                | ExportFormat::SimplifiedFountain
                | ExportFormat::Highland
                | ExportFormat::ScrupulousStudio
        )
        && !document.notes.is_empty()
    {
        // Formats without a note feature receive a labeled text appendix on this export copy;
        // native-note formats keep notes attached to their paragraph or range instead.
        let notes = std::mem::take(&mut document.notes);
        let heading_id = document.allocate_id()?;
        document
            .paragraphs
            .push(scrupulous_studio_doc::Paragraph::new(
                heading_id,
                scrupulous_studio_doc::Element::General,
                "Export Notes",
            ));
        for note in notes {
            let id = document.allocate_id()?;
            let state = if note.resolved {
                "Resolved note"
            } else {
                "Note"
            };
            document
                .paragraphs
                .push(scrupulous_studio_doc::Paragraph::new(
                    id,
                    scrupulous_studio_doc::Element::General,
                    format!("[{state}] {}", note.text),
                ));
        }
    }

    let bytes = encode_format_prepared(format, &document, options)?;
    apply_text_export_options(format, bytes, options)
}

pub(crate) fn prune_export_references(document: &mut Document) {
    // Content filtering can remove paragraph or scene IDs. Drop only associations whose
    // targets disappeared so exported packages never contain dangling model references.
    let paragraph_ids: std::collections::HashSet<_> = document
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.id)
        .collect();
    let scene_ids: std::collections::HashSet<_> = document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == scrupulous_studio_doc::Element::SceneHeading)
        .map(|paragraph| paragraph.id)
        .collect();
    document
        .notes
        .retain(|note| paragraph_ids.contains(&note.paragraph));
    document
        .tags
        .retain(|tag| paragraph_ids.contains(&tag.paragraph));
    document
        .locked_pages
        .retain(|locked_page| paragraph_ids.contains(&locked_page.paragraph));
    document
        .scene_mappings
        .retain(|scene_id, _| scene_ids.contains(scene_id));
    document
        .production
        .retain(|scene_id, _| scene_ids.contains(scene_id));
    document.beats.retain(|beat| {
        beat.scene
            .is_none_or(|scene_id| scene_ids.contains(&scene_id))
    });
    document.schedule.retain(|entry| match entry {
        scrupulous_studio_doc::ScheduleEntry::Scene { scene, .. } => scene_ids.contains(scene),
        scrupulous_studio_doc::ScheduleEntry::Break { .. } => true,
    });
}

fn apply_text_export_options(
    format: ExportFormat,
    bytes: Vec<u8>,
    options: &DocumentExportOptions,
) -> Result<Vec<u8>> {
    // Only formats that opt in can have their complete byte stream rewritten. Package
    // formats may contain XML or text parts whose encodings are owned by their serializers.
    if !format.supports_text_export_options() {
        return Ok(bytes);
    }
    let mut text = String::from_utf8(bytes)
        .map_err(|error| Error::Invalid(format!("Text export is not valid UTF-8: {error}")))?;
    if let Some(line_ending) = options.text_line_ending {
        // Normalize before applying CRLF so mixed source newlines cannot become CRCRLF.
        text = text.replace("\r\n", "\n").replace('\r', "\n");
        if line_ending == ExportLineEnding::CrLf {
            text = text.replace('\n', "\r\n");
        }
    }
    let mut output = text.into_bytes();
    if options.utf8_bom == Some(true) && !output.starts_with(&[0xEF, 0xBB, 0xBF]) {
        output.splice(0..0, [0xEF, 0xBB, 0xBF]);
    }
    Ok(output)
}

fn encode_format_prepared(
    format: ExportFormat,
    doc: &Document,
    options: &DocumentExportOptions,
) -> Result<Vec<u8>> {
    doc.validate()?;
    if !format.supports_document_kind(doc.kind) {
        return Err(Error::Invalid(format!(
            "{} export is not supported for {} documents.",
            format.label(),
            doc.kind.label()
        )));
    }
    // Preparation (title pages, notes, selected content, etc.) happens in a copy before
    // reaching this dispatcher, keeping format encoders focused on their wire format.
    let bytes = match format {
        ExportFormat::AvidScript => avid::write(doc).into_bytes(),
        ExportFormat::AdobeStory => adobe_story::write(doc)?,
        ExportFormat::Celtx => celtx::write(doc)?,
        ExportFormat::Ebook => {
            epub::write_with_options(doc, options.include_navigation_links.unwrap_or(true))?
        }
        ExportFormat::Fb2 => fb2::write(doc)?,
        ExportFormat::FadeIn => fadein::write_with_title_page(doc, options.include_title_page)?,
        ExportFormat::FinalDraft
        | ExportFormat::FinalDraft11
        | ExportFormat::FinalDraft12
        | ExportFormat::FinalDraft13
        | ExportFormat::FinalDraftNative
        | ExportFormat::FinalDraft12Native
        | ExportFormat::FinalDraft13Native => fdx::write_format_with_report(
            doc,
            format,
            options.recalculate_fdx_scenes == Some(true),
        )?
        .xml
        .into_bytes(),
        ExportFormat::FormattedText => {
            if options.page_layout_text == Some(true) {
                text::write_page_layout(doc).into_bytes()
            } else {
                text::write_formatted(doc).into_bytes()
            }
        }
        ExportFormat::Fountain => {
            fountain::write_with_emphasis(doc, options.preserve_inline_formatting != Some(false))
                .into_bytes()
        }
        ExportFormat::Scruple => scruple::write(doc)?.into_bytes(),
        ExportFormat::SimplifiedFountain => fountain::write_simplified_with_emphasis(
            doc,
            options.preserve_inline_formatting != Some(false),
        )
        .into_bytes(),
        ExportFormat::Html => {
            html::write_with_options(doc, options.include_navigation_links.unwrap_or(true))
                .into_bytes()
        }
        ExportFormat::Dita => dita::write(doc).into_bytes(),
        ExportFormat::Latex => latex::write(doc).into_bytes(),
        ExportFormat::Typst => typst::write(doc).into_bytes(),
        ExportFormat::AsciiDoc => asciidoc::write(doc).into_bytes(),
        ExportFormat::Org => org::write(doc).into_bytes(),
        ExportFormat::ReStructuredText => rst::write(doc).into_bytes(),
        ExportFormat::Markdown => markdown::write(doc).into_bytes(),
        ExportFormat::SubRip => subtitle::write_srt(doc).into_bytes(),
        ExportFormat::WebVtt => subtitle::write_vtt(doc).into_bytes(),
        ExportFormat::AdvancedSubStationAlpha => subtitle::write_ass(doc).into_bytes(),
        ExportFormat::SubStationAlpha => subtitle::write_ssa(doc).into_bytes(),
        ExportFormat::Docx => docx::write(doc)?,
        ExportFormat::AbiWord => abiword::write(doc)?,
        ExportFormat::OpenDocumentText => odt::write(doc)?,
        ExportFormat::Highland => highland::write_with_options(doc, options)?,
        ExportFormat::WriterDuet => writerduet::write(doc)?,
        ExportFormat::OpenScheduling => scheduling::write(doc).into_bytes(),
        ExportFormat::StudioBinder => studiobinder::write(doc)?,
        ExportFormat::RichText => rtf::write(doc).into_bytes(),
        ExportFormat::Scrivener => rtf::write_scrivener_with_options(
            doc,
            options.scrivener_split_at_scene_headings.unwrap_or(true),
        )
        .into_bytes(),
        ExportFormat::Trelby => trelby::write(doc).into_bytes(),
        ExportFormat::UnformattedText => text::write_unformatted(doc).into_bytes(),
        ExportFormat::OpenScreenplay => osf::write(doc).into_bytes(),
        ExportFormat::Pdf => pdf::write(doc)?,
        // The dispatch here accepts a document and returns a single payload. Page-image
        // workflows supply rendered pages or write a series of files through other entry points.
        ExportFormat::Png => {
            return Err(Error::Invalid(
                "PNG export writes one image per page through the desktop export workflow.".into(),
            ));
        }
        ExportFormat::Cbz => {
            return Err(Error::Invalid(
                "CBZ export writes rendered WebP page images through the desktop export workflow."
                    .into(),
            ));
        }
        ExportFormat::ZipWebp
        | ExportFormat::ZipPng
        | ExportFormat::ZipJpeg
        | ExportFormat::ZipSvg => {
            return Err(Error::Invalid(
                "Page-image ZIP exports require rendered pages from the export workflow.".into(),
            ));
        }
        ExportFormat::ScrupulousStudio => encode_native_json(&Native {
            format: "ScriptCraft".into(),
            version: 2,
            document: doc.clone(),
        })?,
    };
    Ok(bytes)
}

/// Decode a PDF while reporting page extraction progress. Other formats should continue to use
/// [`decode_format`].
pub fn decode_pdf_with_progress<F>(bytes: &[u8], progress: F) -> Result<Document>
where
    F: FnMut(usize, usize),
{
    if bytes.len() > MAX_PDF_IMPORT_BYTES {
        return Err(Error::Invalid(format!(
            "File exceeds {} MiB limit",
            MAX_PDF_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let document = pdf_import::read_with_progress(bytes, progress)
        .map(|(document, _)| document)
        .or_else(|_| sniff_document(bytes, None))?;
    finish_import(document, bytes)
}

/// Decode only text and embedded screenplay data already present in a PDF. This never invokes
/// scanned-page OCR, so image-only PDFs fail instead of producing recognized text.
pub fn decode_pdf_text_layer(bytes: &[u8]) -> Result<Document> {
    if bytes.len() > MAX_PDF_IMPORT_BYTES {
        return Err(Error::Invalid(format!(
            "File exceeds {} MiB limit",
            MAX_PDF_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let document = pdf_import::read_text_layer(bytes)?;
    finish_import(document, bytes)
}

/// Decode a PDF with cancellable live previews. Errors are returned directly so a
/// cancellation cannot restart the same import through format detection.
pub fn decode_pdf_with_updates<F>(bytes: &[u8], observer: F) -> Result<Document>
where
    F: FnMut(pdf_import::PdfImportEvent<'_>) -> bool,
{
    let (document, _) = pdf_import::read_with_updates(bytes, observer)?;
    finish_import(document, bytes)
}

/// Imports a selected format and uses the source filename for subtitle titles and other
/// format-specific title fallbacks.
pub fn decode_format_with_path(
    format: ImportFormat,
    path: &Path,
    bytes: &[u8],
) -> Result<Document> {
    // Any Supported has filename-specific routing for Org and reStructuredText here. The
    // general call below probes without a path. Passing that hint through automatic detection
    // would let other formats use it to resolve ambiguity as well.
    if format == ImportFormat::AnySupported && extension(path) == "org" {
        let document = org::read(&decode_text(bytes))?;
        return finish_import(document, bytes);
    }
    if format == ImportFormat::AnySupported && extension(path) == "rst" {
        let document = rst::read(&decode_text(bytes))?;
        return finish_import(document, bytes);
    }
    let mut document = decode_format(format, bytes)?;
    markup::set_include_directory(&mut document, path);
    if format == ImportFormat::SubRip {
        set_import_title_from_path(&mut document, Some(path));
    } else if matches!(format, ImportFormat::Dita | ImportFormat::Fb2)
        && matches!(document.title_page.title.trim(), "" | "Untitled Novel")
    {
        set_import_title_from_path(&mut document, Some(path));
    } else if matches!(format, ImportFormat::Png | ImportFormat::Cbz)
        && document.title_page.title.trim().is_empty()
    {
        set_import_title_from_path(&mut document, Some(path));
    }
    Ok(document)
}

/// Imports bytes with a selected adapter or, for `AnySupported`, probes without a filename.
/// Some adapters retry via content detection if the selected parser fails.
pub fn decode_format(format: ImportFormat, bytes: &[u8]) -> Result<Document> {
    finish_import_selected(
        read_selected_format(format, bytes, true)?,
        bytes,
        Some(format.into()),
    )
}

fn check_import_size(bytes: &[u8], max_bytes: usize) -> Result<()> {
    if bytes.len() > max_bytes {
        return Err(Error::Invalid(format!(
            "File exceeds {} MiB limit",
            max_bytes / (1024 * 1024)
        )));
    }
    Ok(())
}

fn read_selected_format(
    format: ImportFormat,
    bytes: &[u8],
    allow_fallback: bool,
) -> Result<Document> {
    let max_bytes = if matches!(
        format,
        ImportFormat::Pdf | ImportFormat::Png | ImportFormat::Cbz
    ) || bytes.starts_with(b"%PDF")
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        MAX_PDF_IMPORT_BYTES
    } else {
        MAX_FILE_BYTES
    };
    check_import_size(bytes, max_bytes)?;
    // Compatibility fallbacks can recover mislabeled input. They also discard the selected
    // adapter's original error and can retry the same parser, as with a PDF signature below.
    // A future fallback could keep that error and retry only when a different format is plausible.
    let recover = |result: Result<Document>| {
        if allow_fallback {
            result.or_else(|_| sniff_document(bytes, None))
        } else {
            result
        }
    };
    match format {
        ImportFormat::AdobeStory => {
            recover(adobe_story::read(bytes))
        }
        ImportFormat::Celtx => recover(celtx::read(bytes)),
        ImportFormat::Epub => epub::read(bytes),
        ImportFormat::Fb2 => fb2::read(bytes),
        ImportFormat::FadeIn => fadein::read(bytes),
        ImportFormat::FinalDraft => recover(fdx::read_bytes(bytes).map(|imported| imported.document)),
        ImportFormat::FormattedText => {
            let text = decode_text(bytes);
            recover(text::read_formatted(&text))
        }
        ImportFormat::Fountain => {
            let text = decode_text(bytes);
            recover(fountain::read(&text))
        }
        ImportFormat::Scruple => scruple::read(&decode_text(bytes)),
        ImportFormat::Markdown if allow_fallback => read_markdown_or_detected_fountain(
            &decode_text(bytes), false, Explicit, &mut ImportTrace::default()
        ),
        ImportFormat::Markdown => markdown::read(&decode_text(bytes)),
        ImportFormat::AsciiDoc => asciidoc_import::read(&decode_text(bytes)),
        ImportFormat::Org => org::read(&decode_text(bytes)),
        ImportFormat::ReStructuredText => rst::read(&decode_text(bytes)),
        ImportFormat::Latex => latex_import::read(&decode_text(bytes)),
        ImportFormat::Highland => highland::read(bytes),
        ImportFormat::WriterDuet => writerduet::read(bytes),
        ImportFormat::Html => recover(html::read_bytes(bytes)),
        ImportFormat::Dita => dita::read_bytes(bytes),
        ImportFormat::Docx => recover(docx::read(bytes)),
        ImportFormat::AbiWord => abiword::read_bytes(bytes),
        ImportFormat::OpenDocumentText => {
            recover(odt::read(bytes))
        }
        ImportFormat::RichText => {
            recover(rtf::read_bytes(bytes))
        }
        ImportFormat::Pdf if pdf_header_offset(bytes).is_some() => pdf_import::read(bytes),
        ImportFormat::Pdf => recover(pdf_import::read(bytes)),
        ImportFormat::Png => png_import::read(bytes),
        ImportFormat::Cbz => cbz_import::read(bytes),
        ImportFormat::Debugging => Err(Error::Invalid(
            "Debugging import requires selecting a PDF and an output .jsonl file in the desktop app.".into(),
        )),
        ImportFormat::PdfDebugBundle => pdf_debug::read_bundle_document(bytes),
        ImportFormat::Scrivener => {
            recover(scrivener::read_bytes(bytes))
        }
        ImportFormat::SubRip => subtitle::read_bytes(bytes, None),
        ImportFormat::StudioBinder => {
            recover(studiobinder::read(bytes))
        }
        ImportFormat::Trelby => {
            let text = decode_text(bytes);
            recover(trelby::read(&text))
        }
        ImportFormat::UnformattedText => {
            let text = decode_text(bytes);
            recover(text::read_unformatted(&text))
        }
        ImportFormat::OpenScreenplay => {
            let text = decode_text(bytes);
            if allow_fallback && fadein::looks_like_xml(&text) {
                fadein::read_xml(&text)
            } else {
                recover(osf::read(&text))
            }
        }
        ImportFormat::AnySupported if allow_fallback => sniff_document(bytes, None),
        ImportFormat::AnySupported => Err(Error::Invalid("Choose a concrete import adapter".into())),
    }
}

pub fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

pub fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn imports_omit_cuts_after_screenplay_classification() {
        use scrupulous_studio_doc::Element;
        let fdx = br#"<FinalDraft DocumentType="Script"><Content>
            <Paragraph Type="Transition"><Text Style="Bold">CUT TO:</Text></Paragraph>
            <Paragraph Type="Scene Heading"><Text>INT. LAB - DAY</Text></Paragraph>
        </Content></FinalDraft>"#;
        let scruple = br#"{"format":"Scruple","version":1}
{"kind":"Transition","text":"CUT TO:"}
{"kind":"SceneHeading","text":"INT. LAB - DAY"}"#;
        let fountain = b"CUT TO:\n\nINT. LAB - DAY\n";
        for (name, format, bytes) in [
            ("draft.fdx", ImportFormat::FinalDraft, fdx.as_slice()),
            ("draft.scrupule", ImportFormat::Scruple, scruple.as_slice()),
            (
                "draft.fountain",
                ImportFormat::Fountain,
                fountain.as_slice(),
            ),
        ] {
            let path = Path::new(name);
            for doc in [
                decode(path, bytes).unwrap(),
                decode_format(format, bytes).unwrap(),
                decode_with_adaptive_document_extension(path, bytes, false).unwrap(),
            ] {
                assert_eq!(doc.paragraphs.len(), 1, "{name}");
                assert_eq!(doc.paragraphs[0].kind, Element::SceneHeading, "{name}");
            }
        }
        let original = crate::scruple::read(std::str::from_utf8(scruple).unwrap()).unwrap();
        let path = Path::new("draft.scrupulous");
        let reopened = decode(path, &encode(path, &original).unwrap()).unwrap();
        assert_eq!(reopened.paragraphs, original.paragraphs);
    }

    #[test]
    fn native_round_trip_and_version_rejection() {
        let d = Document::default();
        let path = Path::new("draft.scrupulous");
        let b = encode(path, &d).unwrap();
        assert!(b.starts_with(&[0x1f, 0x8b]));
        assert_eq!(decode(path, &b).unwrap(), d);
        let mut native: serde_json::Value = decode_native_json(&b).unwrap();
        native["version"] = serde_json::json!(99);
        let unsupported = encode_native_json(&native).unwrap();
        assert!(matches!(
            decode(path, &unsupported),
            Err(Error::Invalid(message)) if message == "Unsupported Scrupulous file version"
        ));
    }

    #[test]
    fn structured_and_detected_imports_expose_editable_emphasis() {
        let fdx = br#"<FinalDraft DocumentType="Script"><Content><Paragraph Type="Action"><Text Style="Bold">Look</Text><Text> at *literal*.</Text></Paragraph></Content></FinalDraft>"#;
        let rtf = br"{\rtf1\ansi Look {\i closely} here.}";
        let markdown = b"Look **closely** and <u>read</u> __this__ and `**literal**`.";
        let cases = [
            (
                "note.fdx",
                ImportFormat::FinalDraft,
                fdx.as_slice(),
                r"**Look** at \*literal\*.",
            ),
            (
                "note.rtf",
                ImportFormat::RichText,
                rtf.as_slice(),
                "Look *closely* here.",
            ),
            (
                "note.md",
                ImportFormat::Markdown,
                markdown.as_slice(),
                r"Look **closely** and _read_ **this** and \*\*literal\*\*.",
            ),
        ];
        for (filename, format, input, expected) in cases {
            let path = Path::new(filename);
            for doc in [
                decode(path, input).unwrap(),
                decode_format_with_path(format, path, input).unwrap(),
                decode_with_adaptive_document_extension(path, input, true).unwrap(),
            ] {
                assert_eq!(doc.paragraphs[0].text, expected, "{filename}");
            }
            let document = decode(path, input).unwrap();
            let encoded = encode(path, &document).unwrap();
            let reopened = decode(path, &encoded).unwrap();
            assert_eq!(reopened.paragraphs[0].text, expected, "{filename}");
            if format == ImportFormat::FinalDraft {
                let native = fdx::read(&decode_text(&encoded)).unwrap();
                assert_eq!(native.paragraphs[0].text, "Look at *literal*.");
            }
        }
    }

    #[test]
    fn oversized_input_is_rejected() {
        assert!(decode(Path::new("x.fdx"), &vec![b' '; MAX_FILE_BYTES + 1]).is_err());
    }

    #[test]
    fn all_export_and_import_formats_round_trip() {
        let mut d = Document::default();
        d.title_page.title = "The Great Round Trip".into();
        d.title_page.author = "A. Writer".into();
        d.paragraphs = vec![
            scrupulous_studio_doc::Paragraph::new(
                1,
                scrupulous_studio_doc::Element::SceneHeading,
                "INT. COFFEE SHOP - DAY",
            ),
            scrupulous_studio_doc::Paragraph::new(
                2,
                scrupulous_studio_doc::Element::Action,
                "Sunlight streams across empty tables.",
            ),
            scrupulous_studio_doc::Paragraph::new(
                3,
                scrupulous_studio_doc::Element::Character,
                "ALEX",
            ),
            scrupulous_studio_doc::Paragraph::new(
                4,
                scrupulous_studio_doc::Element::Parenthetical,
                "(softly)",
            ),
            scrupulous_studio_doc::Paragraph::new(
                5,
                scrupulous_studio_doc::Element::Dialogue,
                "Is anyone here?",
            ),
            scrupulous_studio_doc::Paragraph::new(
                6,
                scrupulous_studio_doc::Element::Transition,
                "FADE OUT.",
            ),
        ];
        d.next_id = 7;

        // 1. Formatted Text
        let txt_bytes = encode_format(ExportFormat::FormattedText, &d).unwrap();
        let txt_doc = decode_format(ImportFormat::FormattedText, &txt_bytes).unwrap();
        assert!(
            txt_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
        );
        assert!(
            txt_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::Character)
        );

        // 2. Unformatted Text
        let plain_bytes = encode_format(ExportFormat::UnformattedText, &d).unwrap();
        let plain_doc = decode_format(ImportFormat::UnformattedText, &plain_bytes).unwrap();
        assert!(
            plain_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
        );

        // 3. HTML
        let html_bytes = encode_format(ExportFormat::Html, &d).unwrap();
        let html_doc = decode_format(ImportFormat::Html, &html_bytes).unwrap();
        assert_eq!(html_doc.paragraphs.len(), d.paragraphs.len());

        // 4. RTF
        let rtf_bytes = encode_format(ExportFormat::RichText, &d).unwrap();
        let rtf_doc = decode_format(ImportFormat::RichText, &rtf_bytes).unwrap();
        assert!(
            rtf_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
        );

        // 5. Scrivener Split RTF
        let sc_bytes = encode_format(ExportFormat::Scrivener, &d).unwrap();
        assert!(String::from_utf8_lossy(&sc_bytes).contains('#'));

        // 6. Open Screenplay Format XML
        let osf_bytes = encode_format(ExportFormat::OpenScreenplay, &d).unwrap();
        let osf_doc = decode_format(ImportFormat::OpenScreenplay, &osf_bytes).unwrap();
        assert_eq!(osf_doc.title_page.title, "The Great Round Trip");
        assert_eq!(osf_doc.paragraphs.len(), d.paragraphs.len());

        // 7. Open Scheduling Format XML
        let sched_bytes = encode_format(ExportFormat::OpenScheduling, &d).unwrap();
        let sched_doc = decode(Path::new("sched.xml"), &sched_bytes).unwrap();
        assert!(
            sched_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
        );

        // 8. Avid Script-Based Editing (.txt)
        let avid_bytes = encode_format(ExportFormat::AvidScript, &d).unwrap();
        let avid_str = String::from_utf8(avid_bytes).unwrap();
        assert!(avid_str.contains("\t\t\tALEX"));
        assert!(avid_str.contains("\t\tIs anyone here?"));

        // 9. EPUB
        let epub_bytes = encode_format(ExportFormat::Ebook, &d).unwrap();
        assert!(epub_bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04])); // valid ZIP
        let entries = zip::unpack(&epub_bytes).unwrap();
        assert!(entries.iter().any(|e| e.path == "mimetype"));
        assert!(entries.iter().any(|e| e.path == "OEBPS/content.opf"));

        // 10. Highland Import
        let highland_zip = zip::pack(&[(
            "document.fountain",
            b"INT. ROOM - NIGHT\n\nRain falls.",
            true,
        )])
        .unwrap();
        let hl_doc = decode_format(ImportFormat::Highland, &highland_zip).unwrap();
        assert_eq!(
            hl_doc.paragraphs[0].kind,
            scrupulous_studio_doc::Element::SceneHeading
        );

        // 11. Adobe Story ASTX Import
        let astx_zip = zip::pack(&[("story.xml", b"<story><scene><heading>INT. VAULT - NIGHT</heading><action>Guards patrol.</action></scene></story>", true)]).unwrap();
        let astx_doc = decode_format(ImportFormat::AdobeStory, &astx_zip).unwrap();
        assert_eq!(astx_doc.paragraphs[0].text, "INT. VAULT - NIGHT");

        // 12. Celtx Import
        let celtx_zip = zip::pack(&[(
            "script.html",
            b"<p class=\"sceneheading\">INT. LAB - DAY</p><p class=\"action\">Flasks bubble.</p>",
            true,
        )])
        .unwrap();
        let celtx_doc = decode_format(ImportFormat::Celtx, &celtx_zip).unwrap();
        assert_eq!(celtx_doc.paragraphs[0].text, "INT. LAB - DAY");

        // 13. Microsoft Word (.docx)
        let docx_bytes = encode_format(ExportFormat::Docx, &d).unwrap();
        assert!(docx_bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        let docx_doc = decode_format(ImportFormat::Docx, &docx_bytes).unwrap();
        assert!(
            docx_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
        );
        assert!(
            docx_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::Character)
        );
        assert!(
            docx_doc
                .paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::Dialogue)
        );

        // 14. StudioBinder (.sbx)
        let sbx_bytes = encode_format(ExportFormat::StudioBinder, &d).unwrap();
        assert!(sbx_bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        let sbx_doc = decode_format(ImportFormat::StudioBinder, &sbx_bytes).unwrap();
        assert_eq!(sbx_doc.title_page.title, "The Great Round Trip");
        assert_eq!(sbx_doc.paragraphs.len(), d.paragraphs.len());
        assert_eq!(sbx_doc.paragraphs[0].text, "INT. COFFEE SHOP - DAY");

        // 15. Fade In Pro (.fadein)
        let fadein_bytes = encode_format(ExportFormat::FadeIn, &d).unwrap();
        assert!(fadein_bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        let fadein_doc = decode_format(ImportFormat::FadeIn, &fadein_bytes).unwrap();
        assert_eq!(fadein_doc.title_page.title, "The Great Round Trip");
        assert_eq!(fadein_doc.title_page.author, "A. Writer");
        assert_eq!(fadein_doc.paragraphs.len(), d.paragraphs.len());
        assert_eq!(fadein_doc.paragraphs[0].text, "INT. COFFEE SHOP - DAY");

        // 16. Trelby (.trelby)
        let trelby_bytes = encode_format(ExportFormat::Trelby, &d).unwrap();
        assert!(trelby_bytes.starts_with(&[0xef, 0xbb, 0xbf]));
        let trelby_doc = decode_format(ImportFormat::Trelby, &trelby_bytes).unwrap();
        assert_eq!(trelby_doc.title_page.title, "The Great Round Trip");
        assert_eq!(trelby_doc.title_page.author, "A. Writer");
        assert_eq!(trelby_doc.paragraphs.len(), d.paragraphs.len());
        assert_eq!(trelby_doc.paragraphs[0].text, "INT. COFFEE SHOP - DAY");

        // 17. Any Supported Document import
        let any_docx = decode_format(ImportFormat::AnySupported, &docx_bytes).unwrap();
        assert_eq!(any_docx.paragraphs.len(), docx_doc.paragraphs.len());
        let any_sbx = decode_format(ImportFormat::AnySupported, &sbx_bytes).unwrap();
        assert_eq!(any_sbx.paragraphs.len(), sbx_doc.paragraphs.len());
        let any_fadein = decode_format(ImportFormat::AnySupported, &fadein_bytes).unwrap();
        assert_eq!(any_fadein.paragraphs.len(), fadein_doc.paragraphs.len());
        let any_trelby = decode_format(ImportFormat::AnySupported, &trelby_bytes).unwrap();
        assert_eq!(any_trelby.paragraphs.len(), trelby_doc.paragraphs.len());
    }

    #[test]
    fn utf8_bom_decoding() {
        let fountain_src = "INT. COFFEE SHOP - DAY\n\nALEX\nGood morning.";
        let mut bom_bytes = vec![0xef, 0xbb, 0xbf];
        bom_bytes.extend_from_slice(fountain_src.as_bytes());

        let doc = decode(Path::new("script.fountain"), &bom_bytes).unwrap();
        assert_eq!(doc.paragraphs.len(), 3);
        assert_eq!(
            doc.paragraphs[0].kind,
            scrupulous_studio_doc::Element::SceneHeading
        );
        assert_eq!(doc.paragraphs[0].text, "INT. COFFEE SHOP - DAY");
        assert_eq!(
            doc.paragraphs[1].kind,
            scrupulous_studio_doc::Element::Character
        );
        assert_eq!(doc.paragraphs[1].text, "ALEX");
        assert_eq!(
            doc.paragraphs[2].kind,
            scrupulous_studio_doc::Element::Dialogue
        );
        assert_eq!(doc.paragraphs[2].text, "Good morning.");

        // Also test FDX with UTF-8 BOM
        let fdx_xml = r#"<?xml version="1.0" encoding="UTF-8"?><FinalDraft DocumentType="Script" Template="No" Version="5"><Content><Paragraph Type="Scene Heading"><Text>INT. OFFICE - DAY</Text></Paragraph></Content></FinalDraft>"#;
        let mut fdx_bom = vec![0xef, 0xbb, 0xbf];
        fdx_bom.extend_from_slice(fdx_xml.as_bytes());
        let fdx_doc = decode(Path::new("test.fdx"), &fdx_bom).unwrap();
        assert_eq!(fdx_doc.paragraphs[0].text, "INT. OFFICE - DAY");
    }

    #[test]
    fn utf16_le_and_be_decoding() {
        let fountain_src = "INT. LIVING ROOM - NIGHT\n\nRain beats against the glass.";

        // UTF-16 LE with BOM
        let mut le_bytes = vec![0xff, 0xfe];
        for u in fountain_src.encode_utf16() {
            le_bytes.extend_from_slice(&u.to_le_bytes());
        }
        let doc_le = decode(Path::new("script.fountain"), &le_bytes).unwrap();
        assert_eq!(doc_le.paragraphs[0].text, "INT. LIVING ROOM - NIGHT");
        assert_eq!(doc_le.paragraphs[1].text, "Rain beats against the glass.");

        // UTF-16 BE with BOM
        let mut be_bytes = vec![0xfe, 0xff];
        for u in fountain_src.encode_utf16() {
            be_bytes.extend_from_slice(&u.to_be_bytes());
        }
        let doc_be = decode(Path::new("script.fountain"), &be_bytes).unwrap();
        assert_eq!(doc_be.paragraphs[0].text, "INT. LIVING ROOM - NIGHT");
        assert_eq!(doc_be.paragraphs[1].text, "Rain beats against the glass.");
    }

    #[test]
    fn windows_1252_smart_quotes_decoding() {
        // 0x91 = ‘, 0x92 = ’, 0x93 = “, 0x94 = ”, 0x96 = –, 0x97 = —, 0xc9 = É, 0xe9 = é
        let cp1252_bytes =
            b"INT. CAF\xc9 - DAY\n\nALEX\nIt\x92s \x93magic\x94 \x96 really\x97yes, caf\xe9.";
        let doc = decode(Path::new("test.fountain"), cp1252_bytes).unwrap();
        assert_eq!(doc.paragraphs[0].text, "INT. CAFÉ - DAY");
        assert_eq!(doc.paragraphs[1].text, "ALEX");
        assert_eq!(doc.paragraphs[2].text, "It’s “magic” – really—yes, café.");
    }

    #[test]
    fn docx_word_styles_and_runs_import() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="SceneHeading"/></w:pPr>
      <w:r><w:rPr><w:b/></w:rPr><w:t>INT. BOARDROOM - DAY</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Action"/></w:pPr>
      <w:r><w:rPr><w:i/></w:rPr><w:t>Tension</w:t></w:r>
      <w:r><w:t xml:space="preserve"> fills the room.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Character"/></w:pPr>
      <w:r><w:t>ELENA</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Parenthetical"/></w:pPr>
      <w:r><w:t>(whispering)</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Dialogue"/></w:pPr>
      <w:r><w:t>We have to act now.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Transition"/></w:pPr>
      <w:r><w:t>CUT TO:</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:br w:type="page"/></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="SceneHeading"/></w:pPr>
      <w:r><w:t>EXT. STREET - NIGHT</w:t></w:r>
    </w:p>
  </w:body>
</w:document>"#;

        let docx_zip = zip::pack(&[
            ("[Content_Types].xml", b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"></Types>", true),
            ("word/document.xml", xml.as_bytes(), true),
        ]).unwrap();

        let doc = decode(Path::new("styled.docx"), &docx_zip).unwrap();
        assert_eq!(doc.paragraphs.len(), 8);
        assert_eq!(
            doc.paragraphs[0].kind,
            scrupulous_studio_doc::Element::SceneHeading
        );
        assert_eq!(doc.paragraphs[0].text, "INT. BOARDROOM - DAY");
        assert!(doc.paragraphs[0].style.bold);

        assert_eq!(
            doc.paragraphs[1].kind,
            scrupulous_studio_doc::Element::Action
        );
        assert_eq!(doc.paragraphs[1].text, "*Tension* fills the room.");
        let saved = encode_format(ExportFormat::Docx, &doc).unwrap();
        let reopened = decode_format(ImportFormat::Docx, &saved).unwrap();
        assert_eq!(reopened.paragraphs[1].text, doc.paragraphs[1].text);

        assert_eq!(
            doc.paragraphs[2].kind,
            scrupulous_studio_doc::Element::Character
        );
        assert_eq!(doc.paragraphs[2].text, "ELENA");

        assert_eq!(
            doc.paragraphs[3].kind,
            scrupulous_studio_doc::Element::Parenthetical
        );
        assert_eq!(doc.paragraphs[3].text, "(whispering)");

        assert_eq!(
            doc.paragraphs[4].kind,
            scrupulous_studio_doc::Element::Dialogue
        );
        assert_eq!(doc.paragraphs[4].text, "We have to act now.");

        assert_eq!(
            doc.paragraphs[5].kind,
            scrupulous_studio_doc::Element::Transition
        );
        assert_eq!(doc.paragraphs[5].text, "CUT TO:");

        assert_eq!(
            doc.paragraphs[6].kind,
            scrupulous_studio_doc::Element::PageBreak
        );

        assert_eq!(
            doc.paragraphs[7].kind,
            scrupulous_studio_doc::Element::SceneHeading
        );
        assert_eq!(doc.paragraphs[7].text, "EXT. STREET - NIGHT");
    }

    #[test]
    fn rtf_unicode_and_hex_escapes_import() {
        let rtf_content = r#"{\rtf1\ansi\deff0
{\fonttbl{\f0 Courier;}}
\f0\fs24
\b INT. LIBRARY - DAY\b0\par
Silence is heavy.\par
\qc SARAH\ql\par
\qc (smiling)\ql\par
It\'92s \u8220?amazing\u8221?!\par
\qr FADE OUT.\ql\par
}"#;
        let doc = decode(Path::new("test.rtf"), rtf_content.as_bytes()).unwrap();
        assert_eq!(
            doc.paragraphs[0].kind,
            scrupulous_studio_doc::Element::SceneHeading
        );
        assert_eq!(doc.paragraphs[0].text, "INT. LIBRARY - DAY");
        assert_eq!(
            doc.paragraphs[1].kind,
            scrupulous_studio_doc::Element::Action
        );
        assert_eq!(doc.paragraphs[1].text, "Silence is heavy.");
        assert_eq!(
            doc.paragraphs[2].kind,
            scrupulous_studio_doc::Element::Character
        );
        assert_eq!(doc.paragraphs[2].text, "SARAH");
        assert_eq!(
            doc.paragraphs[3].kind,
            scrupulous_studio_doc::Element::Parenthetical
        );
        assert_eq!(doc.paragraphs[3].text, "(smiling)");
        assert_eq!(
            doc.paragraphs[4].kind,
            scrupulous_studio_doc::Element::Dialogue
        );
        assert_eq!(doc.paragraphs[4].text, "It’s “amazing”!");
        assert_eq!(
            doc.paragraphs[5].kind,
            scrupulous_studio_doc::Element::Transition
        );
        assert_eq!(doc.paragraphs[5].text, "FADE OUT.");
    }

    #[test]
    fn mismatched_and_missing_extension_sniffing() {
        // 1. Final Draft XML inside a file named .txt
        let fdx_content = r#"<?xml version="1.0" encoding="UTF-8"?><FinalDraft DocumentType="Script" Template="No" Version="5"><Content><Paragraph Type="Scene Heading"><Text>INT. SUBWAY - DAY</Text></Paragraph></Content></FinalDraft>"#;
        let doc1 = decode(Path::new("misnamed.txt"), fdx_content.as_bytes()).unwrap();
        assert_eq!(
            doc1.paragraphs[0].kind,
            scrupulous_studio_doc::Element::SceneHeading
        );
        assert_eq!(doc1.paragraphs[0].text, "INT. SUBWAY - DAY");

        // 2. RTF inside a file named .txt
        let rtf_content = "{\\rtf1\\ansi INT. TUNNEL - NIGHT\\par Lights flicker.\\par}";
        let doc2 = decode(Path::new("script.txt"), rtf_content.as_bytes()).unwrap();
        assert_eq!(
            doc2.paragraphs[0].kind,
            scrupulous_studio_doc::Element::SceneHeading
        );
        assert_eq!(doc2.paragraphs[0].text, "INT. TUNNEL - NIGHT");

        // 3. Word .docx zip inside a file named .doc or with no extension
        let docx_zip = zip::pack(&[
            ("word/document.xml", b"<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p><w:pPr><w:pStyle w:val=\"SceneHeading\"/></w:pPr><w:r><w:t>INT. BUNKER - NIGHT</w:t></w:r></w:p></w:body></w:document>", true),
        ]).unwrap();
        let doc3 = decode(Path::new("legacy.doc"), &docx_zip).unwrap();
        assert_eq!(doc3.paragraphs[0].text, "INT. BUNKER - NIGHT");

        let doc4 = decode(Path::new("no_extension_docx"), &docx_zip).unwrap();
        assert_eq!(doc4.paragraphs[0].text, "INT. BUNKER - NIGHT");

        // 4. File with no extension containing Fountain
        let fountain_src = "INT. ROOFTOP - DUSK\n\nWind howls.";
        let doc5 = decode(Path::new("unnamed_file"), fountain_src.as_bytes()).unwrap();
        assert_eq!(doc5.paragraphs[0].text, "INT. ROOFTOP - DUSK");

        // 5. Zipped FDX file with .fdx or .zip extension
        let fdx_zip = zip::pack(&[("script.fdx", fdx_content.as_bytes(), true)]).unwrap();
        let doc6 = decode(Path::new("zipped.fdx"), &fdx_zip).unwrap();
        assert_eq!(doc6.paragraphs[0].text, "INT. SUBWAY - DAY");

        let doc7 = decode(Path::new("archive.zip"), &fdx_zip).unwrap();
        assert_eq!(doc7.paragraphs[0].text, "INT. SUBWAY - DAY");
    }

    #[test]
    fn scrivener_and_celtx_improvements() {
        // Scrivener natural numeric sorting: doc_2, doc_10, doc_1
        let scriv_zip = zip::pack(&[
            (
                "project.scrivx",
                b"<ScrivenerProject></ScrivenerProject>",
                true,
            ),
            (
                "Files/Docs/10_doc.rtf",
                b"{\\rtf1\\ansi Scene Ten\\par}",
                true,
            ),
            (
                "Files/Docs/2_doc.rtf",
                b"{\\rtf1\\ansi Scene Two\\par}",
                true,
            ),
            (
                "Files/Docs/1_doc.rtf",
                b"{\\rtf1\\ansi Scene One\\par}",
                true,
            ),
        ])
        .unwrap();
        let scriv_doc = decode_format(ImportFormat::Scrivener, &scriv_zip).unwrap();
        assert_eq!(scriv_doc.paragraphs.len(), 3);
        assert_eq!(scriv_doc.paragraphs[0].text, "Scene One");
        assert_eq!(scriv_doc.paragraphs[1].text, "Scene Two");
        assert_eq!(scriv_doc.paragraphs[2].text, "Scene Ten");

        // Celtx archive with legacy "script" entry without extension
        let celtx_zip = zip::pack(&[(
            "script",
            b"INT. LAB - NIGHT\n\nMicroscope slides break.",
            true,
        )])
        .unwrap();
        let celtx_doc = decode_format(ImportFormat::Celtx, &celtx_zip).unwrap();
        assert_eq!(celtx_doc.paragraphs[0].text, "INT. LAB - NIGHT");
    }
}
