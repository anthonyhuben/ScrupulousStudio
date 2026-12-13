use crate::xml_escape;
use scrupulous_studio_doc::{Document, Element, TextStyle, TitleAlignment, TitleField};

pub fn write(doc: &Document) -> String {
    write_with_options(doc, true)
}

pub fn write_with_options(doc: &Document, include_navigation_links: bool) -> String {
    if doc.kind.is_long_form() {
        return write_novel(doc, include_navigation_links);
    }
    let mut out = String::new();
    let title = xml_escape(if doc.title_page.title.trim().is_empty() {
        "Screenplay"
    } else {
        &doc.title_page.title
    });

    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n");
    out.push_str("<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n");
    out.push_str(&format!("<title>{title}</title>\n"));
    out.push_str("<style>\n");
    let (paper_width, paper_height) = doc.paper.size();
    out.push_str(&format!(
        ":root {{ --paper-width: {:.2}in; --paper-height: {:.2}in; }}\n",
        paper_width / 72.0,
        paper_height / 72.0
    ));
    out.push_str(
        r#"
body {
  margin: 0;
  padding: 40px 20px;
  background-color: #f2efe9;
  color: #111;
  font-family: "Courier Prime", "Courier New", Courier, monospace;
  font-size: 12pt;
  line-height: 1.15;
}
.page {
  max-width: var(--paper-width);
  margin: 0 auto;
  background: #ffffff;
  padding: 1in;
  box-shadow: 0 4px 16px rgba(0,0,0,0.12);
  min-height: var(--paper-height);
  box-sizing: border-box;
}
.title-page {
  display: flex;
  flex-direction: column;
  justify-content: center;
  align-items: center;
  min-height: 9in;
  text-align: center;
  page-break-after: always;
}
.title-page h1 {
  font-size: 18pt;
  text-decoration: underline;
  margin-bottom: 24px;
  letter-spacing: 1px;
}
.title-page .byline {
  margin-bottom: 8px;
}
.title-page .author {
  font-size: 14pt;
  margin-bottom: 48px;
}
.title-page .contact {
  margin-top: auto;
  align-self: flex-start;
  text-align: left;
  font-size: 10pt;
}
.scene-heading {
  font-weight: bold;
  text-transform: uppercase;
  margin-top: 24px;
  margin-bottom: 12px;
}
.action {
  margin-bottom: 12px;
}
.character {
  margin-left: 37%;
  margin-top: 14px;
  margin-bottom: 0;
  text-transform: uppercase;
}
.parenthetical {
  margin-left: 30%;
  margin-right: 30%;
  margin-bottom: 0;
}
.dialogue {
  margin-left: 20%;
  margin-right: 25%;
  margin-bottom: 12px;
}
.transition {
  margin-left: 65%;
  margin-top: 14px;
  margin-bottom: 12px;
  text-transform: uppercase;
}
.shot {
  font-weight: bold;
  margin-top: 18px;
  margin-bottom: 10px;
  text-transform: uppercase;
}
.page-break {
  page-break-after: always;
  border-top: 1px dashed #ccc;
  margin: 40px 0;
}
.export-navigation { font-family: sans-serif; margin: 1em 0 2em; page-break-after: always; }
.export-navigation h2 { font-size: 14pt; }
.export-navigation li { margin: .3em 0; }
@media print {
  body { background: transparent; padding: 0; }
  .page { box-shadow: none; padding: 0; max-width: 100%; min-height: auto; }
}
"#,
    );
    out.push_str("</style>\n</head>\n<body>\n<div class=\"page\">\n");

    // Title Page
    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        out.push_str("<div class=\"title-page\">\n");
        out.push_str(&format!(
            "  <h1>{}</h1>\n",
            xml_escape(&doc.title_page.title)
        ));
        if !doc.title_page.author.trim().is_empty() {
            out.push_str("  <div class=\"byline\">written by</div>\n");
            out.push_str(&format!(
                "  <div class=\"author\">{}</div>\n",
                xml_escape(&doc.title_page.author)
            ));
        }
        if !doc.title_page.credit.trim().is_empty() {
            out.push_str(&format!(
                "  <div class=\"credit\">{}</div>\n",
                xml_escape(&doc.title_page.credit)
            ));
        }
        if !doc.title_page.source.trim().is_empty() {
            out.push_str(&format!(
                "  <div class=\"source\">{}</div>\n",
                xml_escape(&doc.title_page.source).replace('\n', "<br>\n")
            ));
        }
        if !doc.title_page.draft_date.trim().is_empty() {
            out.push_str(&format!(
                "  <div class=\"draft-date\">{}</div>\n",
                xml_escape(&doc.title_page.draft_date)
            ));
        }
        if !doc.title_page.contact.trim().is_empty() {
            out.push_str(&format!(
                "  <div class=\"contact\">{}</div>\n",
                xml_escape(&doc.title_page.contact).replace('\n', "<br>")
            ));
        }
        out.push_str("</div>\n<div class=\"page-break\"></div>\n");
    }

    if include_navigation_links {
        write_screenplay_navigation(&mut out, doc);
    }

    for p in &doc.paragraphs {
        let formatted = crate::export_style_runs(doc, p, p.style)
            .into_iter()
            .map(|(text, style)| html_styled_text(&text, style, false, p.kind.uppercase()))
            .collect::<String>()
            .replace('\n', "<br>\n");

        // CSS classes control appearance. The `data-element` attribute also carries the
        // screenplay role so re-import can recognize it without reconstructing the layout.
        match p.kind {
            Element::SceneHeading => {
                let anchor = if include_navigation_links {
                    format!(" id=\"scene-{}\"", p.id)
                } else {
                    String::new()
                };
                let scene_num = p
                    .scene_number
                    .as_ref()
                    .map(|n| format!("<span class=\"scene-num\">{}</span> ", xml_escape(n)))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "<p class=\"scene-heading\"{anchor} data-element=\"Scene Heading\">{scene_num}{formatted}</p>\n"
                ));
            }
            Element::Action | Element::General => {
                let (class, label) = if p.kind == Element::General {
                    ("general", "General")
                } else {
                    ("action", "Action")
                };
                out.push_str(&format!(
                    "<p class=\"{class}\" data-element=\"{label}\">{formatted}</p>\n"
                ));
            }
            Element::Character => {
                out.push_str(&format!(
                    "<p class=\"character\" data-element=\"Character\">{formatted}</p>\n"
                ));
            }
            Element::Parenthetical => {
                let trimmed = formatted.trim();
                let wrapped = if p.text.trim().starts_with('(') && p.text.trim().ends_with(')') {
                    trimmed.to_string()
                } else {
                    format!("({trimmed})")
                };
                out.push_str(&format!(
                    "<p class=\"parenthetical\" data-element=\"Parenthetical\">{wrapped}</p>\n"
                ));
            }
            Element::Dialogue => {
                out.push_str(&format!(
                    "<p class=\"dialogue\" data-element=\"Dialogue\">{formatted}</p>\n"
                ));
            }
            Element::Transition => {
                out.push_str(&format!(
                    "<p class=\"transition\" data-element=\"Transition\">{formatted}</p>\n"
                ));
            }
            Element::Shot => {
                out.push_str(&format!(
                    "<p class=\"shot\" data-element=\"Shot\">{formatted}</p>\n"
                ));
            }
            Element::PageBreak => {
                out.push_str("<div class=\"page-break\" data-element=\"Page Break\"></div>\n");
            }
            Element::Centered | Element::Lyrics | Element::Section | Element::Synopsis => {
                let (class, label) = match p.kind {
                    Element::Centered => ("centered", "Centered"),
                    Element::Lyrics => ("lyrics", "Lyrics"),
                    Element::Section => ("section", "Section"),
                    _ => ("synopsis", "Synopsis"),
                };
                out.push_str(&format!(
                    "<p class=\"{class}\" data-element=\"{label}\">{formatted}</p>\n"
                ));
            }
        }
    }

    out.push_str("</div>\n</body>\n</html>\n");
    out
}

fn write_novel(doc: &Document, include_navigation_links: bool) -> String {
    let title = xml_escape(if doc.title_page.title.trim().is_empty() {
        "Novel"
    } else {
        &doc.title_page.title
    });
    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n");
    out.push_str("<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n");
    out.push_str(&format!("<title>{title}</title>\n"));
    out.push_str("<style>\n");
    let (paper_width, paper_height) = doc.paper.size();
    out.push_str(&format!(
        ":root {{ --novel-width: {:.2}in; --novel-height: {:.2}in; }}\n",
        (paper_width / 72.0 - 2.0).max(1.0),
        (paper_height / 72.0 - 2.0).max(1.0)
    ));
    out.push_str(
        r#"
body { margin: 0; padding: 40px 20px; background: #f2efe9; color: #111;
  font-family: Georgia, "Times New Roman", serif; font-size: 12pt; line-height: 1.6; }
.novel { max-width: var(--novel-width); min-height: var(--novel-height); margin: 0 auto; padding: 1in;
  background: white; box-shadow: 0 4px 16px rgba(0,0,0,.12); }
.title-page { display: flex; flex-direction: column; justify-content: center;
  align-items: center; min-height: 9in; text-align: center; page-break-after: always; }
.title-page h1 { font-size: 24pt; margin-bottom: 1.5em; }
.title-page-field { white-space: pre-wrap; margin: .4em 0; }
.title-page-field.align-left { align-self: flex-start; text-align: left; }
.title-page-field.align-center { align-self: center; text-align: center; }
.title-page-field.align-right { align-self: flex-end; text-align: right; }
.title-page-field.align-justify { text-align: justify; }
.chapter-title { text-align: center; margin: 2em 0; }
.part-heading { text-align: center; margin: 2em 0; }
.chapter-subtitle { text-align: center; margin: 1em 0 2em; }
.first-paragraph, .flush-paragraph { text-indent: 0; margin: 0 0 .8em; }
.body-text { text-indent: .5in; margin: 0 0 .8em; }
.poetry { margin: 1em 0 1em 1.25in; white-space: pre-wrap; }
.block-quote, .epigraph { margin: 1em 1in; }
.attribution { text-align: right; margin: 0 1in 1em; }
.scene-break { text-align: center; margin: 2em 0; }
.page-break { break-before: page; page-break-before: always; }
.export-navigation { font-family: sans-serif; margin: 1em 0 2em; page-break-after: always; }
.export-navigation h2 { font-size: 14pt; }
.export-navigation li { margin: .3em 0; }
@media print { body { background: white; padding: 0; } .novel { box-shadow: none; padding: 0; } }
"#,
    );
    out.push_str("</style>\n</head>\n<body>\n");

    if doc.include_title_page && has_title_page(doc) {
        out.push_str("<section class=\"title-page\">\n");
        if !doc.title_page.title.trim().is_empty() {
            let format = doc.title_page.format(TitleField::Title);
            out.push_str(&format!(
                "<h1>{}</h1>\n",
                html_styled_text(
                    &doc.title_page.title,
                    format.style,
                    format.strikethrough,
                    format.uppercase
                )
            ));
        }
        for field in [
            TitleField::Credit,
            TitleField::Author,
            TitleField::Source,
            TitleField::DraftDate,
            TitleField::Contact,
        ] {
            let value = doc.title_page.text(field);
            if value.trim().is_empty() {
                continue;
            }
            let format = doc.title_page.format(field);
            out.push_str(&format!(
                "<div class=\"title-page-field {}\">{}</div>\n",
                alignment_class(format.alignment),
                html_styled_text(value, format.style, format.strikethrough, format.uppercase)
                    .replace('\n', "<br>\n")
            ));
        }
        out.push_str("</section>\n");
    }

    if include_navigation_links {
        write_novel_navigation(&mut out, doc);
    }

    out.push_str("<main class=\"novel\">\n");
    let (paper_width, _) = doc.paper.size();
    let paper_width_inches = paper_width / 72.0;
    let mut first_printed_paragraph = true;
    let mut chapter_anchor = 0usize;
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            out.push_str("<div class=\"page-break\" data-element=\"Page Break\"></div>\n");
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        let name = doc.element_name(paragraph);
        let format = doc.element_format_ref(paragraph);
        let content = crate::export_style_runs(doc, paragraph, doc.paragraph_style(paragraph))
            .into_iter()
            .map(|(text, style)| html_styled_text(&text, style, false, format.uppercase))
            .collect::<String>()
            .replace('\n', "<br>\n");
        let left_margin = (format.left - 1.0).max(0.0);
        let right_margin = (paper_width_inches - format.right - 1.0).max(0.0);
        let mut inline_style = format!(
            "font-size:{:.1}pt;line-height:{:.2};margin-top:{:.2}in;margin-left:{left_margin:.2}in;margin-right:{right_margin:.2}in;text-align:{};",
            format.font_size,
            format.spacing.max(0.5),
            format.space_before,
            alignment_css(format.alignment)
        );
        if format.first_line_indent.abs() > f32::EPSILON {
            inline_style.push_str(&format!("text-indent:{:.2}in;", format.first_line_indent));
        }
        if format.start_new_page && !first_printed_paragraph {
            inline_style.push_str("page-break-before:always;break-before:page;");
        }
        first_printed_paragraph = false;
        let class = novel_class(name);
        let anchor = if matches!(name, "Chapter Title" | "Part Heading") {
            chapter_anchor += 1;
            format!(" id=\"chapter-{chapter_anchor}\"")
        } else {
            String::new()
        };
        match name {
            "Chapter Title" | "Part Heading" => {
                out.push_str(&format!(
                    "<h1 class=\"{class}\"{anchor} data-element=\"{}\" style=\"{}\">{content}</h1>\n",
                    xml_escape(name),
                    inline_style
                ));
            }
            "Chapter Subtitle" => out.push_str(&format!(
                "<h2 class=\"{class}\" data-element=\"{}\" style=\"{}\">{content}</h2>\n",
                xml_escape(name),
                inline_style
            )),
            "Block Quote" | "Epigraph" => out.push_str(&format!(
                "<blockquote class=\"{class}\" data-element=\"{}\" style=\"{}\">{content}</blockquote>\n",
                xml_escape(name),
                inline_style
            )),
            _ => out.push_str(&format!(
                "<p class=\"{class}\" data-element=\"{}\" style=\"{}\">{content}</p>\n",
                xml_escape(name),
                inline_style
            )),
        }
    }
    out.push_str("</main>\n</body>\n</html>\n");
    out
}

fn write_screenplay_navigation(out: &mut String, doc: &Document) {
    let scenes: Vec<_> = doc
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == Element::SceneHeading)
        .collect();
    if scenes.is_empty() {
        return;
    }
    out.push_str(
        "<nav class=\"export-navigation\" aria-label=\"Scene navigation\"><h2>Scenes</h2><ol>\n",
    );
    for paragraph in scenes {
        out.push_str(&format!(
            "<li><a href=\"#scene-{}\">{}</a></li>\n",
            paragraph.id,
            xml_escape(&paragraph.text)
        ));
    }
    out.push_str("</ol></nav>\n");
}

fn write_novel_navigation(out: &mut String, doc: &Document) {
    let chapters: Vec<_> = doc
        .paragraphs
        .iter()
        .filter(|paragraph| {
            matches!(
                doc.element_name(paragraph),
                "Chapter Title" | "Part Heading"
            )
        })
        .collect();
    if chapters.is_empty() {
        return;
    }
    out.push_str("<nav class=\"export-navigation\" aria-label=\"Chapter navigation\"><h2>Contents</h2><ol>\n");
    for (index, paragraph) in chapters.iter().enumerate() {
        out.push_str(&format!(
            "<li><a href=\"#chapter-{}\">{}</a></li>\n",
            index + 1,
            xml_escape(&doc.paragraph_text(paragraph))
        ));
    }
    out.push_str("</ol></nav>\n");
}

fn has_title_page(doc: &Document) -> bool {
    TitleField::ALL
        .iter()
        .any(|field| !doc.title_page.text(*field).trim().is_empty())
}

fn alignment_class(alignment: TitleAlignment) -> &'static str {
    match alignment {
        TitleAlignment::Left => "align-left",
        TitleAlignment::Center => "align-center",
        TitleAlignment::Right => "align-right",
        TitleAlignment::Justify => "align-justify",
    }
}

fn alignment_css(alignment: TitleAlignment) -> &'static str {
    match alignment {
        TitleAlignment::Left => "left",
        TitleAlignment::Center => "center",
        TitleAlignment::Right => "right",
        TitleAlignment::Justify => "justify",
    }
}

fn novel_class(name: &str) -> String {
    match name {
        "Chapter Title" => "chapter-title".into(),
        "Part Heading" => "part-heading".into(),
        "Chapter Subtitle" => "chapter-subtitle".into(),
        "First Paragraph" => "first-paragraph".into(),
        "Body Text" => "body-text".into(),
        "Poetry / Verse" => "poetry".into(),
        "Block Quote" => "block-quote".into(),
        "Scene Break" => "scene-break".into(),
        "Attribution" => "attribution".into(),
        _ => {
            let mut class = String::new();
            for ch in name.chars() {
                if ch.is_ascii_alphanumeric() {
                    class.push(ch.to_ascii_lowercase());
                } else if !class.ends_with('-') {
                    class.push('-');
                }
            }
            class.trim_matches('-').to_owned()
        }
    }
}

pub(crate) fn html_styled_text(
    text: &str,
    style: TextStyle,
    strikethrough: bool,
    uppercase: bool,
) -> String {
    let text = if uppercase {
        text.to_uppercase()
    } else {
        text.to_owned()
    };
    let mut formatted = xml_escape(&text);
    if style.underline {
        formatted = format!("<u>{formatted}</u>");
    }
    if style.strikethrough || strikethrough {
        formatted = format!("<s>{formatted}</s>");
    }
    if style.italic {
        formatted = format!("<em>{formatted}</em>");
    }
    if style.bold {
        formatted = format!("<strong>{formatted}</strong>");
    }
    formatted
}
