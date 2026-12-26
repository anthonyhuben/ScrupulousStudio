use egui::Rect;

/// Egui removes the leading space when it justifies a row. Lay out the first
/// row at the available width after the indent, then place it at the indent.
pub(super) fn layout_indented_paragraph(
    ui: &egui::Ui,
    job: egui::text::LayoutJob,
) -> std::sync::Arc<egui::Galley> {
    let indent = job
        .sections
        .first()
        .map_or(0.0, |section| section.leading_space);
    if !job.justify || indent <= 0.0 || !job.wrap.max_width.is_finite() {
        return ui.fonts_mut(|fonts| fonts.layout_job(job));
    }

    let mut first_job = job.clone();
    first_job.sections[0].leading_space = 0.0;
    first_job.wrap.max_width = (first_job.wrap.max_width - indent).max(1.0);
    let first = ui.fonts_mut(|fonts| fonts.layout_job(first_job));
    let mut galley = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
    match (first.rows.first(), galley.rows.first()) {
        (Some(first_row), Some(original_row))
            if first_row.glyphs.len() == original_row.glyphs.len() =>
        {
            let mut first_row = first_row.clone();
            first_row.pos.x += indent;
            let galley = std::sync::Arc::make_mut(&mut galley);
            galley.rows[0] = first_row;
            galley.rect = galley
                .rows
                .iter()
                .fold(Rect::ZERO, |rect, row| rect | row.rect());
            galley.mesh_bounds = galley.rows.iter().fold(Rect::NOTHING, |bounds, row| {
                bounds | row.visuals.mesh_bounds.translate(row.pos.to_vec2())
            });
        }
        _ => {
            // If rounding changes the wrap point, retain correct cursor offsets
            // and the indent by using the left aligned layout.
            let mut fallback = job;
            fallback.justify = false;
            return ui.fonts_mut(|fonts| fonts.layout_job(fallback));
        }
    }
    galley
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn justified_paragraph_keeps_first_line_indent() {
        let context = egui::Context::default();
        let mut output = context.run_ui(Default::default(), |ui| {
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = 220.0;
            job.justify = true;
            let format = egui::text::TextFormat::simple(
                egui::FontId::proportional(16.0),
                egui::Color32::WHITE,
            );
            job.append(
                "The first paragraph has enough words ",
                24.0,
                format.clone(),
            );
            job.append("to wrap across several lines of text.", 0.0, format);
            let galley = layout_indented_paragraph(ui, job);
            assert!(galley.rows.len() > 1);
            let first = &galley.rows[0];
            let second = &galley.rows[1];
            assert!((first.pos.x + first.glyphs[0].pos.x - 24.0).abs() < 1.0);
            assert!((second.pos.x + second.glyphs[0].pos.x).abs() < 1.0);
            assert!(first.pos.x + first.size.x <= 221.0);
        });
        output.textures_delta.clear();
    }
}
