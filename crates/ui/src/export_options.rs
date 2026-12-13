//! Format-specific settings shown before the save destination when requested.
use crate::{
    ControlRects, FileAction, Id, ScriptApp,
    icons::Icon,
    settings_window::{self as settings, SettingsWindow},
    theme::Palette,
};
use egui::{Pos2, Rect, RichText, Sense, Stroke, Vec2};
use scrupulous_studio_doc::Paper;
use scrupulous_switcher::{DocumentExportOptions, ExportFormat};

pub(crate) struct ExportOptionsWindow {
    document: Id,
    pub format: ExportFormat,
    pub options: DocumentExportOptions,
    pub tab: usize,
}

impl ScriptApp {
    pub fn open_export_options(&mut self, format: ExportFormat) {
        if !self.has_document()
            || matches!(
                format,
                ExportFormat::Pdf
                    | ExportFormat::Png
                    | ExportFormat::Cbz
                    | ExportFormat::ZipWebp
                    | ExportFormat::ZipPng
                    | ExportFormat::ZipJpeg
                    | ExportFormat::ZipSvg
            )
            || !format.supports_document_kind(self.session.document.kind)
        {
            return;
        }
        self.pending_export_options = None;
        self.export_options = Some(ExportOptionsWindow {
            document: self.active_document,
            format,
            options: DocumentExportOptions::for_format(format, &self.session.document),
            tab: 0,
        });
    }

    pub fn take_export_options(&mut self, format: ExportFormat) -> Option<DocumentExportOptions> {
        self.pending_export_options
            .take()
            .filter(|(document, pending_format, _)| {
                self.has_document()
                    && *document == self.active_document
                    && *pending_format == format
                    && format.supports_document_kind(self.session.document.kind)
            })
            .map(|(_, _, options)| options)
    }

    pub(crate) fn export_options_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.export_options.take() else {
            return;
        };
        if !self.has_document() || state.document != self.active_document {
            return;
        }

        let palette = self.palette();
        let accent = self.inspector_accent();
        let layout = SettingsWindow::new(ctx, 660.0, 360.0);
        let document_kind = self.session.document.kind;
        let detail = format!(
            "{} · {}",
            state.format.extension().to_uppercase(),
            document_kind.label()
        );
        let mut close = false;
        let mut continue_to_save = false;
        let modal = layout
            .modal(ctx, "export-options-window", palette)
            .show(ctx, |ui| {
                layout.begin(ui, palette, accent);
                close = settings::header(
                    ui,
                    "Export Options",
                    "Export Options Close",
                    &mut self.control_rects,
                    palette,
                );
                settings::tabs(
                    ui,
                    &[
                        (Icon::Documents, "Content"),
                        (Icon::PageView, "Layout"),
                        (Icon::Title, "Formatting"),
                        (Icon::Documents, "Compatibility"),
                    ],
                    &mut state.tab,
                    "Export Options Tab",
                    &mut self.control_rects,
                    palette,
                    accent,
                );
                settings::context(ui, "EXPORT", &detail, palette, accent);
                let body = layout.body(ui);
                self.control_rects
                    .insert("Export Options Content".into(), body);
                let mut content = ui.new_child(egui::UiBuilder::new().max_rect(body));
                content.set_clip_rect(body.intersect(ui.clip_rect()));
                settings::scroll(&mut content, ("export-options-content", state.tab), |ui| {
                    match state.tab {
                        0 => {
                            settings::heading(
                                ui,
                                "Content",
                                if state.format.is_native_fdx() {
                                    "Export native screenplay and production markup. Scrupulous-only data requires a Scrupulous document or a standard FDX export."
                                } else {
                                    "Choose which document material to include."
                                },
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.include_title_page.as_mut(),
                                "Include title page",
                                "Add the document’s title page when this format supports one.",
                                "Export Include Title Page",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.include_notes.as_mut(),
                                "Include attached notes",
                                if state.format.is_fdx()
                                    || matches!(
                                        state.format,
                                        ExportFormat::FadeIn
                                            | ExportFormat::Fountain
                                            | ExportFormat::SimplifiedFountain
                                            | ExportFormat::ScrupulousStudio
                                    ) {
                                    "Keep attached notes in this format’s native note feature."
                                } else {
                                    "Append attached notes in a clearly labeled section."
                                },
                                "Export Include Notes",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.include_resolved_notes.as_mut(),
                                "Include resolved notes",
                                "Include resolved note text; formats without note status label it [Resolved].",
                                "Export Include Resolved Notes",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.include_scene_numbers.as_mut(),
                                "Include scene numbers",
                                "Keep assigned scene numbers in the exported screenplay.",
                                "Export Include Scene Numbers",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.include_outline_elements.as_mut(),
                                "Include sections and synopses",
                                "Export outline headings and synopsis paragraphs where supported.",
                                "Export Include Outline",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.include_omitted_scenes.as_mut(),
                                "Include omitted scenes",
                                "Keep scenes marked omitted in the exported screenplay.",
                                "Export Include Omitted Scenes",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.include_navigation_links.as_mut(),
                                "Include linked navigation",
                                "Add a linked scene or chapter list to HTML and EPUB exports.",
                                "Export Include Navigation Links",
                                &mut self.control_rects,
                                palette,
                            );
                        }
                        1 => {
                            settings::heading(
                                ui,
                                "Layout",
                                "Choose how page and chapter boundaries are handled.",
                                palette,
                            );
                            if state.options.page_layout_text != Some(false) {
                                paper_size_option(
                                    ui,
                                    state.options.paper_size.as_mut(),
                                    &mut self.control_rects,
                                    palette,
                                );
                            }
                            export_checkbox(
                                ui,
                                state.options.preserve_page_breaks.as_mut(),
                                "Preserve page breaks",
                                "Keep explicit page breaks in the exported document.",
                                "Export Preserve Page Breaks",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.recalculate_fdx_scenes.as_mut(),
                                "Recalculate scene pages and lengths",
                                "Refresh the page labels and eighths shown in Final Draft’s Scene Navigator.",
                                "Export Recalculate FDX Scenes",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.page_layout_text.as_mut(),
                                "Use screenplay page layout",
                                "Position screenplay lines on the page grid and separate pages with form feeds.",
                                "Export Text Page Layout",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.chapters_start_new_page.as_mut(),
                                "Start chapters on a new page",
                                "Apply Novel chapter and part page starts where this format supports them.",
                                "Export Chapters Start New Page",
                                &mut self.control_rects,
                                palette,
                            );
                        }
                        2 => {
                            settings::heading(
                                ui,
                                "Formatting",
                                "Choose which writing and style conventions to carry over.",
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.preserve_inline_formatting.as_mut(),
                                "Preserve inline formatting",
                                "Keep bold, italic, underline, and strikethrough text styles.",
                                "Export Preserve Inline Formatting",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.apply_smart_apostrophes.as_mut(),
                                "Apply smart apostrophes",
                                "Use the document’s smart apostrophe convention for this export.",
                                "Export Apply Smart Apostrophes",
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.scrivener_split_at_scene_headings.as_mut(),
                                "Split Scrivener documents at scene headings",
                                "Add Scrivener split markers before each scene or chapter.",
                                "Export Scrivener Split",
                                &mut self.control_rects,
                                palette,
                            );
                        }
                        _ => {
                            settings::heading(
                                ui,
                                "Compatibility",
                                "Tune plain-text files for the tools and systems that will open them.",
                                palette,
                            );
                            line_ending_option(
                                ui,
                                &mut state.options.text_line_ending,
                                &mut self.control_rects,
                                palette,
                            );
                            export_checkbox(
                                ui,
                                state.options.utf8_bom.as_mut(),
                                "Add a UTF-8 byte-order mark",
                                "Help older Windows tools detect UTF-8 text correctly.",
                                "Export UTF-8 BOM",
                                &mut self.control_rects,
                                palette,
                            );
                        }
                    }
                    if no_options_for_tab(&state.options, state.tab) {
                        ui.label(
                            RichText::new(if state.format == ExportFormat::ScrupulousStudio {
                                "Scrupulous keeps the complete document and its structure."
                            } else {
                                "This format does not expose additional settings in this section."
                            })
                            .size(11.0)
                            .color(palette.muted),
                        );
                    }
                });

                let (footer, _) = ui.allocate_exact_size(
                    Vec2::new(layout.width, 52.0),
                    Sense::hover(),
                );
                ui.painter()
                    .hline(footer.x_range(), footer.top(), Stroke::new(1.0, palette.line));
                let continue_rect = Rect::from_min_size(
                    Pos2::new(footer.right() - 154.0, footer.center().y - 14.0),
                    Vec2::new(134.0, 28.0),
                );
                let cancel_rect = continue_rect.translate(Vec2::new(-98.0, 0.0));
                let cancel = ui.put(cancel_rect, egui::Button::new("Cancel").corner_radius(0));
                let proceed = ui.put(
                    continue_rect,
                    egui::Button::new(RichText::new("Continue to Save").color(palette.chrome))
                        .fill(accent)
                        .corner_radius(0),
                );
                self.control_rects
                    .insert("Cancel Export Options".into(), cancel.rect);
                self.control_rects
                    .insert("Continue to Save".into(), proceed.rect);
                close |= cancel.clicked();
                continue_to_save = proceed.clicked();
            });
        self.control_rects
            .insert("Export Options Window".into(), modal.response.rect);

        if continue_to_save {
            self.pending_export_options = Some((state.document, state.format, state.options));
            self.file_action = Some(FileAction::ExportFormat(state.format));
        } else if !close && !modal.should_close() {
            self.export_options = Some(state);
        }
    }
}

fn export_checkbox(
    ui: &mut egui::Ui,
    value: Option<&mut bool>,
    title: &str,
    description: &str,
    key: &str,
    controls: &mut ControlRects,
    palette: Palette,
) {
    let Some(value) = value else {
        return;
    };
    settings::checkbox(ui, value, title, key, controls);
    ui.label(RichText::new(description).size(10.5).color(palette.muted));
    ui.add_space(5.0);
}

fn no_options_for_tab(options: &DocumentExportOptions, tab: usize) -> bool {
    match tab {
        0 => {
            options.include_title_page.is_none()
                && options.include_notes.is_none()
                && options.include_resolved_notes.is_none()
                && options.include_scene_numbers.is_none()
                && options.include_omitted_scenes.is_none()
                && options.include_outline_elements.is_none()
                && options.include_navigation_links.is_none()
        }
        1 => {
            options.paper_size.is_none()
                && options.preserve_page_breaks.is_none()
                && options.recalculate_fdx_scenes.is_none()
                && options.page_layout_text.is_none()
                && options.chapters_start_new_page.is_none()
        }
        2 => {
            options.preserve_inline_formatting.is_none()
                && options.apply_smart_apostrophes.is_none()
                && options.scrivener_split_at_scene_headings.is_none()
        }
        _ => options.text_line_ending.is_none() && options.utf8_bom.is_none(),
    }
}

fn paper_size_option(
    ui: &mut egui::Ui,
    paper: Option<&mut Paper>,
    controls: &mut ControlRects,
    palette: Palette,
) {
    let Some(paper) = paper else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Paper size").size(11.0).color(palette.ink));
        let selected_text = paper.label();
        let response = egui::ComboBox::from_id_salt("export-options-paper-size")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                for option in Paper::ALL {
                    ui.selectable_value(paper, *option, option.label());
                }
            });
        controls.insert("Export Paper Size".into(), response.response.rect);
    });
    ui.label(
        RichText::new("Choose the page dimensions for this export.")
            .size(10.5)
            .color(palette.muted),
    );
    ui.add_space(5.0);
}

fn line_ending_option(
    ui: &mut egui::Ui,
    value: &mut Option<scrupulous_switcher::ExportLineEnding>,
    controls: &mut ControlRects,
    palette: Palette,
) {
    if value.is_none() {
        return;
    }
    let selected_text = match value.unwrap_or(scrupulous_switcher::ExportLineEnding::Lf) {
        scrupulous_switcher::ExportLineEnding::Lf => "LF (Unix / macOS)",
        scrupulous_switcher::ExportLineEnding::CrLf => "CRLF (Windows)",
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Line endings").size(11.0).color(palette.ink));
        let response = egui::ComboBox::from_id_salt("export-options-line-endings")
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    value,
                    Some(scrupulous_switcher::ExportLineEnding::Lf),
                    "LF (Unix / macOS)",
                );
                ui.selectable_value(
                    value,
                    Some(scrupulous_switcher::ExportLineEnding::CrLf),
                    "CRLF (Windows)",
                );
            });
        controls.insert("Export Line Endings".into(), response.response.rect);
    });
    ui.label(
        RichText::new(match *value {
            Some(scrupulous_switcher::ExportLineEnding::CrLf) => {
                "Use Windows-style CRLF line endings."
            }
            _ => "Use Unix-style LF line endings.",
        })
        .size(10.5)
        .color(palette.muted),
    );
    ui.add_space(5.0);
}
