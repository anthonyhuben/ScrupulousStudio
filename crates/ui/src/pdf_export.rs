//! PDF output settings, staged independently of the document.
use crate::{
    ControlRects, FileAction, Id, ScriptApp,
    icons::Icon,
    inspector::section_header,
    settings_window::{self as settings, SettingsWindow},
    theme::Palette,
};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, UiBuilder, Vec2};
use scrupulous_studio_doc::{Document, Element, Paper, TitleAlignment, TitleField};
use scrupulous_switcher::pdf::{
    PdfExportOptions, PdfLinePitch, PdfPassword, RasterPdfMode, WatermarkLayer, WatermarkOptions,
    WatermarkOrientation, WatermarkPages, WatermarkPosition,
};

pub(crate) struct PdfExportWindow {
    document: Id,
    raster_mode: Option<RasterPdfMode>,
    pub tab: usize,
    pub options: PdfExportOptions,
    password_enabled: bool,
    password: String,
    password_visible: bool,
    password_copied: bool,
    pub watermark_enabled: bool,
    pub watermark_text: String,
    preview: Option<scrupulous_switcher::pdf::PdfPreview>,
    preview_key: Option<String>,
    preview_error: Option<String>,
    title_image: Option<(u64, egui::TextureHandle)>,
    title_image_key: Option<u64>,
    preview_page: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct PrintFormatIssue {
    paragraph: Id,
    offset: usize,
    location: String,
    detail: String,
    excerpt: String,
}

pub(crate) struct PrintFormatReview {
    document: Id,
    issues: Vec<PrintFormatIssue>,
    target: PrintReviewTarget,
}

#[derive(Clone, Copy)]
enum PrintReviewTarget {
    PdfExportOptions(Option<RasterPdfMode>),
    FileAction(FileAction),
}

const MAX_PRINT_FORMAT_ISSUES: usize = 100;
const REVIEW_HEADER_HEIGHT: f32 = 56.0;
const REVIEW_CONTEXT_HEIGHT: f32 = 28.0;
const REVIEW_FOOTER_HEIGHT: f32 = 52.0;

impl ScriptApp {
    pub fn open_pdf_export_options(&mut self) {
        if !self.has_document()
            || !(self.session.document.kind.is_screenplay()
                || self.session.document.kind.is_long_form())
            || self.pdf_export.is_some()
        {
            return;
        }
        if self.begin_print_format_review(PrintReviewTarget::PdfExportOptions(None)) {
            return;
        }
        self.open_pdf_export_options_without_scan(None);
    }

    pub fn open_raster_pdf_export_options(&mut self, mode: RasterPdfMode) {
        if !self.has_document()
            || !mode.supports_document_kind(self.session.document.kind)
            || self.pdf_export.is_some()
        {
            return;
        }
        if self.begin_print_format_review(PrintReviewTarget::PdfExportOptions(Some(mode))) {
            return;
        }
        self.open_pdf_export_options_without_scan(Some(mode));
    }

    pub fn begin_direct_pdf_format_review(&mut self, action: FileAction) -> bool {
        if std::mem::take(&mut self.skip_format_scan_once) {
            return false;
        }
        self.begin_print_format_review(PrintReviewTarget::FileAction(action))
    }

    fn begin_print_format_review(&mut self, target: PrintReviewTarget) -> bool {
        if !self.session.document.kind.is_screenplay() {
            return false;
        }
        if !self.writer_preferences.scan_format_errors_before_printing {
            return false;
        }
        let issues = scan_format_issues(&self.session.document);
        if issues.is_empty() {
            return false;
        }
        self.print_format_review = Some(PrintFormatReview {
            document: self.active_document,
            issues,
            target,
        });
        true
    }

    fn open_pdf_export_options_without_scan(&mut self, raster_mode: Option<RasterPdfMode>) {
        if !self.has_document()
            || !(self.session.document.kind.is_screenplay()
                || self.session.document.kind.is_long_form())
            || self.pdf_export.is_some()
        {
            return;
        }
        let document = &self.session.document;
        self.pending_pdf_export = None;
        self.pdf_export = Some(PdfExportWindow {
            document: self.active_document,
            raster_mode,
            tab: 0,
            options: PdfExportOptions {
                apply_smart_apostrophes: Some(document.writer_preferences.smart_quotes),
                preserve_inline_formatting: Some(true),
                include_title_page: Some(document.include_title_page),
                revised_pages_only: Some(document.revision_settings.revised_pages_only),
                colored_pages: Some(document.revision_settings.pdf_page_colors),
                paper: Some(document.paper),
                // Printing scene numbers is an explicit export choice, independent of the
                // document's scene-number display setting.
                include_scene_numbers: Some(false),
                preserve_page_breaks: Some(true),
                include_notes: false,
                include_resolved_notes: true,
                include_omitted_scenes: true,
                chapters_start_new_page: document.kind.is_novel().then(|| {
                    document
                        .element_definitions
                        .iter()
                        .find(|definition| definition.name == "Chapter Title")
                        .is_none_or(|definition| definition.start_new_page)
                }),
                ..Default::default()
            },
            password_enabled: false,
            password: String::new(),
            password_visible: false,
            password_copied: false,
            watermark_enabled: false,
            watermark_text: "CONFIDENTIAL".into(),
            preview: None,
            preview_key: None,
            preview_error: None,
            title_image: None,
            title_image_key: None,
            preview_page: 0,
        });
    }

    /// Consume the settings confirmed by Export PDF, bound to the current document.
    pub fn take_pdf_export_options(&mut self) -> Option<PdfExportOptions> {
        self.pending_pdf_export
            .take()
            .filter(|(document, _)| {
                self.has_document()
                    && *document == self.active_document
                    && (self.session.document.kind.is_screenplay()
                        || self.session.document.kind.is_long_form())
            })
            .map(|(_, options)| options)
    }

    pub fn pdf_export_filename(&self) -> String {
        let title: String = self
            .session
            .document
            .title_page
            .title
            .chars()
            .filter(|c| !c.is_control())
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    c
                }
            })
            .take(100)
            .collect();
        let title = title.trim().trim_matches('.');
        if title.is_empty() {
            if self.session.document.kind.is_novel() {
                "Novel.pdf".into()
            } else if self.session.document.kind.is_academic_writing() {
                "Academic Paper.pdf".into()
            } else {
                "Screenplay.pdf".into()
            }
        } else {
            format!("{title}.pdf")
        }
    }

    pub(crate) fn pdf_export_window(&mut self, ctx: &egui::Context) {
        self.print_format_review_window(ctx);
        let Some(mut state) = self.pdf_export.take() else {
            return;
        };
        if !self.has_document() || state.document != self.active_document {
            return;
        }
        if state.tab == 2 {
            let mut preview_options = state.options.clone();
            if state.watermark_enabled {
                let mut watermark = preview_watermark_options(&state);
                watermark.text = state.watermark_text.trim().to_owned();
                watermark.opacity = state.options.watermark_opacity;
                preview_options.watermark = None;
                preview_options.watermark_options = Some(watermark);
            } else {
                preview_options.watermark = None;
                preview_options.watermark_options = None;
            }
            let key = format!(
                "{}:{:?}:{preview_options:?}",
                self.session.generation, self.session.document.writer_preferences.markup,
            );
            if state.preview_key.as_deref() != Some(key.as_str()) {
                match scrupulous_switcher::pdf::preview_with_options(
                    &self.session.document,
                    &preview_options,
                ) {
                    Ok(preview) => {
                        state.preview = Some(preview);
                        state.preview_error = None;
                    }
                    Err(error) => {
                        state.preview = None;
                        state.preview_error = Some(error.to_string());
                    }
                }
                state.preview_key = Some(key);
                state.preview_page = 0;
            }
        } else {
            state.preview_key = None;
        }
        let palette = self.palette();
        let accent = self.inspector_accent();
        let layout = SettingsWindow::new(ctx, 1080.0, 610.0);
        let paper = self.session.document.paper.label();
        let pages = state
            .preview
            .as_ref()
            .filter(|_| state.tab == 2)
            .map_or(self.session.layout.pages.len(), |preview| {
                preview.pages.len() + usize::from(preview.include_title_page)
            });
        let detail = format!(
            "{pages} page{} · {paper}",
            if pages == 1 { "" } else { "s" }
        );
        let mut close = false;
        let mut export = false;
        let modal = layout
            .modal(ctx, "pdf-export-options-window", palette)
            .show(ctx, |ui| {
                layout.begin(ui, palette, accent);
                close = settings::header(
                    ui,
                    match state.raster_mode {
                        Some(RasterPdfMode::AntiAi) => RasterPdfMode::AntiAi.label(),
                        Some(RasterPdfMode::ImageBased) => "Image-Based PDF Options",
                        None => "Export Options",
                    },
                    "PDF Export Close",
                    &mut self.control_rects,
                    palette,
                );
                settings::tabs(
                    ui,
                    &[
                        (Icon::Print, "Document"),
                        (Icon::ScriptPage, "Watermark"),
                        (Icon::PageView, "Preview"),
                    ],
                    &mut state.tab,
                    "PDF Export Tab",
                    &mut self.control_rects,
                    palette,
                    accent,
                );
                settings::context(
                    ui,
                    if state.password_enabled {
                        "PASSWORD-PROTECTED PDF"
                    } else {
                        match state.raster_mode {
                            Some(RasterPdfMode::AntiAi) => "UNENCRYPTED PDF",
                            Some(RasterPdfMode::ImageBased) => "IMAGE-BASED PDF",
                            None => "PDF EXPORT",
                        }
                    },
                    if state.raster_mode == Some(RasterPdfMode::AntiAi) {
                        "AI may still read the page images"
                    } else {
                        &detail
                    },
                    palette,
                    accent,
                );
                let body = layout.body(ui);
                self.control_rects.insert("PDF Export Content".into(), body);
                let mut content = ui.new_child(UiBuilder::new().max_rect(body));
                content.set_clip_rect(body.intersect(ui.clip_rect()));
                settings::scroll(
                    &mut content,
                    ("pdf-export-content", state.tab),
                    |ui| match state.tab {
                        0 => document_options(
                            ui,
                            &mut state,
                            &mut self.control_rects,
                            palette,
                            accent,
                            self.session.document.kind,
                        ),
                        1 => watermark_options(
                            ui,
                            &mut state,
                            &mut self.control_rects,
                            palette,
                            accent,
                        ),
                        _ => pdf_preview_options(ui, &mut state, palette),
                    },
                );
                let password_length = state.password.chars().count();
                let password_valid = !state.password_enabled
                    || (1..=PdfPassword::MAX_LENGTH).contains(&password_length);
                let valid = (!state.watermark_enabled || !state.watermark_text.trim().is_empty())
                    && password_valid;
                let result = footer(
                    ui,
                    valid,
                    &mut self.control_rects,
                    palette,
                    accent,
                    state.raster_mode,
                );
                close |= result.0;
                export = result.1;
            });
        self.control_rects
            .insert("PDF Export Window".into(), modal.response.rect);
        if export
            && (!state.watermark_enabled || !state.watermark_text.trim().is_empty())
            && (!state.password_enabled
                || (1..=PdfPassword::MAX_LENGTH).contains(&state.password.chars().count()))
        {
            if state.watermark_enabled {
                let mut watermark = preview_watermark_options(&state);
                watermark.text = state.watermark_text.trim().to_string();
                watermark.opacity = state.options.watermark_opacity;
                state.options.watermark = None;
                state.options.watermark_options = Some(watermark);
            } else {
                state.options.watermark = None;
                state.options.watermark_options = None;
            }
            state.options.password = if state.password_enabled {
                match PdfPassword::new(state.password.clone()) {
                    Ok(password) => Some(password),
                    Err(error) => {
                        self.error = Some(error.into());
                        self.pdf_export = Some(state);
                        return;
                    }
                }
            } else {
                None
            };
            self.pending_pdf_export = Some((state.document, state.options));
            self.file_action = Some(state.raster_mode.map_or(
                FileAction::ExportPdfWithOptions,
                FileAction::ExportRasterPdfWithOptions,
            ));
        } else if !close && !modal.should_close() {
            self.pdf_export = Some(state);
        }
    }

    fn print_format_review_window(&mut self, ctx: &egui::Context) {
        let Some(review) = self.print_format_review.take() else {
            return;
        };
        if !self.has_document() || review.document != self.active_document {
            return;
        }

        let palette = self.palette();
        let accent = self.inspector_accent();
        let screen = ctx.content_rect();
        let width = (screen.width() - 48.0).clamp(300.0, 640.0);
        let chrome_height = REVIEW_HEADER_HEIGHT + REVIEW_CONTEXT_HEIGHT + REVIEW_FOOTER_HEIGHT;
        let body_height = (screen.height() - chrome_height - 48.0).clamp(120.0, 340.0);
        let top = ((screen.height() - chrome_height - body_height) / 2.0).max(12.0);
        let modal_id = egui::Id::unique("print-format-review-window");
        let modal = egui::Modal::new(modal_id)
            .area(
                egui::Modal::default_area(modal_id)
                    .anchor(egui::Align2::CENTER_TOP, egui::Vec2::new(0.0, top)),
            )
            .frame(
                egui::Frame::popup(&ctx.style_of(ctx.theme()))
                    .fill(palette.chrome)
                    .inner_margin(0)
                    .stroke(egui::Stroke::new(1.0, palette.line))
                    .corner_radius(0),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_max_width(width);
                settings::style(ui, palette, accent);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let close = settings::header(
                    ui,
                    "Format Check",
                    "Print Format Review Close",
                    &mut self.control_rects,
                    palette,
                );
                settings::context(
                    ui,
                    "BEFORE PRINTING",
                    &if review.issues.len() == MAX_PRINT_FORMAT_ISSUES {
                        format!("{MAX_PRINT_FORMAT_ISSUES}+ possible issues")
                    } else {
                        format!("{} possible issue(s)", review.issues.len())
                    },
                    palette,
                    accent,
                );

                let (body, _) = ui.allocate_exact_size(
                    egui::Vec2::new(width, body_height),
                    egui::Sense::hover(),
                );
                self.control_rects
                    .insert("Print Format Review Content".into(), body);
                let mut jump_to = None;
                ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("print-format-review-issues")
                        .max_height(body_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::NONE
                                .inner_margin(egui::Margin::symmetric(20, 14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        egui::RichText::new(
                                            "Review these likely formatting mistakes before printing.",
                                        )
                                        .size(11.0)
                                        .color(palette.muted),
                                    );
                                    ui.add_space(8.0);
                                    for (index, issue) in review.issues.iter().enumerate() {
                                        let row = ui
                                            .push_id(("print-format-issue", index), |ui| {
                                                ui.vertical(|ui| {
                                                    let response = ui.selectable_label(
                                                        false,
                                                        format!(
                                                            "{} · {}",
                                                            issue.location, issue.detail
                                                        ),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(&issue.excerpt)
                                                            .size(10.0)
                                                            .color(palette.muted),
                                                    );
                                                    response
                                                })
                                                .inner
                                            })
                                            .inner;
                                        if row.clicked() {
                                            jump_to = Some((issue.paragraph, issue.offset));
                                        }
                                        ui.add_space(5.0);
                                    }
                                });
                        });
                });

                let (footer, _) = ui.allocate_exact_size(
                    egui::Vec2::new(width, REVIEW_FOOTER_HEIGHT),
                    egui::Sense::hover(),
                );
                ui.painter().hline(
                    footer.x_range(),
                    footer.top(),
                    egui::Stroke::new(1.0, palette.line),
                );
                let cancel_rect = egui::Rect::from_min_size(
                    egui::pos2(footer.right() - 236.0, footer.center().y - 14.0),
                    egui::Vec2::new(100.0, 28.0),
                );
                let continue_rect = cancel_rect.translate(egui::Vec2::new(108.0, 0.0));
                let cancel_response = ui.put(
                    cancel_rect,
                    egui::Button::new("Cancel").corner_radius(0),
                );
                let continue_response = ui.put(
                    continue_rect,
                    egui::Button::new(
                        egui::RichText::new("Continue to PDF Export").color(palette.chrome),
                    )
                    .fill(accent)
                    .corner_radius(0),
                );
                self.control_rects
                    .insert("Print Format Review Cancel".into(), cancel_response.rect);
                self.control_rects.insert(
                    "Continue to PDF Export".into(),
                    continue_response.rect,
                );
                (close || cancel_response.clicked(), continue_response.clicked(), jump_to)
            });

        self.control_rects
            .insert("Print Format Review Window".into(), modal.response.rect);
        let (close, proceed, jump_to) = modal.inner;
        if let Some((paragraph, offset)) = jump_to {
            self.session.select(paragraph);
            self.pending_cursor = Some((paragraph, offset));
            self.scroll_to = Some(paragraph);
            self.view = crate::View::Writing;
        } else if proceed {
            match review.target {
                PrintReviewTarget::PdfExportOptions(mode) => {
                    self.open_pdf_export_options_without_scan(mode);
                }
                PrintReviewTarget::FileAction(action) => {
                    self.skip_format_scan_once = true;
                    self.file_action = Some(action);
                }
            }
        } else if !close && !modal.should_close() {
            self.print_format_review = Some(review);
        }
    }
}

fn scan_format_issues(document: &Document) -> Vec<PrintFormatIssue> {
    let mut issues = Vec::new();
    for (index, paragraph) in document.paragraphs.iter().enumerate() {
        if paragraph.omitted || !paragraph.kind.is_printed() {
            continue;
        }
        for (byte_offset, _) in paragraph.text.match_indices(" .") {
            let offset = paragraph.text[..byte_offset].chars().count();
            issues.push(PrintFormatIssue {
                paragraph: paragraph.id,
                offset,
                location: format!("Paragraph {}", index + 1),
                detail: "Space before period".into(),
                excerpt: excerpt_at(&paragraph.text, byte_offset),
            });
            if issues.len() == MAX_PRINT_FORMAT_ISSUES {
                return issues;
            }
        }
        if paragraph.kind == Element::SceneHeading {
            let mut line_offset = 0;
            for line in paragraph.text.split_inclusive('\n') {
                let prefix_bytes = line.len() - line.trim_start().len();
                let trimmed = &line[prefix_bytes..];
                let uppercase = trimmed.to_ascii_uppercase();
                let malformed_prefix = if uppercase.starts_with("INT ") {
                    Some("INT")
                } else if uppercase.starts_with("EXT ") {
                    Some("EXT")
                } else {
                    None
                };
                if let Some(prefix) = malformed_prefix {
                    let byte_offset = line_offset + prefix_bytes;
                    issues.push(PrintFormatIssue {
                        paragraph: paragraph.id,
                        offset: paragraph.text[..byte_offset].chars().count(),
                        location: format!("Paragraph {}", index + 1),
                        detail: format!("Scene heading is missing a period after {prefix}"),
                        excerpt: excerpt_at(&paragraph.text, byte_offset),
                    });
                    if issues.len() == MAX_PRINT_FORMAT_ISSUES {
                        return issues;
                    }
                }
                line_offset += line.len();
            }
        }
    }
    issues
}

fn excerpt_at(text: &str, byte_offset: usize) -> String {
    let start = text[..byte_offset]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let end = text[byte_offset..]
        .find('\n')
        .map_or(text.len(), |newline| byte_offset + newline);
    let line = text[start..end].trim();
    let excerpt: String = line.chars().take(120).collect();
    if line.chars().count() > 120 {
        format!("{excerpt}…")
    } else {
        excerpt
    }
}

fn document_options(
    ui: &mut egui::Ui,
    state: &mut PdfExportWindow,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
    document_kind: scrupulous_studio_doc::DocumentKind,
) {
    let is_novel = document_kind.is_novel();
    settings::heading(
        ui,
        "Document",
        match state.raster_mode {
            Some(RasterPdfMode::AntiAi) => {
                "Pages use lossless images. A fine screen pattern can disrupt text recognition and is omitted when printing in compatible viewers."
            }
            Some(RasterPdfMode::ImageBased) => "Choose what to include in your image-based PDF.",
            None => "Choose what to include in your exported PDF.",
        },
        palette,
    );
    section_header(ui, "Contents", None, palette, accent);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Paper size").size(11.0).color(palette.ink));
        let paper = state.options.paper.get_or_insert(Paper::Letter);
        let selected_text = paper.label();
        let response = egui::ComboBox::from_id_salt("pdf-export-paper-size")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                for option in Paper::ALL {
                    ui.selectable_value(paper, *option, option.label());
                }
            });
        controls.insert("PDF Export Paper Size".into(), response.response.rect);
    });
    ui.label(
        RichText::new("Choose the PDF page dimensions.")
            .size(10.5)
            .color(palette.muted),
    );
    ui.horizontal(|ui| {
        ui.label(RichText::new("Line pitch").size(11.0).color(palette.ink));
        let mut selected = state.options.line_pitch;
        let selected_text = selected.map_or("Match document", PdfLinePitch::label);
        let response = egui::ComboBox::from_id_salt("pdf-export-line-pitch")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selected, None, "Match document");
                for option in PdfLinePitch::ALL {
                    ui.selectable_value(&mut selected, Some(option), option.label());
                }
            });
        state.options.line_pitch = selected;
        controls.insert("PDF Export Line Pitch".into(), response.response.rect);
    });
    ui.label(
        RichText::new("Final Draft Normal uses a 12 point baseline pitch.")
            .size(10.5)
            .color(palette.muted),
    );
    ui.add_space(4.0);
    option(
        ui,
        state.options.include_title_page.get_or_insert(false),
        "Include title page",
        match document_kind {
            scrupulous_studio_doc::DocumentKind::Novel => "Place the title page before the novel.",
            scrupulous_studio_doc::DocumentKind::AcademicWriting => {
                "Place the title page before the academic paper."
            }
            _ => "Place the title page before the screenplay.",
        },
        "PDF Export Include Title",
        controls,
        palette,
    );
    if document_kind.is_screenplay() {
        option(
            ui,
            state.options.include_scene_numbers.get_or_insert(false),
            "Include scene numbers",
            "Print assigned scene numbers on screenplay pages.",
            "PDF Export Scene Numbers",
            controls,
            palette,
        );
    }
    option(
        ui,
        state.options.preserve_page_breaks.get_or_insert(true),
        "Preserve explicit page breaks",
        "Keep page breaks inserted in the document.",
        "PDF Export Page Breaks",
        controls,
        palette,
    );
    if state.raster_mode.is_none() {
        option(
            ui,
            &mut state.options.include_bookmarks,
            "Include bookmarks",
            "Add navigation bookmarks for scenes and sections.",
            "PDF Export Bookmarks",
            controls,
            palette,
        );
    }
    if !is_novel {
        section_header(ui, "Revisions", None, palette, accent);
        option(
            ui,
            state.options.revised_pages_only.get_or_insert(false),
            "Revised pages only",
            "Export only pages with visible revisions.",
            "PDF Export Revised Only",
            controls,
            palette,
        );
        option(
            ui,
            state.options.colored_pages.get_or_insert(false),
            "Use revision page colors",
            "Tint revised pages with their revision set colors.",
            "PDF Export Page Colors",
            controls,
            palette,
        );
    }
    section_header(ui, "Annotations", None, palette, accent);
    option(
        ui,
        &mut state.options.include_notes,
        "Include attached notes",
        "Append document notes after the screenplay or novel.",
        "PDF Export Include Notes",
        controls,
        palette,
    );
    ui.add_enabled_ui(state.options.include_notes, |ui| {
        option(
            ui,
            &mut state.options.include_resolved_notes,
            "Include resolved notes",
            "Keep notes marked resolved alongside open notes.",
            "PDF Export Include Resolved Notes",
            controls,
            palette,
        );
    });
    if document_kind.is_screenplay() {
        option(
            ui,
            &mut state.options.include_omitted_scenes,
            "Include omitted scenes",
            "Keep scenes marked omitted in the exported screenplay.",
            "PDF Export Include Omitted Scenes",
            controls,
            palette,
        );
    }
    if is_novel {
        option(
            ui,
            state.options.chapters_start_new_page.get_or_insert(true),
            "Start chapters on a new page",
            "Start each chapter and part on a fresh page.",
            "PDF Export Chapter Starts",
            controls,
            palette,
        );
    }
    section_header(ui, "Security", None, palette, accent);
    settings::checkbox(
        ui,
        &mut state.password_enabled,
        "Require a password to open this PDF",
        "PDF Export Password Enabled",
        controls,
    );
    if !state.password_enabled {
        state.password.clear();
        state.password_visible = false;
        state.password_copied = false;
    }
    let password_enabled = state.password_enabled;
    let mut generate_password = false;
    ui.add_enabled_ui(password_enabled, |ui| {
        ui.label(RichText::new("PDF PASSWORD").size(9.0).color(palette.muted));
        ui.horizontal(|ui| {
            let response = ui.add_sized(
                [260.0, 28.0],
                egui::TextEdit::singleline(&mut state.password)
                    .id(egui::Id::unique("pdf-export-password"))
                    .password(!state.password_visible)
                    .char_limit(PdfPassword::MAX_LENGTH)
                    .hint_text("Enter a password"),
            );
            controls.insert("PDF Export Password".into(), response.rect);
            if response.changed() {
                state.password_copied = false;
            }
            let visibility = ui.button(if state.password_visible {
                "Hide"
            } else {
                "Show"
            });
            controls.insert("PDF Export Password Visibility".into(), visibility.rect);
            if visibility.clicked() {
                state.password_visible = !state.password_visible;
            }
            if !state.password.is_empty() {
                let copy = ui.button("Copy Password");
                controls.insert("PDF Export Password Copy".into(), copy.rect);
                if copy.clicked() {
                    ui.ctx().copy_text(state.password.clone());
                    state.password_copied = true;
                }
            }
            let generate = ui.button("Generate a Random Secure Password");
            controls.insert("PDF Export Password Generate".into(), generate.rect);
            generate_password = generate.clicked();
        });
        if generate_password {
            state.password = PdfPassword::generate_random().as_str().to_owned();
            state.password_visible = true;
            state.password_copied = false;
        }
        ui.label(
            RichText::new("Use 1–32 characters. Anyone opening the PDF will need this password.")
                .size(10.5)
                .color(palette.muted),
        );
        if state.password_copied {
            ui.label(
                RichText::new("Password copied to the clipboard.")
                    .size(10.5)
                    .color(palette.muted),
            );
        }
    });
    if password_enabled && state.password.is_empty() {
        ui.label(
            RichText::new("Enter at least one character to protect the PDF.")
                .size(10.5)
                .color(Color32::from_rgb(190, 55, 55)),
        );
    }
    section_header(ui, "Typography", None, palette, accent);
    option(
        ui,
        state.options.apply_smart_apostrophes.get_or_insert(false),
        "Apply smart apostrophes",
        "Use the document’s smart apostrophe convention for this PDF.",
        "PDF Export Smart Apostrophes",
        controls,
        palette,
    );
    option(
        ui,
        state.options.preserve_inline_formatting.get_or_insert(true),
        "Preserve inline formatting",
        "Keep bold, italic, underline, and strikethrough text styles.",
        "PDF Export Inline Formatting",
        controls,
        palette,
    );
}

fn pdf_preview_options(ui: &mut egui::Ui, state: &mut PdfExportWindow, palette: Palette) {
    settings::heading(
        ui,
        match state.raster_mode {
            Some(RasterPdfMode::AntiAi) => "Print preview",
            Some(RasterPdfMode::ImageBased) => "Image-based PDF preview",
            None => "PDF preview",
        },
        match state.raster_mode {
            Some(RasterPdfMode::AntiAi) => {
                "The screen pattern is omitted when printing in a compatible PDF viewer."
            }
            Some(RasterPdfMode::ImageBased) => {
                "Review the rasterized pages with the current export options."
            }
            None => "Review the exported page layout with the current options.",
        },
        palette,
    );
    if let Some(error) = &state.preview_error {
        ui.colored_label(Color32::from_rgb(190, 55, 55), error);
        return;
    }
    if state.preview.is_none() {
        ui.label(RichText::new("Preparing page preview…").color(palette.muted));
        return;
    }
    cache_pdf_title_image(ui.ctx(), state);
    let Some(preview) = state.preview.as_ref() else {
        return;
    };
    let title_offset = usize::from(preview.include_title_page);
    let page_count = preview.pages.len() + title_offset;
    if page_count == 0 {
        ui.label(RichText::new("This export has no pages.").color(palette.muted));
        return;
    }
    state.preview_page = state.preview_page.min(page_count - 1);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(state.preview_page > 0, egui::Button::new("‹ Previous"))
            .clicked()
        {
            state.preview_page -= 1;
        }
        let label = if preview.include_title_page && state.preview_page == 0 {
            "Title page".to_owned()
        } else {
            let index = state.preview_page - title_offset;
            format!("Script page {}", preview.pages[index].number)
        };
        ui.label(format!(
            "{label} · {} of {page_count}",
            state.preview_page + 1
        ));
        if ui
            .add_enabled(
                state.preview_page + 1 < page_count,
                egui::Button::new("Next ›"),
            )
            .clicked()
        {
            state.preview_page += 1;
        }
    });
    let available = ui.available_size();
    let (page_width, page_height) = preview.document.paper.size();
    let scale = ((available.x - 20.0) / page_width)
        .min((available.y - 14.0) / page_height)
        .clamp(0.08, 1.0);
    let size = Vec2::new(page_width * scale, page_height * scale);
    let (viewport, _) = ui.allocate_exact_size(available, Sense::hover());
    let page_rect = Rect::from_center_size(viewport.center(), size);
    let painter = ui.painter_at(page_rect);
    paint_pdf_preview_page(
        &painter,
        page_rect,
        preview,
        state.title_image.as_ref().map(|(_, texture)| texture),
        state.preview_page,
        scale,
        palette,
    );
    if preview.watermark.as_ref().is_some_and(|watermark| {
        !watermark.random_noise
            && (watermark.position == scrupulous_switcher::pdf::WatermarkPosition::Tiled
                || watermark.position == scrupulous_switcher::pdf::WatermarkPosition::LowerRight
                || !matches!(
                    watermark.orientation,
                    scrupulous_switcher::pdf::WatermarkOrientation::Horizontal
                ))
    }) {
        ui.label(
            RichText::new("Rotation and tiled placement are approximate in this preview.")
                .size(9.5)
                .color(palette.muted),
        );
    }
}

fn paint_pdf_preview_page(
    painter: &egui::Painter,
    rect: Rect,
    preview: &scrupulous_switcher::pdf::PdfPreview,
    title_image: Option<&egui::TextureHandle>,
    index: usize,
    scale: f32,
    palette: Palette,
) {
    paint_pdf_preview_page_inner(
        painter,
        rect,
        preview,
        title_image,
        index,
        scale,
        palette,
        true,
    );
}

pub(crate) fn paint_pdf_preview_page_for_export(
    painter: &egui::Painter,
    rect: Rect,
    preview: &scrupulous_switcher::pdf::PdfPreview,
    title_image: Option<&egui::TextureHandle>,
    index: usize,
    scale: f32,
    palette: Palette,
) {
    paint_pdf_preview_page_inner(
        painter,
        rect,
        preview,
        title_image,
        index,
        scale,
        palette,
        false,
    );
}

fn paint_pdf_preview_page_inner(
    painter: &egui::Painter,
    rect: Rect,
    preview: &scrupulous_switcher::pdf::PdfPreview,
    title_image: Option<&egui::TextureHandle>,
    index: usize,
    scale: f32,
    palette: Palette,
    show_border: bool,
) {
    let title_page = preview.include_title_page && index == 0;
    let page = if title_page {
        None
    } else {
        preview
            .pages
            .get(index - usize::from(preview.include_title_page))
    };
    let revision = page
        .filter(|_| preview.colored_pages)
        .and_then(|page| page.revision)
        .and_then(|id| {
            preview
                .document
                .revisions
                .iter()
                .find(|revision| revision.id == id)
        });
    let background = revision.map_or(Color32::WHITE, |revision| crate::color(revision.color));
    painter.rect_filled(rect, 0, background);
    if show_border {
        painter.rect_stroke(
            rect,
            0,
            Stroke::new(0.8, palette.line),
            egui::StrokeKind::Inside,
        );
    }

    let page_number = page.map_or(0, |page| page.number);
    let page_label = page.map_or("", |page| page.label.as_str());
    let watermark_applies =
        preview
            .watermark
            .as_ref()
            .is_some_and(|watermark| match watermark.pages {
                scrupulous_switcher::pdf::WatermarkPages::All => true,
                scrupulous_switcher::pdf::WatermarkPages::ScriptOnly => !title_page,
                scrupulous_switcher::pdf::WatermarkPages::TitlePageOnly => title_page,
                scrupulous_switcher::pdf::WatermarkPages::FirstScriptPageOnly => {
                    !title_page && page_number == 1
                }
            });
    if watermark_applies
        && let Some(watermark) = &preview.watermark
        && watermark.layer == scrupulous_switcher::pdf::WatermarkLayer::BehindText
    {
        paint_preview_watermark(
            painter, rect, preview, watermark, page, page_label, index, scale,
        );
    }

    if !title_page && let Some(page) = page {
        paint_pdf_running_headers(painter, rect, preview, page, scale);
    }

    if title_page {
        paint_pdf_title_page(painter, rect, preview, title_image, scale, palette);
    } else if let Some(page) = page {
        for line in &page.lines {
            let pos = rect.min + Vec2::new(line.x * scale, line.y * scale);
            let size = line.font_size.max(1.0) * scale;
            let advance =
                scrupulous_studio_layout::character_width(&preview.document, line.font_size)
                    * scale;
            if line.runs.is_empty() {
                paint_preview_line(
                    painter,
                    pos,
                    &line.text,
                    size,
                    advance,
                    line.style,
                    palette.paper_ink,
                    &preview.document,
                    scale,
                );
            } else {
                let mut x = pos.x;
                for run in &line.runs {
                    let revision = run
                        .revision
                        .and_then(|id| preview.document.revisions.iter().find(|r| r.id == id));
                    let mut style = run.style.unwrap_or(line.style);
                    if let Some(revision) = revision {
                        style.bold |= revision.style.bold;
                        style.italic |= revision.style.italic;
                        style.underline |= revision.style.underline;
                        style.strikethrough |= revision.style.strikethrough;
                    }
                    let ink = revision
                        .and_then(|revision| revision.text_color)
                        .map_or(palette.paper_ink, crate::color);
                    paint_preview_line(
                        painter,
                        Pos2::new(x, pos.y),
                        &run.text,
                        size,
                        advance,
                        style,
                        ink,
                        &preview.document,
                        scale,
                    );
                    x += run.text.chars().count() as f32 * advance;
                }
            }
            if let Some(revision) = line
                .revision
                .and_then(|id| preview.document.revisions.iter().find(|r| r.id == id))
            {
                let mark_x =
                    rect.left() + preview.document.revision_settings.mark_location * 72.0 * scale;
                paint_preview_line(
                    painter,
                    Pos2::new(mark_x, pos.y),
                    &revision.mark,
                    scrupulous_studio_layout::FONT_SIZE * scale,
                    scrupulous_studio_layout::CHAR_WIDTH * scale,
                    Default::default(),
                    palette.paper_ink,
                    &preview.document,
                    scale,
                );
            }
        }
    }

    if watermark_applies
        && let Some(watermark) = &preview.watermark
        && watermark.layer == scrupulous_switcher::pdf::WatermarkLayer::InFrontOfText
    {
        paint_preview_watermark(
            painter, rect, preview, watermark, page, page_label, index, scale,
        );
    }
}

fn paint_preview_line(
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    font_size: f32,
    advance: f32,
    style: scrupulous_studio_doc::TextStyle,
    ink: Color32,
    document: &scrupulous_studio_doc::Document,
    scale: f32,
) {
    if text.is_empty() {
        return;
    }
    let kind = document.kind;
    let font = crate::document_font(document, font_size, &style);
    if style.highlight {
        let width = if kind.is_screenplay() {
            text.chars().count() as f32 * advance
        } else {
            painter
                .layout_no_wrap(text.to_owned(), font.clone(), ink)
                .size()
                .x
        };
        painter.rect_filled(
            Rect::from_min_size(pos, Vec2::new(width, font_size)),
            0.0,
            Color32::from_rgb(255, 232, 139),
        );
    }
    if kind.is_screenplay() {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, ink);
        job.sections[0].format.extra_letter_spacing = advance
            - scrupulous_studio_layout::CHAR_WIDTH * font_size
                / scrupulous_studio_layout::FONT_SIZE;
        let galley = painter.fonts_mut(|fonts| fonts.layout_job(job));
        painter.galley(pos, galley, ink);
    } else {
        painter.text(pos, Align2::LEFT_TOP, text, font, ink);
    }
    let width = text.chars().count() as f32 * advance;
    if style.underline {
        painter.line_segment(
            [
                Pos2::new(pos.x, pos.y + font_size * 0.94),
                Pos2::new(pos.x + width, pos.y + font_size * 0.94),
            ],
            Stroke::new((0.5 * scale).max(0.25), ink),
        );
    }
    if style.strikethrough {
        painter.line_segment(
            [
                Pos2::new(pos.x, pos.y + font_size * 0.46),
                Pos2::new(pos.x + width, pos.y + font_size * 0.46),
            ],
            Stroke::new((0.5 * scale).max(0.25), ink),
        );
    }
}

fn paint_pdf_title_page(
    painter: &egui::Painter,
    rect: Rect,
    preview: &scrupulous_switcher::pdf::PdfPreview,
    image: Option<&egui::TextureHandle>,
    scale: f32,
    palette: Palette,
) {
    let document = &preview.document;
    if let Some(source) = document.title_page.image.as_ref()
        && let Some(texture) = image
    {
        let [image_width, image_height] = texture.resolution();
        let (x, y, width, height) = source.layout(
            document.paper.size(),
            (image_width as f32, image_height as f32),
        );
        let image_rect = Rect::from_min_size(
            Pos2::new(rect.left() + x * scale, rect.top() + y * scale),
            Vec2::new(width * scale, height * scale),
        );
        painter.image(
            texture.id(),
            image_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    let columns = ((document.paper.size().0 - 144.0) / scrupulous_studio_layout::CHAR_WIDTH)
        .max(1.0) as usize;
    for field in TitleField::ALL {
        let source = document.title_page.text(field);
        if source.is_empty() {
            continue;
        }
        let format = document.title_page.format(field);
        let text = if format.uppercase {
            source.to_uppercase()
        } else {
            source.to_owned()
        };
        let lines = scrupulous_studio_layout::wrap(&text, columns);
        let mut y = rect.top() + document.paper.size().1 * field.position() * scale;
        for line in lines {
            let width = line.chars().count() as f32 * scrupulous_studio_layout::CHAR_WIDTH * scale;
            let x = match format.alignment {
                TitleAlignment::Left | TitleAlignment::Justify => rect.left() + 72.0 * scale,
                TitleAlignment::Center => rect.center().x - width * 0.5,
                TitleAlignment::Right => rect.right() - 72.0 * scale - width,
            };
            let mut style = format.style;
            style.strikethrough = format.strikethrough;
            paint_preview_line(
                painter,
                Pos2::new(x, y),
                &line,
                scrupulous_studio_layout::FONT_SIZE * scale,
                scrupulous_studio_layout::CHAR_WIDTH * scale,
                style,
                palette.paper_ink,
                document,
                scale,
            );
            y += scrupulous_studio_layout::LINE_HEIGHT * scale;
        }
    }
}

fn cache_pdf_title_image(ctx: &egui::Context, state: &mut PdfExportWindow) {
    use std::hash::{Hash, Hasher};

    let Some(source) = state
        .preview
        .as_ref()
        .and_then(|preview| preview.document.title_page.image.as_ref())
    else {
        state.title_image = None;
        state.title_image_key = None;
        return;
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.png.hash(&mut hasher);
    source.svg.hash(&mut hasher);
    let key = hasher.finish();
    if state.title_image_key == Some(key) {
        return;
    }
    let png = crate::open_peeps::title_image_png(source, 2048).ok();
    state.title_image = png
        .and_then(|png| image::load_from_memory(&png).ok())
        .map(|decoded| {
            let rgba = decoded.to_rgba8();
            (
                key,
                ctx.load_texture(
                    "pdf-export-title-image",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                ),
            )
        });
    state.title_image_key = Some(key);
}

fn paint_pdf_running_headers(
    painter: &egui::Painter,
    rect: Rect,
    preview: &scrupulous_switcher::pdf::PdfPreview,
    page: &scrupulous_studio_layout::Page,
    scale: f32,
) {
    let font = crate::document_font(
        &preview.document,
        scrupulous_studio_layout::FONT_SIZE * scale,
        &Default::default(),
    );
    for line in preview.running_text(page) {
        let pos = rect.min + Vec2::new(line.x, line.baseline - 9.0) * scale;
        painter.text(
            pos,
            Align2::LEFT_TOP,
            line.text,
            font.clone(),
            Color32::BLACK,
        );
    }
}

fn paint_preview_watermark(
    painter: &egui::Painter,
    rect: Rect,
    preview: &scrupulous_switcher::pdf::PdfPreview,
    watermark: &scrupulous_switcher::pdf::WatermarkOptions,
    page: Option<&scrupulous_studio_layout::Page>,
    page_label: &str,
    output_page_index: usize,
    scale: f32,
) {
    if watermark.random_noise {
        let stamps = scrupulous_switcher::pdf::watermark_noise_stamps_for_preview(
            preview,
            output_page_index,
        );
        if let Some(stamp) = stamps.first() {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [stamp.pixel_width as usize, stamp.pixel_height as usize],
                &stamp.rgba,
            );
            let texture = painter.ctx().load_texture_cached(
                "pdf-watermark-noise",
                egui::Id::NULL.with(("pdf-watermark-noise", output_page_index)),
                image,
                egui::TextureOptions::NEAREST,
            );
            for stamp in &stamps {
                paint_watermark_noise_stamp(
                    painter,
                    rect,
                    stamp,
                    &texture,
                    watermark.opacity,
                    scale,
                );
            }
        }
        return;
    }
    let scene = page.and_then(|page| {
        page.lines.iter().find_map(|line| {
            preview
                .document
                .paragraphs
                .iter()
                .find(|paragraph| {
                    paragraph.id == line.paragraph && paragraph.kind == Element::SceneHeading
                })
                .and_then(|paragraph| paragraph.scene_number.as_deref())
        })
    });
    let text = expand_preview_tokens(
        &watermark.text,
        preview,
        page_label,
        page.and_then(|page| page.revision),
        scene,
        watermark.recipient.as_deref(),
    );
    let font_size =
        preview_watermark_font_size(watermark, &text, preview.document.paper.size().0) * scale;
    let center = match watermark.position {
        scrupulous_switcher::pdf::WatermarkPosition::Top => {
            Pos2::new(rect.center().x, rect.top() + rect.height() * 0.2)
        }
        scrupulous_switcher::pdf::WatermarkPosition::Bottom => {
            Pos2::new(rect.center().x, rect.bottom() - rect.height() * 0.2)
        }
        scrupulous_switcher::pdf::WatermarkPosition::LowerRight => Pos2::new(
            rect.right() - 72.0 * scale - text.chars().count() as f32 * font_size * 0.25,
            rect.bottom() - 72.0 * scale,
        ),
        scrupulous_switcher::pdf::WatermarkPosition::Center
        | scrupulous_switcher::pdf::WatermarkPosition::Tiled
        | scrupulous_switcher::pdf::WatermarkPosition::Triple => rect.center(),
    };
    let color = watermark.color;
    let positions: Vec<Pos2> = if watermark.position == WatermarkPosition::Triple {
        [0.25, 0.5, 0.75]
            .into_iter()
            .map(|vertical| Pos2::new(rect.center().x, rect.top() + rect.height() * vertical))
            .collect()
    } else {
        vec![center]
    };
    for position in positions {
        painter.text(
            position,
            Align2::CENTER_CENTER,
            text.clone(),
            FontId::monospace(font_size),
            Color32::from_rgba_unmultiplied(
                color.0,
                color.1,
                color.2,
                (watermark.opacity.clamp(0.0, 1.0) * 255.0) as u8,
            ),
        );
    }
}

fn paint_watermark_noise_stamp(
    painter: &egui::Painter,
    page_rect: Rect,
    stamp: &scrupulous_switcher::pdf::WatermarkNoiseStamp,
    texture: &egui::TextureHandle,
    opacity: f32,
    scale: f32,
) {
    let angle = stamp.angle.to_radians();
    let (sin, cos) = angle.sin_cos();
    let corners = [
        (stamp.x, stamp.y, 0.0, 0.0),
        (stamp.x + stamp.width, stamp.y, 1.0, 0.0),
        (stamp.x + stamp.width, stamp.y + stamp.height, 1.0, 1.0),
        (stamp.x, stamp.y + stamp.height, 0.0, 1.0),
    ];
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0) as u8;
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for (x, y, u, v) in corners {
        let dx = x - stamp.center_x;
        let dy = y - stamp.center_y;
        let rotated = Pos2::new(
            stamp.center_x + dx * cos - dy * sin,
            stamp.center_y + dx * sin + dy * cos,
        );
        mesh.vertices.push(egui::epaint::Vertex {
            pos: page_rect.min + rotated.to_vec2() * scale,
            uv: Pos2::new(u, v),
            color: Color32::from_white_alpha(alpha),
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

fn preview_watermark_font_size(
    watermark: &scrupulous_switcher::pdf::WatermarkOptions,
    text: &str,
    paper_width: f32,
) -> f32 {
    if let Some(size) = watermark.font_size {
        return size.max(6.0);
    }
    if watermark.position == scrupulous_switcher::pdf::WatermarkPosition::Tiled {
        return 18.0;
    }
    let max_length = text
        .split('\n')
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(1);
    let target_width = (paper_width * 0.78).min(500.0);
    let base_width = max_length as f32 * scrupulous_studio_layout::CHAR_WIDTH;
    if base_width <= 0.0 {
        54.0
    } else {
        (target_width * 12.0 / base_width).clamp(18.0, 54.0)
    }
}

fn expand_preview_tokens(
    template: &str,
    preview: &scrupulous_switcher::pdf::PdfPreview,
    page_label: &str,
    page_revision: Option<scrupulous_studio_doc::Id>,
    page_scene: Option<&str>,
    recipient: Option<&str>,
) -> String {
    let document = &preview.document;
    let active_revision = document
        .active_revision
        .and_then(|id| document.revisions.iter().find(|revision| revision.id == id));
    let collated_revision =
        page_revision.and_then(|id| document.revisions.iter().find(|revision| revision.id == id));
    let active = active_revision.map_or_else(String::new, |revision| revision.label());
    let collated = collated_revision.map_or_else(String::new, |revision| revision.label());
    let date = document.title_page.draft_date.trim();
    let academic_name = document
        .paragraphs
        .iter()
        .find(|paragraph| document.element_name(paragraph) == "MLA Name")
        .map(|paragraph| paragraph.text.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| document.title_page.author.trim());
    let last_name = academic_name.split_whitespace().last().unwrap_or("");
    let values = [
        ("{{Page}}", page_label),
        ("{{Page #}}", page_label),
        ("{{Label}}", page_label),
        ("{{Title}}", document.title_page.title.trim()),
        ("{{File Name}}", document.title_page.title.trim()),
        ("{{FileName}}", document.title_page.title.trim()),
        ("{{Author}}", document.title_page.author.trim()),
        ("{{Last Name}}", last_name),
        ("{{Date}}", date),
        ("{{Last Revised}}", date),
        ("{{Scene}}", page_scene.unwrap_or("")),
        ("{{Active Revision}}", active.as_str()),
        ("{{Draft}}", active.as_str()),
        ("{{Collated Revisions}}", collated.as_str()),
        ("{{Recipient}}", recipient.unwrap_or("")),
    ];
    let mut text = template.to_owned();
    for &(token, value) in &values {
        text = text.replace(token, value);
    }
    scrupulous_switcher::typography::smart_apostrophes(
        &text,
        document.writer_preferences.smart_quotes,
    )
    .into_owned()
}

fn option(
    ui: &mut egui::Ui,
    value: &mut bool,
    label: &str,
    description: &str,
    key: &str,
    controls: &mut ControlRects,
    palette: Palette,
) {
    settings::checkbox(ui, value, label, key, controls);
    ui.label(RichText::new(description).size(10.5).color(palette.muted));
    ui.add_space(4.0);
}

fn watermark_options(
    ui: &mut egui::Ui,
    state: &mut PdfExportWindow,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) {
    settings::heading(
        ui,
        "Watermark",
        "Personalize the stamp, choose how it looks, and control which pages receive it.",
        palette,
    );
    section_header(ui, "Text and recipient", None, palette, accent);
    settings::checkbox(
        ui,
        &mut state.watermark_enabled,
        "Add a watermark",
        "PDF Export Watermark Enabled",
        controls,
    );
    ui.add_space(8.0);
    ui.add_enabled_ui(state.watermark_enabled, |ui| {
        ui.label(
            RichText::new("WATERMARK TEXT")
                .size(9.0)
                .color(palette.muted),
        );
        let response = ui.add_sized(
            [ui.available_width(), 68.0],
            egui::TextEdit::multiline(&mut state.watermark_text)
                .id(egui::Id::unique("pdf-export-watermark"))
                .char_limit(1000)
                .hint_text("e.g. CONFIDENTIAL"),
        );
        controls.insert("PDF Export Watermark Text".into(), response.rect);
        ui.label(
            RichText::new("Use a new line for multiple rows. Tokens: {{Recipient}}, {{Title}}, {{Author}}, {{Date}}, {{Page}}.")
                .size(10.5)
                .color(palette.muted),
        );
        ui.add_space(6.0);
        let mut watermark = preview_watermark_options(state);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Recipient").size(11.0).color(palette.ink));
            let recipient = watermark.recipient.get_or_insert_with(String::new);
            let response = ui.add_sized(
                [ui.available_width(), 26.0],
                egui::TextEdit::singleline(recipient)
                    .hint_text("Optional name for {{Recipient}}"),
            );
            controls.insert("PDF Export Watermark Recipient".into(), response.rect);
        });
        if watermark.recipient.as_deref().is_some_and(str::is_empty) {
            watermark.recipient = None;
        }
        ui.add_space(10.0);
        ui.label(RichText::new("OPACITY").size(9.0).color(palette.muted));
        let mut percent = state.options.watermark_opacity * 100.0;
        let response = ui.add(
            egui::Slider::new(&mut percent, 1.0..=100.0)
                .suffix("%")
                .fixed_decimals(0),
        );
        if response.changed() {
            state.options.watermark_opacity = percent / 100.0;
        }
        controls.insert("PDF Export Watermark Opacity".into(), response.rect);

        section_header(ui, "Look", None, palette, accent);
        let mut fit_to_width = watermark.font_size.is_none();
        ui.checkbox(&mut fit_to_width, "Fit long text to page width");
        if fit_to_width {
            watermark.font_size = None;
        } else {
            let size = watermark.font_size.get_or_insert(54.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Text size").size(11.0).color(palette.ink));
                ui.add(egui::Slider::new(size, 12.0..=120.0).suffix(" pt"));
            });
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut watermark.bold, "Bold");
            ui.checkbox(&mut watermark.italic, "Italic");
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ink color").size(11.0).color(palette.ink));
            let mut rgb = [watermark.color.0, watermark.color.1, watermark.color.2];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                watermark.color = scrupulous_studio_doc::Color(rgb[0], rgb[1], rgb[2]);
            }
            ui.label(RichText::new("Solid").size(10.5).color(palette.muted));
            ui.checkbox(&mut watermark.random_noise, "Random noise fill");
        });
        ui.label(
            RichText::new("Replaces solid ink with a randomized dot texture clipped to the letter shapes.")
                .size(10.5)
                .color(palette.muted),
        );

        section_header(ui, "Placement and scope", None, palette, accent);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Placement").size(11.0).color(palette.ink));
            egui::ComboBox::from_id_salt("pdf-export-watermark-position")
                .selected_text(watermark_position_label(watermark.position))
                .show_ui(ui, |ui| {
                    for (position, label) in [
                        (WatermarkPosition::Center, "Center"),
                        (WatermarkPosition::Triple, "Triple"),
                        (WatermarkPosition::Tiled, "Tiled"),
                        (WatermarkPosition::LowerRight, "Lower right"),
                        (WatermarkPosition::Top, "Header"),
                        (WatermarkPosition::Bottom, "Footer"),
                    ] {
                        ui.selectable_value(&mut watermark.position, position, label);
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Angle").size(11.0).color(palette.ink));
            egui::ComboBox::from_id_salt("pdf-export-watermark-orientation")
                .selected_text(watermark_orientation_label(watermark.orientation))
                .show_ui(ui, |ui| {
                    for (orientation, label) in [
                        (WatermarkOrientation::DiagonalDescending, "Diagonal ↘"),
                        (WatermarkOrientation::DiagonalAscending, "Diagonal ↗"),
                        (WatermarkOrientation::Horizontal, "Horizontal"),
                        (WatermarkOrientation::Vertical, "Vertical"),
                    ] {
                        ui.selectable_value(&mut watermark.orientation, orientation, label);
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Text layer").size(11.0).color(palette.ink));
            egui::ComboBox::from_id_salt("pdf-export-watermark-layer")
                .selected_text(match watermark.layer {
                    WatermarkLayer::BehindText => "Behind document text",
                    WatermarkLayer::InFrontOfText => "In front of document text",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut watermark.layer,
                        WatermarkLayer::BehindText,
                        "Behind document text",
                    );
                    ui.selectable_value(
                        &mut watermark.layer,
                        WatermarkLayer::InFrontOfText,
                        "In front of document text",
                    );
                });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pages").size(11.0).color(palette.ink));
            egui::ComboBox::from_id_salt("pdf-export-watermark-pages")
                .selected_text(watermark_pages_label(watermark.pages))
                .show_ui(ui, |ui| {
                    for (pages, label) in [
                        (WatermarkPages::All, "All pages"),
                        (WatermarkPages::ScriptOnly, "Script pages only"),
                        (WatermarkPages::TitlePageOnly, "Title page only"),
                        (WatermarkPages::FirstScriptPageOnly, "First script page"),
                    ] {
                        ui.selectable_value(&mut watermark.pages, pages, label);
                    }
                });
        });
        state.options.watermark_options = Some(watermark);
    });
    if state.watermark_enabled && state.watermark_text.trim().is_empty() {
        ui.add_space(8.0);
        ui.label(
            RichText::new("Enter watermark text to export.")
                .size(11.0)
                .color(palette.muted),
        );
    }
}

fn preview_watermark_options(state: &PdfExportWindow) -> WatermarkOptions {
    state
        .options
        .watermark_options
        .clone()
        .unwrap_or_else(|| WatermarkOptions::new(state.watermark_text.trim()))
}

fn watermark_position_label(position: WatermarkPosition) -> &'static str {
    match position {
        WatermarkPosition::Center => "Center",
        WatermarkPosition::Top => "Header",
        WatermarkPosition::Bottom => "Footer",
        WatermarkPosition::LowerRight => "Lower right",
        WatermarkPosition::Triple => "Triple",
        WatermarkPosition::Tiled => "Tiled",
    }
}

fn watermark_orientation_label(orientation: WatermarkOrientation) -> String {
    match orientation {
        WatermarkOrientation::DiagonalDescending => "Diagonal ↘".into(),
        WatermarkOrientation::DiagonalAscending => "Diagonal ↗".into(),
        WatermarkOrientation::Horizontal => "Horizontal".into(),
        WatermarkOrientation::Vertical => "Vertical".into(),
        WatermarkOrientation::Custom(angle) => format!("Custom ({angle:.0}°)"),
    }
}

fn watermark_pages_label(pages: WatermarkPages) -> &'static str {
    match pages {
        WatermarkPages::All => "All pages",
        WatermarkPages::ScriptOnly => "Script pages only",
        WatermarkPages::TitlePageOnly => "Title page only",
        WatermarkPages::FirstScriptPageOnly => "First script page",
    }
}

fn footer(
    ui: &mut egui::Ui,
    valid: bool,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
    raster_mode: Option<RasterPdfMode>,
) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.top(), Stroke::new(1.0, palette.line));
    let (export_label, export_width) = match raster_mode {
        Some(RasterPdfMode::ImageBased) => ("Export Image-Based PDF…", 182.0),
        Some(RasterPdfMode::AntiAi) | None => ("Export PDF…", 120.0),
    };
    let export_rect = Rect::from_min_size(
        Pos2::new(rect.right() - export_width - 20.0, rect.top() + 12.0),
        Vec2::new(export_width, 28.0),
    );
    let cancel_rect = Rect::from_min_size(
        export_rect.min - Vec2::new(88.0, 0.0),
        Vec2::new(80.0, 28.0),
    );
    let cancel = ui.put(cancel_rect, egui::Button::new("Cancel").corner_radius(0));
    let mut export_ui = ui.new_child(UiBuilder::new().max_rect(export_rect).layout(
        egui::Layout::centered_and_justified(egui::Direction::TopDown),
    ));
    if !valid {
        export_ui.disable();
    }
    let export = export_ui.add(
        egui::Button::new(RichText::new(export_label).color(palette.chrome))
            .fill(accent)
            .corner_radius(0),
    );
    controls.insert("PDF Export Cancel".into(), cancel.rect);
    controls.insert("PDF Export Confirm".into(), export.rect);
    (cancel.clicked(), export.clicked())
}
