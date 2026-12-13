//! Selectable, font-embedded Gender Analysis report with paginated character detail.
use krilla::{
    color::rgb,
    geom::{PathBuilder, Point},
    page::PageSettings,
    paint::Fill,
    surface::Surface,
    text::{Font, Tag, TextDirection},
};
use scrupulous_studio_doc::{Gender, GenderAnalysis};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Error(String);

const INK: (u8, u8, u8) = (35, 42, 48);
const MUTED: (u8, u8, u8) = (100, 109, 118);
const COLORS: [(u8, u8, u8); 3] = [(52, 104, 121), (22, 155, 185), (129, 102, 132)];

fn text(
    surface: &mut Surface<'_>,
    font: &Font,
    pos: (f32, f32),
    size: f32,
    value: &str,
    color: (u8, u8, u8),
) {
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(color.0, color.1, color.2).into(),
        ..Fill::default()
    }));
    surface.draw_text(
        Point::from_xy(pos.0, pos.1),
        font.clone(),
        size,
        value,
        false,
        TextDirection::Auto,
    );
}
fn rect(surface: &mut Surface<'_>, bounds: (f32, f32, f32, f32), color: (u8, u8, u8)) {
    let (x, y, w, h) = bounds;
    let mut path = PathBuilder::new();
    path.move_to(x, y);
    path.line_to(x + w, y);
    path.line_to(x + w, y + h);
    path.line_to(x, y + h);
    path.close();
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(color.0, color.1, color.2).into(),
        ..Fill::default()
    }));
    if let Some(path) = path.finish() {
        surface.draw_path(&path);
    }
}
fn breakdown(
    surface: &mut Surface<'_>,
    fonts: &[Font; 2],
    heading: &str,
    values: [usize; 3],
    y: f32,
) {
    text(surface, &fonts[1], (48.0, y), 12.0, heading, MUTED);
    rect(surface, (48.0, y + 13.0, 516.0, 22.0), (230, 234, 237));
    let total: usize = values.iter().sum();
    let percentages = GenderAnalysis::percentages(values);
    let mut x = 48.0;
    for gender in Gender::ALL {
        let index = gender.index();
        let width = if total == 0 {
            0.0
        } else {
            516.0 * values[index] as f32 / total as f32
        };
        if width > 0.0 {
            rect(surface, (x, y + 13.0, width, 22.0), COLORS[index]);
        }
        x += width;
        let row = y + 58.0 + index as f32 * 21.0;
        text(
            surface,
            &fonts[1],
            (48.0, row),
            12.0,
            gender.label(),
            COLORS[index],
        );
        text(
            surface,
            &fonts[0],
            (421.0, row),
            12.0,
            &format!("{:>7}", values[index]),
            INK,
        );
        text(
            surface,
            &fonts[0],
            (520.0, row),
            12.0,
            &format!("{:>3}%", percentages[index]),
            INK,
        );
    }
}

pub fn pdf(title: &str, report: &GenderAnalysis) -> Result<Vec<u8>, Error> {
    for value in std::iter::once(title).chain(report.characters.iter().map(|c| c.name.as_str())) {
        if let Some(c) = scrupulous_studio_fonts::unsupported_sans(value) {
            return Err(Error(format!(
                "Scrupulous Sans does not contain U+{:04X} ({c}); report export stopped to avoid losing text",
                c as u32
            )));
        }
    }
    let font = |weight| {
        Font::new_variable(
            scrupulous_studio_fonts::SANS_REGULAR.bytes.to_vec().into(),
            scrupulous_studio_fonts::SANS_REGULAR.index,
            &[(Tag::new(b"wght"), weight)],
        )
        .ok_or_else(|| Error("Unable to load the report font".into()))
    };
    let fonts = [font(400.0)?, font(700.0)?];
    let settings = || {
        PageSettings::from_wh(612.0, 792.0).ok_or_else(|| Error("Invalid report page size".into()))
    };
    let mut pdf = krilla::Document::new();
    let mut page = pdf.start_page_with(settings()?);
    let mut surface = page.surface();
    text(
        &mut surface,
        &fonts[1],
        (48.0, 59.0),
        23.0,
        "Gender Analysis",
        INK,
    );
    let normalized = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut short: String = normalized.chars().take(210).collect();
    if normalized.chars().count() > 210 {
        short.truncate(
            short
                .char_indices()
                .nth(207)
                .map_or(short.len(), |(b, _)| b),
        );
        short.push_str("...");
    }
    for (i, row) in scrupulous_studio_layout::wrap(&short, 70)
        .iter()
        .take(3)
        .enumerate()
    {
        text(
            &mut surface,
            &fonts[0],
            (48.0, 86.0 + i as f32 * 15.0),
            12.0,
            row,
            MUTED,
        );
    }
    breakdown(
        &mut surface,
        &fonts,
        "CHARACTERS",
        report.totals.each_ref().map(|t| t.characters),
        143.0,
    );
    breakdown(
        &mut surface,
        &fonts,
        "DIALOGUE - LINES",
        report.totals.each_ref().map(|t| t.lines),
        293.0,
    );
    breakdown(
        &mut surface,
        &fonts,
        "DIALOGUE - WORDS SPOKEN",
        report.totals.each_ref().map(|t| t.words),
        443.0,
    );
    rect(&mut surface, (48.0, 575.0, 516.0, 1.0), (220, 225, 229));
    text(
        &mut surface,
        &fonts[1],
        (48.0, 605.0),
        12.0,
        "INTERACTIONS",
        MUTED,
    );
    let n = report.scenes_with_women;
    text(
        &mut surface,
        &fonts[0],
        (48.0, 632.0),
        13.0,
        &format!(
            "{n} {} with two or more women speaking",
            if n == 1 { "scene" } else { "scenes" }
        ),
        INK,
    );
    text(
        &mut surface,
        &fonts[0],
        (48.0, 655.0),
        11.0,
        &format!("{} scenes analyzed", report.scenes),
        MUTED,
    );
    for (i, value) in [
        "Role words are detected automatically; manual choices take precedence.",
        "Lines count nonempty dialogue paragraphs, independent of wrapping.",
        "Parentheticals and omitted scenes are excluded.",
    ]
    .iter()
    .enumerate()
    {
        text(
            &mut surface,
            &fonts[0],
            (48.0, 700.0 + i as f32 * 14.0),
            10.0,
            value,
            MUTED,
        );
    }
    text(
        &mut surface,
        &fonts[0],
        (48.0, 763.0),
        9.0,
        "Scrupulous | Gender Analysis | 1",
        MUTED,
    );
    surface.finish();
    page.finish();

    let mut index = 0;
    let mut name_offset = 0;
    let mut number = 2;
    let detail_rows: Vec<_> = report
        .characters
        .iter()
        .map(|c| scrupulous_studio_layout::wrap(&c.name, 40))
        .collect();
    while index < report.characters.len() {
        let mut page = pdf.start_page_with(settings()?);
        let mut surface = page.surface();
        text(
            &mut surface,
            &fonts[1],
            (48.0, 59.0),
            20.0,
            "Character Assignments",
            INK,
        );
        for (x, value) in [
            (48.0, "Character"),
            (326.0, "Category"),
            (444.0, "Lines"),
            (514.0, "Words"),
        ] {
            text(&mut surface, &fonts[1], (x, 93.0), 11.0, value, MUTED);
        }
        let mut y = 119.0_f32;
        while let Some(character) = report.characters.get(index) {
            let rows = &detail_rows[index];
            let remaining = rows.len() - name_offset;
            let capacity = ((734.0 - y - 10.0) / 13.0).floor().max(0.0) as usize;
            if capacity == 0
                || (name_offset == 0 && remaining <= 46 && remaining > capacity && y > 119.0)
            {
                break;
            }
            let count = remaining.min(capacity);
            let height = count as f32 * 13.0 + 10.0;
            if index % 2 == 0 {
                rect(
                    &mut surface,
                    (44.0, y - 12.0, 524.0, height),
                    (244, 247, 249),
                );
            }
            for (i, row) in rows.iter().skip(name_offset).take(count).enumerate() {
                text(
                    &mut surface,
                    &fonts[0],
                    (48.0, y + i as f32 * 13.0),
                    10.0,
                    row,
                    INK,
                );
            }
            text(
                &mut surface,
                &fonts[0],
                (326.0, y),
                10.0,
                character.gender.label(),
                COLORS[character.gender.index()],
            );
            text(
                &mut surface,
                &fonts[0],
                (444.0, y),
                10.0,
                &character.lines.to_string(),
                INK,
            );
            text(
                &mut surface,
                &fonts[0],
                (514.0, y),
                10.0,
                &character.words.to_string(),
                INK,
            );
            y += height;
            name_offset += count;
            if name_offset == rows.len() {
                index += 1;
                name_offset = 0;
            } else {
                break;
            }
        }
        text(
            &mut surface,
            &fonts[0],
            (48.0, 763.0),
            9.0,
            &format!("Scrupulous | Gender Analysis | {number}"),
            MUTED,
        );
        surface.finish();
        page.finish();
        number += 1;
    }
    pdf.finish()
        .map_err(|e| Error(format!("Could not generate Gender Analysis PDF: {e}")))
}
