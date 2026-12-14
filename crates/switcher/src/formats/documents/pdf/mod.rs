//! Final Draft 12/13-style font-embedded, selectable PDF output with full metadata,
//! scene outlines/bookmarks, header/footer zones, watermarking, scene numbers, and revision colors.

mod anti_ai;
mod encryption;
mod options;
mod raster;
mod writer;

pub(crate) use encryption::apply_pdf_password;

pub use options::{
    PdfExportOptions, PdfLinePitch, PdfPassword, WatermarkLayer, WatermarkOptions,
    WatermarkOrientation, WatermarkPages, WatermarkPosition,
};
pub use raster::{
    RasterPdfMode, RasterPdfWriter, write_image_based, write_raster_pdf,
    write_raster_pdf_with_options,
};
pub use writer::{
    PdfPreview, RunningTextLine, WatermarkNoiseStamp, preview_with_options,
    watermark_noise_stamps_for_preview, write, write_distribution_copies, write_title_page,
    write_with_options,
};
