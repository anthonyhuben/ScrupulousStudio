use super::{PdfExportOptions, anti_ai, apply_pdf_password};
use crate::{Error, Result};
use krilla::{geom::Size, image::Image, metadata::Metadata, page::PageSettings};
use scrupulous_studio_doc::{Document, DocumentKind};

/// Selects whether a raster PDF includes screen interference and invisible notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterPdfMode {
    ImageBased,
    AntiAi,
}

impl RasterPdfMode {
    pub fn supports_document_kind(self, kind: DocumentKind) -> bool {
        kind.is_screenplay() || (self == Self::AntiAi && kind.is_long_form())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ImageBased => "Image-Based PDF",
            Self::AntiAi => "PDF (Anti-AI Encryption)",
        }
    }

    pub fn export_title(self) -> &'static str {
        match self {
            Self::ImageBased => "Export PDF (Image-Based)",
            Self::AntiAi => "Export PDF (Anti-AI Encryption)",
        }
    }
}

/// Creates a PDF whose pages contain only full-page PNG images, with no selectable text.
pub fn write_image_based(d: &Document, page_pngs: &[Vec<u8>]) -> Result<Vec<u8>> {
    write_raster_pdf(d, page_pngs, RasterPdfMode::ImageBased)
}

/// Creates a PDF from page images, optionally adding a screen layer and invisible notices.
pub fn write_raster_pdf(
    d: &Document,
    page_pngs: &[Vec<u8>],
    mode: RasterPdfMode,
) -> Result<Vec<u8>> {
    write_raster_pdf_with_options(d, page_pngs, mode, &PdfExportOptions::default())
}

/// Creates a raster PDF and applies the requested PDF security options.
pub fn write_raster_pdf_with_options(
    d: &Document,
    page_pngs: &[Vec<u8>],
    mode: RasterPdfMode,
    options: &PdfExportOptions,
) -> Result<Vec<u8>> {
    let mut writer = RasterPdfWriter::new(d, page_pngs.len(), mode)?;
    for png in page_pngs {
        writer.add_page(png)?;
    }
    writer.finish_with_options(options)
}

/// Assemble a raster PDF one page at a time so callers can report progress between pages.
pub struct RasterPdfWriter {
    output: RasterPdfOutput,
    page_count: usize,
    written: usize,
}

enum RasterPdfOutput {
    ImageBased {
        pdf: Box<krilla::Document>,
        settings: PageSettings,
        size: Size,
    },
    AntiAi(anti_ai::Writer),
}

impl RasterPdfWriter {
    pub fn new(d: &Document, page_count: usize, mode: RasterPdfMode) -> Result<Self> {
        d.validate()?;
        if page_count == 0 {
            return Err(Error::Invalid(format!(
                "There are no rendered pages to export as a {}.",
                mode.label()
            )));
        }

        let (width, height) = d.paper.size();
        let output = match mode {
            RasterPdfMode::AntiAi => {
                RasterPdfOutput::AntiAi(anti_ai::Writer::new((width, height), page_count)?)
            }
            RasterPdfMode::ImageBased => {
                let settings = PageSettings::from_wh(width, height)
                    .ok_or_else(|| Error::Invalid("Invalid paper size".into()))?;
                let size = Size::from_wh(width, height)
                    .ok_or_else(|| Error::Invalid("Invalid paper size".into()))?;
                let mut pdf = krilla::Document::new();
                let mut metadata = Metadata::new()
                    .creator("Scrupulous Image-Based Export".into())
                    .producer("Scrupulous".into());
                if !d.title_page.title.trim().is_empty() {
                    metadata = metadata.title(d.title_page.title.trim().to_string());
                }
                pdf.set_metadata(metadata);
                RasterPdfOutput::ImageBased {
                    pdf: Box::new(pdf),
                    settings,
                    size,
                }
            }
        };
        Ok(Self {
            output,
            page_count,
            written: 0,
        })
    }

    pub fn add_page(&mut self, png: &[u8]) -> Result<()> {
        if self.written == self.page_count {
            return Err(Error::Invalid(
                "Too many pages supplied for PDF export.".into(),
            ));
        }
        match &mut self.output {
            RasterPdfOutput::ImageBased {
                pdf,
                settings,
                size,
            } => {
                let image = Image::from_png(png.to_vec().into(), true).map_err(Error::Invalid)?;
                let mut page = pdf.start_page_with(settings.clone());
                let mut surface = page.surface();
                surface.draw_image(image, *size);
                surface.finish();
                page.finish();
            }
            RasterPdfOutput::AntiAi(writer) => writer.add_page(self.written, png)?,
        }
        self.written += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        // The caller declares the page count before supplying images. Check it here so a
        // renderer that stops early cannot finalize and return an incomplete document.
        if self.written != self.page_count {
            return Err(Error::Invalid(
                "PDF export is missing rendered pages.".into(),
            ));
        }
        match self.output {
            RasterPdfOutput::ImageBased { pdf, .. } => pdf.finish().map_err(|error| {
                Error::Invalid(format!(
                    "{} export failed: {error:?}",
                    RasterPdfMode::ImageBased.label()
                ))
            }),
            RasterPdfOutput::AntiAi(writer) => Ok(writer.finish()),
        }
    }

    pub fn finish_with_options(self, options: &PdfExportOptions) -> Result<Vec<u8>> {
        let bytes = self.finish()?;
        if let Some(password) = &options.password {
            apply_pdf_password(&bytes, password)
        } else {
            Ok(bytes)
        }
    }
}
