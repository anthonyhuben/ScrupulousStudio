//! Microsoft Word (.docx) document import and export adapter.
use crate::{Error, Result, zip};
use scrupulous_studio_doc::{
    Document, Element, Paper, Paragraph, TextStyle, TitleAlignment, TitleField,
};

const MAX_DOCX_XML_PART: usize = 16 * 1024 * 1024;
const MAX_DOCX_XML_TOTAL: usize = 32 * 1024 * 1024;
const MAX_XML_NODES: usize = 500_000;
const MAX_XML_DEPTH: usize = 64;

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn document_xml(doc: &Document, body: &str) -> String {
    let (width, height) = doc.paper.size();
    let section = page_section_properties(
        doc,
        (width * 20.0).round() as u32,
        (height * 20.0).round() as u32,
    );
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr>{section}</w:sectPr></w:body></w:document>"
    )
}

fn page_section_properties(doc: &Document, width: u32, height: u32) -> String {
    let settings = &doc.header_footer;
    let separate_first_page = (settings.show_header && !settings.header_first_page)
        || (settings.show_footer && !settings.footer_first_page);
    let mut section = String::new();
    if settings.show_header {
        section.push_str("<w:headerReference w:type=\"default\" r:id=\"rId2\"/>");
        if separate_first_page {
            let id = if settings.header_first_page {
                "rId2"
            } else {
                "rId4"
            };
            section.push_str(&format!(
                "<w:headerReference w:type=\"first\" r:id=\"{id}\"/>"
            ));
        }
    }
    if settings.show_footer {
        section.push_str("<w:footerReference w:type=\"default\" r:id=\"rId3\"/>");
        if separate_first_page {
            let id = if settings.footer_first_page {
                "rId3"
            } else {
                "rId5"
            };
            section.push_str(&format!(
                "<w:footerReference w:type=\"first\" r:id=\"{id}\"/>"
            ));
        }
    }
    let horizontal_margin = if doc.kind.is_novel() { 2160 } else { 1440 };
    section.push_str(&format!(
        "<w:pgSz w:w=\"{width}\" w:h=\"{height}\"/><w:pgMar w:top=\"1440\" w:right=\"{horizontal_margin}\" w:bottom=\"1440\" w:left=\"{horizontal_margin}\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/><w:pgNumType w:start=\"{}\"/>",
        settings.starting_page.max(1)
    ));
    if separate_first_page {
        section.push_str("<w:titlePg/>");
    }
    section
}

fn empty_header_footer_xml(footer: bool) -> String {
    let tag = if footer { "ftr" } else { "hdr" };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:{tag} xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:p/></w:{tag}>"
    )
}

fn header_footer_xml(template: &str, doc: &Document, footer: bool) -> String {
    let fields = template_slots(template);
    let margins = if doc.kind.is_novel() { 216.0 } else { 144.0 };
    let content_width = ((doc.paper.size().0 - margins).max(72.0) * 20.0).round() as u32;
    let center = content_width / 2;
    let mut paragraph = format!(
        "<w:p><w:pPr><w:tabs><w:tab w:val=\"center\" w:pos=\"{center}\"/><w:tab w:val=\"right\" w:pos=\"{content_width}\"/></w:tabs><w:spacing w:after=\"0\"/></w:pPr>"
    );
    let [left, middle, right] = fields;
    if !left.is_empty() {
        append_header_text(&mut paragraph, &left, doc);
    }
    if !middle.is_empty() {
        paragraph.push_str("<w:r><w:tab/></w:r>");
        append_header_text(&mut paragraph, &middle, doc);
    }
    if !right.is_empty() {
        if middle.is_empty() {
            paragraph.push_str("<w:r><w:tab/><w:tab/></w:r>");
        } else {
            paragraph.push_str("<w:r><w:tab/></w:r>");
        }
        append_header_text(&mut paragraph, &right, doc);
    } else if middle.is_empty() && left.is_empty() {
        // Preserve a valid, editable paragraph for an empty template.
    }
    paragraph.push_str("</w:p>");
    let tag = if footer { "ftr" } else { "hdr" };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:{tag} xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{paragraph}</w:{tag}>"
    )
}

fn template_slots(template: &str) -> [String; 3] {
    let parts: Vec<&str> = template.split('\t').collect();
    match parts.as_slice() {
        [single] if single.contains("{{Page") => [String::new(), String::new(), (*single).into()],
        [single] => [(*single).into(), String::new(), String::new()],
        [left, second] if second.contains("{{Page") => {
            [(*left).into(), String::new(), (*second).into()]
        }
        [left, second] => [(*left).into(), (*second).into(), String::new()],
        [left, middle, right] => [(*left).into(), (*middle).into(), (*right).into()],
        [left, rest @ ..] => {
            let middle = rest.get(rest.len() / 2).copied().unwrap_or("");
            let right = rest.last().copied().unwrap_or("");
            [(*left).into(), middle.into(), right.into()]
        }
        [] => [String::new(), String::new(), String::new()],
    }
}

fn append_header_text(out: &mut String, text: &str, doc: &Document) {
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&xml_escape(&rest[..start]));
        let token_start = &rest[start + 2..];
        let Some(end) = token_start.find("}}") else {
            out.push_str(&xml_escape(&rest[start..]));
            return;
        };
        let key = token_start[..end].trim();
        if key == "Chapter" && doc.kind.is_novel() {
            out.push_str("<w:fldSimple w:instr=\" STYLEREF &quot;Heading 1&quot; \\* Upper \"><w:r><w:t>CHAPTER</w:t></w:r></w:fldSimple>");
        } else if matches!(key, "Page" | "Page #" | "Label") {
            out.push_str(&format!(
                "<w:fldSimple w:instr=\" PAGE \"><w:r><w:t>{}</w:t></w:r></w:fldSimple>",
                doc.header_footer.starting_page.max(1)
            ));
        } else {
            let value = match key {
                "Title" | "File Name" | "FileName" => doc.title_page.title.trim().to_owned(),
                "Author" => doc.title_page.author.trim().to_owned(),
                "Last Name" => {
                    let name = doc
                        .paragraphs
                        .iter()
                        .find(|paragraph| doc.element_name(paragraph) == "MLA Name")
                        .map(|paragraph| paragraph.text.trim())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| doc.title_page.author.trim());
                    name.split_whitespace().last().unwrap_or("").to_owned()
                }
                "Date" | "Last Revised" => doc.title_page.draft_date.trim().to_owned(),
                "Active Revision" | "Draft" | "Collated Revisions" => doc
                    .active_revision
                    .and_then(|id| doc.revisions.iter().find(|revision| revision.id == id))
                    .map(|revision| revision.label())
                    .unwrap_or_default(),
                "Scene" | "Recipient" => String::new(),
                _ => format!("{{{{{key}}}}}"),
            };
            out.push_str(&xml_escape(&value));
        }
        rest = &token_start[end + 2..];
    }
    out.push_str(&xml_escape(rest));
}

pub fn write(doc: &Document) -> Result<Vec<u8>> {
    doc.validate()?;
    if doc.kind.is_long_form() {
        return write_novel(doc);
    }

    // Emit paragraphs with named screenplay styles so Word keeps both editable text and
    // enough semantic information for this adapter to recognize elements on a later import.
    let mut body = String::with_capacity(16 * 1024);
    if doc.include_title_page && has_title_page(doc) {
        write_screenplay_title_page(doc, &mut body);
        body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
    }

    let mut index = 0;
    while index < doc.paragraphs.len() {
        let paragraph = &doc.paragraphs[index];
        if paragraph.kind == Element::PageBreak {
            body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
            index += 1;
            continue;
        }
        if !paragraph.kind.is_printed() {
            index += 1;
            continue;
        }
        if paragraph.kind == Element::Character
            && let Some((left_end, right_start, right_end)) =
                dual_dialogue_pair(&doc.paragraphs, index)
        {
            body.push_str(&write_dual_dialogue_table(
                doc,
                index..left_end,
                right_start..right_end,
            ));
            index = right_end;
            continue;
        }
        body.push_str(&write_screenplay_paragraph(doc, paragraph));
        index += 1;
    }

    let document_xml = document_xml(doc, &body);
    pack_docx(&document_xml, &screenplay_styles_xml(), doc)
}

fn screenplay_styles_xml() -> String {
    let mut styles = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/>\
         <w:pPr><w:spacing w:line=\"240\" w:lineRule=\"exact\"/></w:pPr>\
         <w:rPr><w:rFonts w:ascii=\"Courier Prime\" w:hAnsi=\"Courier Prime\"/><w:sz w:val=\"24\"/></w:rPr></w:style>",
    );
    for (id, name) in [
        ("SceneHeading", "Scene Heading"),
        ("Action", "Action"),
        ("Character", "Character"),
        ("Dialogue", "Dialogue"),
        ("Parenthetical", "Parenthetical"),
        ("Transition", "Transition"),
        ("Shot", "Shot"),
        ("General", "General"),
        ("Centered", "Centered"),
        ("Lyrics", "Lyrics"),
    ] {
        styles.push_str(&format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/></w:style>"
        ));
    }
    styles.push_str("</w:styles>");
    styles
}

fn element_style_id(kind: Element) -> &'static str {
    match kind {
        Element::SceneHeading => "SceneHeading",
        Element::Action => "Action",
        Element::Character => "Character",
        Element::Dialogue => "Dialogue",
        Element::Parenthetical => "Parenthetical",
        Element::Transition => "Transition",
        Element::Shot => "Shot",
        Element::General => "General",
        Element::Centered => "Centered",
        Element::Lyrics => "Lyrics",
        Element::Section => "Section",
        Element::Synopsis => "Synopsis",
        Element::PageBreak => "Normal",
    }
}

fn paragraph_properties(doc: &Document, paragraph: &Paragraph, page_break_before: bool) -> String {
    let format = doc.element_format_ref(paragraph);
    let mut properties = format!(
        "<w:pPr><w:pStyle w:val=\"{}\"/>",
        element_style_id(paragraph.kind)
    );
    let align = match format.alignment {
        TitleAlignment::Left => "left",
        TitleAlignment::Center => "center",
        TitleAlignment::Right => "right",
        TitleAlignment::Justify => "both",
    };
    properties.push_str(&format!("<w:jc w:val=\"{align}\"/>"));
    let page_width_inches = doc.paper.size().0 / 72.0;
    // Scrupulous positions screenplay text from the page edge. Word indents are
    // relative to the fixed one-inch page margins used in the section properties.
    // Convert inches to Word twips (1/1440 inch), subtracting the fixed one-inch page margin
    // because Word's paragraph indent is measured from the text area's edge.
    let left = ((format.left - 1.0).max(0.0) * 1440.0).round() as u32;
    let right = ((page_width_inches - format.right - 1.0).max(0.0) * 1440.0).round() as u32;
    let first_line = (format.first_line_indent * 1440.0).round() as i32;
    if left > 0 || right > 0 || first_line != 0 {
        if first_line < 0 {
            properties.push_str(&format!(
                "<w:ind w:left=\"{left}\" w:right=\"{right}\" w:hanging=\"{}\"/>",
                -first_line
            ));
        } else {
            properties.push_str(&format!(
                "<w:ind w:left=\"{left}\" w:right=\"{right}\" w:firstLine=\"{first_line}\"/>"
            ));
        }
    }
    if page_break_before || format.start_new_page {
        properties.push_str("<w:pageBreakBefore/>");
    }
    let before = (format.space_before.max(0.0) * format.font_size.max(0.0) * 20.0).round() as u32;
    let line = (format.spacing.max(0.5) * 240.0).round() as u32;
    properties.push_str(&format!("<w:spacing w:before=\"{before}\" w:after=\"120\" w:line=\"{line}\" w:lineRule=\"exact\"/></w:pPr>"));
    properties
}

fn screenplay_run(
    text: &str,
    style: TextStyle,
    uppercase: bool,
    forced_bold: bool,
    size: u16,
) -> String {
    let text = if uppercase {
        text.to_uppercase()
    } else {
        text.to_owned()
    };
    let mut out =
        String::from("<w:r><w:rPr><w:rFonts w:ascii=\"Courier Prime\" w:hAnsi=\"Courier Prime\"/>");
    if forced_bold || style.bold {
        out.push_str("<w:b/>");
    }
    if style.italic {
        out.push_str("<w:i/>");
    }
    if style.underline {
        out.push_str("<w:u w:val=\"single\"/>");
    }
    if style.strikethrough {
        out.push_str("<w:strike/>");
    }
    out.push_str(&format!("<w:sz w:val=\"{size}\"/></w:rPr>"));
    append_word_run_content(&mut out, &text);
    out.push_str("</w:r>");
    out
}

fn append_word_run_content(out: &mut String, text: &str) {
    let mut chunk = String::new();
    for character in text.chars() {
        match character {
            '\n' => {
                if !chunk.is_empty() {
                    out.push_str("<w:t xml:space=\"preserve\">");
                    out.push_str(&xml_escape(&chunk));
                    out.push_str("</w:t>");
                    chunk.clear();
                }
                out.push_str("<w:br/>");
            }
            '\t' => {
                if !chunk.is_empty() {
                    out.push_str("<w:t xml:space=\"preserve\">");
                    out.push_str(&xml_escape(&chunk));
                    out.push_str("</w:t>");
                    chunk.clear();
                }
                out.push_str("<w:tab/>");
            }
            _ => chunk.push(character),
        }
    }
    if !chunk.is_empty() || text.is_empty() {
        out.push_str("<w:t xml:space=\"preserve\">");
        out.push_str(&xml_escape(&chunk));
        out.push_str("</w:t>");
    }
}

fn write_screenplay_paragraph(doc: &Document, paragraph: &Paragraph) -> String {
    let mut out = format!("<w:p>{}", paragraph_properties(doc, paragraph, false));
    let forced_bold = matches!(paragraph.kind, Element::SceneHeading | Element::Shot);
    let size = (doc.element_format_ref(paragraph).font_size * 2.0).round() as u16;
    for (text, style) in crate::export_style_runs(doc, paragraph, doc.paragraph_style(paragraph)) {
        out.push_str(&screenplay_run(
            &text,
            style,
            doc.element_format_ref(paragraph).uppercase,
            forced_bold,
            size,
        ));
    }
    out.push_str("</w:p>");
    out
}

fn write_dual_cell_paragraph(doc: &Document, paragraph: &Paragraph) -> String {
    let mut out = format!(
        "<w:p><w:pPr><w:pStyle w:val=\"{}\"/>",
        element_style_id(paragraph.kind)
    );
    match paragraph.kind {
        Element::Character => out.push_str("<w:jc w:val=\"center\"/>"),
        Element::Parenthetical => out.push_str("<w:ind w:left=\"240\"/>"),
        _ => {}
    }
    out.push_str(
        "<w:spacing w:before=\"120\" w:after=\"120\" w:line=\"240\" w:lineRule=\"exact\"/></w:pPr>",
    );
    let size = (doc.element_format_ref(paragraph).font_size * 2.0).round() as u16;
    for (text, style) in crate::export_style_runs(doc, paragraph, doc.paragraph_style(paragraph)) {
        out.push_str(&screenplay_run(
            &text,
            style,
            doc.element_format_ref(paragraph).uppercase,
            matches!(paragraph.kind, Element::SceneHeading | Element::Shot),
            size,
        ));
    }
    out.push_str("</w:p>");
    out
}

fn write_screenplay_title_page(doc: &Document, body: &mut String) {
    let (_, height_points) = doc.paper.size();
    let page_height_twips = (height_points * 20.0).round() as i32;
    let mut fields = TitleField::ALL;
    fields.sort_by(|left, right| left.position().total_cmp(&right.position()));
    let mut previous_position = None;
    for field in fields {
        let text = doc.title_page.text(field);
        if text.trim().is_empty() {
            continue;
        }
        let format = doc.title_page.format(field);
        let position = field.position();
        let target_position = (position * page_height_twips as f32).round() as i32;
        let before = previous_position
            .map_or_else(
                || target_position.saturating_sub(1440),
                |previous| target_position.saturating_sub(previous),
            )
            .max(0) as u32;
        previous_position = Some(target_position);
        let alignment = match format.alignment {
            TitleAlignment::Left => "left",
            TitleAlignment::Center => "center",
            TitleAlignment::Right => "right",
            TitleAlignment::Justify => "both",
        };
        let size = if field == TitleField::Title { 36 } else { 24 };
        body.push_str(&format!(
            "<w:p><w:pPr><w:jc w:val=\"{alignment}\"/><w:spacing w:before=\"{before}\" w:after=\"0\"/></w:pPr>"
        ));
        let text = if format.uppercase {
            text.to_uppercase()
        } else {
            text.to_owned()
        };
        let mut run = String::from(
            "<w:r><w:rPr><w:rFonts w:ascii=\"Courier Prime\" w:hAnsi=\"Courier Prime\"/>",
        );
        if format.style.bold {
            run.push_str("<w:b/>");
        }
        if format.style.italic {
            run.push_str("<w:i/>");
        }
        if format.style.underline {
            run.push_str("<w:u w:val=\"single\"/>");
        }
        if format.style.strikethrough || format.strikethrough {
            run.push_str("<w:strike/>");
        }
        run.push_str(&format!("<w:sz w:val=\"{size}\"/></w:rPr>"));
        for (line_index, line) in text.split('\n').enumerate() {
            if line_index > 0 {
                run.push_str("<w:br/>");
            }
            run.push_str("<w:t xml:space=\"preserve\">");
            run.push_str(&xml_escape(line));
            run.push_str("</w:t>");
        }
        run.push_str("</w:r></w:p>");
        body.push_str(&run);
    }
}

fn dialogue_paragraph(kind: Element) -> bool {
    matches!(
        kind,
        Element::Character | Element::Dialogue | Element::Parenthetical | Element::Lyrics
    )
}

/// Returns the first block end, the right-side character index, and the right block end.
fn dual_dialogue_pair(paragraphs: &[Paragraph], start: usize) -> Option<(usize, usize, usize)> {
    if paragraphs.get(start)?.kind != Element::Character {
        return None;
    }
    let right_start = (start + 1..paragraphs.len()).find(|&index| {
        let paragraph = &paragraphs[index];
        paragraph.kind == Element::Character && paragraph.dual
            || !dialogue_paragraph(paragraph.kind)
    })?;
    if paragraphs[right_start].kind != Element::Character || !paragraphs[right_start].dual {
        return None;
    }
    let right_end = (right_start + 1..paragraphs.len())
        .find(|&index| {
            let paragraph = &paragraphs[index];
            paragraph.kind == Element::PageBreak
                || !dialogue_paragraph(paragraph.kind)
                || paragraph.kind == Element::Character
        })
        .unwrap_or(paragraphs.len());
    Some((right_start, right_start, right_end))
}

fn write_dual_dialogue_table(
    doc: &Document,
    left: std::ops::Range<usize>,
    right: std::ops::Range<usize>,
) -> String {
    let (page_width, _) = doc.paper.size();
    let content_width = ((page_width - 144.0).max(72.0) * 20.0).round() as u32;
    let left_width = content_width / 2;
    let right_width = content_width - left_width;
    let write_cell = |range: std::ops::Range<usize>, width: u32| {
        let mut cell = format!("<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>");
        let mut has_paragraph = false;
        for paragraph in &doc.paragraphs[range] {
            if paragraph.kind.is_printed() {
                cell.push_str(&write_dual_cell_paragraph(doc, paragraph));
                has_paragraph = true;
            }
        }
        if !has_paragraph {
            cell.push_str("<w:p/>");
        }
        cell.push_str("</w:tc>");
        cell
    };
    format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{content_width}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/><w:tblBorders><w:top w:val=\"nil\"/><w:left w:val=\"nil\"/><w:bottom w:val=\"nil\"/><w:right w:val=\"nil\"/><w:insideH w:val=\"nil\"/><w:insideV w:val=\"nil\"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w=\"{left_width}\"/><w:gridCol w:w=\"{right_width}\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>",
        write_cell(left, left_width),
        write_cell(right, right_width),
    )
}

fn write_novel(doc: &Document) -> Result<Vec<u8>> {
    let mut body = String::with_capacity(16 * 1024);
    let width = doc.paper.size().0;
    let paper_width_inches = width / 72.0;
    if doc.include_title_page && has_title_page(doc) {
        for field in TitleField::ALL {
            let text = doc.title_page.text(field);
            if text.trim().is_empty() {
                continue;
            }
            let format = doc.title_page.format(field);
            let align = match format.alignment {
                TitleAlignment::Left => "left",
                TitleAlignment::Center => "center",
                TitleAlignment::Right => "right",
                TitleAlignment::Justify => "both",
            };
            let size = if field == TitleField::Title { 36 } else { 24 };
            body.push_str(&format!(
                "<w:p><w:pPr><w:jc w:val=\"{align}\"/><w:spacing w:before=\"240\" w:after=\"240\"/></w:pPr>"
            ));
            body.push_str(&docx_run(
                text,
                format.style,
                format.strikethrough,
                format.uppercase,
                size,
            ));
            body.push_str("</w:p>\n");
        }
        body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>\n");
    }

    let mut has_content = false;
    for (index, paragraph) in doc.paragraphs.iter().enumerate() {
        if paragraph.kind == Element::PageBreak {
            body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>\n");
            has_content = false;
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        let name = doc.element_name(paragraph);
        let format = doc.element_format_ref(paragraph);
        let style = doc.paragraph_style(paragraph);
        let mut p_properties = String::from("<w:pPr>");
        let paragraph_style = match name {
            "Chapter Title" | "Part Heading" => "Heading1",
            "Chapter Subtitle" => "Heading2",
            _ => "Normal",
        };
        p_properties.push_str(&format!("<w:pStyle w:val=\"{paragraph_style}\"/>"));
        if format.start_new_page && has_content {
            p_properties.push_str("<w:pageBreakBefore/>");
        }
        let align = match format.alignment {
            TitleAlignment::Left => "left",
            TitleAlignment::Center => "center",
            TitleAlignment::Right => "right",
            TitleAlignment::Justify => "both",
        };
        p_properties.push_str(&format!("<w:jc w:val=\"{align}\"/>"));
        let base_margin = if doc.kind.is_novel() { 1.5 } else { 1.0 };
        let left = ((format.left - base_margin).max(0.0) * 1440.0).round() as u32;
        let right =
            ((paper_width_inches - format.right - base_margin).max(0.0) * 1440.0).round() as u32;
        let first_line = (format.first_line_indent * 1440.0).round() as i32;
        if left > 0 || right > 0 || first_line != 0 {
            if first_line < 0 {
                p_properties.push_str(&format!(
                    "<w:ind w:left=\"{left}\" w:right=\"{right}\" w:hanging=\"{}\"/>",
                    -first_line
                ));
            } else {
                p_properties.push_str(&format!(
                    "<w:ind w:left=\"{left}\" w:right=\"{right}\" w:firstLine=\"{first_line}\"/>"
                ));
            }
        }
        let follows_chapter = doc.kind.is_novel()
            && name == "First Paragraph"
            && index > 0
            && matches!(
                doc.element_name(&doc.paragraphs[index - 1]),
                "Chapter Title" | "Chapter Subtitle"
            );
        let before = if doc.kind.is_novel() && name == "Chapter Title" {
            2600
        } else if follows_chapter {
            600
        } else {
            (format.space_before.max(0.0) * format.font_size.max(0.0) * 20.0).round() as u32
        };
        let line = (format.spacing.max(0.5) * 240.0).round() as u32;
        p_properties.push_str(&format!(
            "<w:spacing w:before=\"{before}\" w:after=\"0\" w:line=\"{line}\" w:lineRule=\"auto\"/>"
        ));
        p_properties.push_str("</w:pPr>");
        body.push_str("<w:p>");
        body.push_str(&p_properties);
        let runs = crate::export_style_runs(doc, paragraph, style);
        let combined = if doc.kind.is_novel()
            && name == "Chapter Title"
            && !scrupulous_studio_doc::emphasis::may_contain(&paragraph.text)
        {
            let (label, subtitle) = doc.chapter_heading_parts(&paragraph.text);
            subtitle.map(|subtitle| (label, subtitle))
        } else {
            None
        };
        if let Some((label, subtitle)) = combined {
            // Keep the chapter label in Heading 1 so the running head can use STYLEREF.
            let split = label.chars().count();
            let subtitle_start = split + 2;
            for (text, style) in slice_runs(&runs, 0, split) {
                body.push_str(&docx_run(
                    &text,
                    style,
                    false,
                    true,
                    (format.font_size * 2.0).round() as u16,
                ));
            }
            body.push_str("</w:p>\n");
            body.push_str("<w:p><w:pPr><w:pStyle w:val=\"Heading2\"/><w:jc w:val=\"center\"/><w:spacing w:before=\"700\" w:after=\"0\"/></w:pPr>");
            let end = subtitle_start + subtitle.chars().count();
            for (text, mut style) in slice_runs(&runs, subtitle_start, end) {
                style.italic = false;
                style.bold = false;
                body.push_str(&docx_run(&text, style, false, false, 32));
            }
            body.push_str("</w:p>\n");
        } else {
            for (text, style) in runs {
                body.push_str(&docx_run(
                    &text,
                    style,
                    false,
                    format.uppercase || (doc.kind.is_novel() && name == "Chapter Title"),
                    (format.font_size * 2.0).round() as u16,
                ));
            }
            body.push_str("</w:p>\n");
        }
        has_content = true;
    }

    let document_xml = document_xml(doc, &body);
    pack_docx(&document_xml, &novel_styles_xml(), doc)
}

fn slice_runs(runs: &[(String, TextStyle)], start: usize, end: usize) -> Vec<(String, TextStyle)> {
    let mut offset = 0;
    let mut result = Vec::new();
    for (text, style) in runs {
        let length = text.chars().count();
        let from = start.saturating_sub(offset).min(length);
        let to = end.saturating_sub(offset).min(length);
        if from < to {
            result.push((text.chars().skip(from).take(to - from).collect(), *style));
        }
        offset += length;
        if offset >= end {
            break;
        }
    }
    result
}

fn novel_styles_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
     <w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
     <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>\
     <w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"Heading 1\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/></w:style>\
     <w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"Heading 2\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/></w:style>\
     </w:styles>".into()
}

fn has_title_page(doc: &Document) -> bool {
    TitleField::ALL
        .iter()
        .any(|field| !doc.title_page.text(*field).trim().is_empty())
}

fn docx_run(
    text: &str,
    style: TextStyle,
    strikethrough: bool,
    uppercase: bool,
    size: u16,
) -> String {
    let text = if uppercase {
        text.to_uppercase()
    } else {
        text.to_owned()
    };
    let mut out = String::from(
        "<w:r><w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\"/>",
    );
    if style.bold {
        out.push_str("<w:b/>");
    }
    if style.italic {
        out.push_str("<w:i/>");
    }
    if style.underline {
        out.push_str("<w:u w:val=\"single\"/>");
    }
    if style.strikethrough || strikethrough {
        out.push_str("<w:strike/>");
    }
    out.push_str(&format!("<w:sz w:val=\"{size}\"/></w:rPr>"));
    append_word_run_content(&mut out, &text);
    out.push_str("</w:r>");
    out
}

fn pack_docx(document_xml: &str, styles_xml: &str, doc: &Document) -> Result<Vec<u8>> {
    let mut content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
          <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
          <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
          <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\n\
        </Types>"
    .to_owned();
    content_types = content_types.replace("</Types>", "<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/></Types>");

    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
          <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\n\
        </Relationships>";

    let mut relationships = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
    );
    let mut extra_parts: Vec<(String, Vec<u8>)> = Vec::new();
    let settings = &doc.header_footer;
    if settings.show_header {
        relationships.push_str("<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/>");
        content_types = content_types.replace("</Types>", "<Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/></Types>");
        extra_parts.push((
            "word/header1.xml".into(),
            header_footer_xml(doc.running_header_template(), doc, false).into_bytes(),
        ));
        if !settings.header_first_page {
            relationships.push_str("<Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"headerFirst1.xml\"/>");
            content_types = content_types.replace("</Types>", "<Override PartName=\"/word/headerFirst1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/></Types>");
            extra_parts.push((
                "word/headerFirst1.xml".into(),
                empty_header_footer_xml(false).into_bytes(),
            ));
        }
    }
    if settings.show_footer {
        relationships.push_str("<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>");
        content_types = content_types.replace("</Types>", "<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/></Types>");
        extra_parts.push((
            "word/footer1.xml".into(),
            header_footer_xml(&settings.footer, doc, true).into_bytes(),
        ));
        if !settings.footer_first_page {
            relationships.push_str("<Relationship Id=\"rId5\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footerFirst1.xml\"/>");
            content_types = content_types.replace("</Types>", "<Override PartName=\"/word/footerFirst1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/></Types>");
            extra_parts.push((
                "word/footerFirst1.xml".into(),
                empty_header_footer_xml(true).into_bytes(),
            ));
        }
    }
    relationships.push_str("</Relationships>");

    let mut entries: Vec<(String, Vec<u8>, bool)> = vec![
        (
            "[Content_Types].xml".into(),
            content_types.into_bytes(),
            true,
        ),
        ("_rels/.rels".into(), rels.as_bytes().to_vec(), true),
        (
            "word/document.xml".into(),
            document_xml.as_bytes().to_vec(),
            true,
        ),
        (
            "word/styles.xml".into(),
            styles_xml.as_bytes().to_vec(),
            true,
        ),
        (
            "word/_rels/document.xml.rels".into(),
            relationships.into_bytes(),
            true,
        ),
    ];
    entries.extend(
        extra_parts
            .into_iter()
            .map(|(path, data)| (path, data, true)),
    );
    let borrowed: Vec<_> = entries
        .iter()
        .map(|(path, data, compress)| (path.as_str(), data.as_slice(), *compress))
        .collect();
    zip::pack(&borrowed)
}

mod import;
pub use import::{
    DocxReadDiagnostics, DocxReadResult, parse_docx_xml, read, read_with_diagnostics, read_xml,
};

fn is_scene_heading(text: &str) -> bool {
    let s = text.trim();
    let mut clean = s;
    if let Some((first_tok, rest)) = s.split_once(char::is_whitespace) {
        let token = first_tok.trim_end_matches('.');
        if token
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_alphabetic())
            && token.chars().any(|c| c.is_ascii_digit())
        {
            clean = rest.trim();
        }
    }
    let upper = clean.to_uppercase();
    [
        "INT.",
        "EXT.",
        "INT ",
        "EXT ",
        "INT/EXT",
        "EXT/INT",
        "I/E.",
        "I/E ",
        "EST.",
        "INT./EXT.",
        "EXT./INT.",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

fn is_transition(text: &str) -> bool {
    let upper = text.trim().to_uppercase();
    upper.ends_with("TO:")
        || upper == "FADE IN:"
        || upper == "FADE OUT."
        || upper == "FADE TO BLACK."
        || upper == "CUT TO BLACK."
        || upper == "DISSOLVE TO:"
        || upper == "SMASH CUT TO:"
}

#[cfg(test)]
mod novel_running_head_tests {
    use super::*;

    #[test]
    fn novel_header_uses_chapter_and_page_fields() {
        let doc = Document::new_novel();
        let header = header_footer_xml(doc.running_header_template(), &doc, false);
        assert!(header.contains("STYLEREF &quot;Heading 1&quot;"));
        assert!(header.contains(" PAGE "));
        assert!(!header.contains("{{Chapter}}"));
        assert!(page_section_properties(&doc, 12240, 15840).contains("w:left=\"2160\""));
    }
}
