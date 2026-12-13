use super::{
    CssRule, TextAlign, clean_date_line, clean_html_title, decode_html_entities, director_credit,
    html_tag_at, is_credit_line, is_date_line, is_scene_heading, is_title_page_artifact,
    is_transition, matching_tag_end, resolve_tag_css, section_heading,
};
use scrupulous_studio_doc::{Document, TitlePage};
use std::collections::BTreeMap;

pub(super) struct Cover {
    pub(super) end: usize,
    pub(super) part: Option<String>,
    title: String,
    credits: Vec<(String, String)>,
    dates: Vec<String>,
}

/// Archive copies can concatenate multiple tables from the same screenplay, each with its own
/// cover cell. Recover metadata once, then keep the part headings in their original positions.
pub(super) fn read_table_title_pages(
    html: &str,
    doc: &mut Document,
    stylesheet: &BTreeMap<String, CssRule>,
) -> BTreeMap<usize, Cover> {
    let mut covers = BTreeMap::<usize, Cover>::new();
    let lower = html.to_ascii_lowercase();
    for (start, _) in lower.match_indices("<table") {
        let Some((tag, next)) = html_tag_at(html, start) else {
            continue;
        };
        if !tag
            .split_whitespace()
            .next()
            .is_some_and(|tag| tag.eq_ignore_ascii_case("table"))
        {
            continue;
        }
        if covers.is_empty() && lower[..start].contains("</table") {
            // Only the initial table may supply a new title. The later tables need a
            // verified multipart cover to distinguish them from screenplay content.
            break;
        }
        let Some(cell) = first_table_cell(html, next) else {
            continue;
        };
        let Some(cover) = read_cover(html, cell, stylesheet) else {
            continue;
        };
        if let Some((_, first)) = covers.first_key_value() {
            if cover.part.is_none() || !first.title.eq_ignore_ascii_case(&cover.title) {
                continue;
            }
        } else {
            doc.title_page.title.clone_from(&cover.title);
        }
        cover.merge_metadata(&mut doc.title_page, covers.is_empty());
        doc.include_title_page = true;
        let multipart = cover.part.is_some();
        covers.insert(cell, cover);
        if !multipart {
            break;
        }
    }
    covers
}

/// A highlighted cell containing a single centered, bold label is a section marker in
/// archive tables. Cells containing dialogue, prose, or nested tables go through normal import.
pub(super) fn section_cell_end(
    html: &str,
    content_start: usize,
    cell_css: &CssRule,
    stylesheet: &BTreeMap<String, CssRule>,
) -> Option<usize> {
    let limit = html.floor_char_boundary(html.len().min(content_start + 2048));
    let end = matching_tag_end(&html[..limit], content_start, "td")?;
    let mut cursor = content_start;
    let mut centered = cell_css.align == Some(TextAlign::Center);
    let mut bold = cell_css.bold == Some(true);
    let mut blocks = 0;
    let mut label = String::new();
    while cursor < end {
        let open = html[cursor..end].find('<')? + cursor;
        label.push_str(&html[cursor..open]);
        let (tag, next) = html_tag_at(html, open)?;
        cursor = next;
        let lower = tag.to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name = lower
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()?;
        match name {
            "td" if closing => break,
            "p" | "center" => {
                if !closing {
                    blocks += 1;
                    if blocks > 1 {
                        return None;
                    }
                    let css = resolve_tag_css(&lower, name, stylesheet);
                    centered |= name == "center" || css.align == Some(TextAlign::Center);
                    bold |= css.bold == Some(true);
                }
            }
            "b" | "strong" => bold |= !closing,
            "span" | "font" | "u" | "i" | "em" | "o:p" | "!--" | "![endif]" => {}
            _ => return None,
        }
    }
    let label = decode_html_entities(&label);
    let label = label.trim();
    (centered
        && bold
        && !label.is_empty()
        && label.chars().count() <= 80
        && label.split_whitespace().count() <= 12
        && !is_scene_heading(label)
        && !is_transition(label))
    .then_some(end)
}

fn first_table_cell(html: &str, mut cursor: usize) -> Option<usize> {
    loop {
        let gap = html[cursor..].find('<')?;
        if !html[cursor..cursor + gap].trim().is_empty() {
            return None;
        }
        cursor += gap;
        let (tag, next) = html_tag_at(html, cursor)?;
        let lower = tag.to_ascii_lowercase();
        match lower.split_whitespace().next()? {
            "td" => return Some(cursor),
            "tbody" | "thead" | "tr" | "!--" => cursor = next,
            _ => return None,
        }
    }
}

fn read_cover(html: &str, start: usize, stylesheet: &BTreeMap<String, CssRule>) -> Option<Cover> {
    let (tag, content_start) = html_tag_at(html, start)?;
    let cell_centered = resolve_tag_css(&tag.to_ascii_lowercase(), "td", stylesheet).align
        == Some(TextAlign::Center);
    let limit = html.floor_char_boundary(html.len().min(content_start + 8192));
    let mut end = matching_tag_end(&html[..limit], content_start, "td")?;
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut after_break = false;
    let mut cursor = content_start;
    while cursor < end {
        let open = html[cursor..end].find('<')? + cursor;
        line.push_str(&html[cursor..open]);
        let (tag, next) = html_tag_at(html, open)?;
        cursor = next;
        let lower = tag.to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name = lower
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()?;
        if matches!(name, "br" | "p" | "div" | "td" | "h1" | "h2") {
            let decoded = decode_html_entities(&std::mem::take(&mut line));
            let plain = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
            if !plain.is_empty() {
                lines.push((plain, after_break));
            }
            after_break = name == "br";
        }
        // Word exports center each cover paragraph instead of centering the cell. Leave
        // any uncentered production notes for the body reader.
        if !closing
            && (name == "blockquote"
                || (!cell_centered
                    && matches!(name, "p" | "div" | "h1" | "h2")
                    && resolve_tag_css(&lower, name, stylesheet).align != Some(TextAlign::Center)))
        {
            end = open;
            break;
        }
    }

    let mut title = None;
    let mut part = None;
    let mut credits: Vec<(String, String)> = Vec::new();
    let mut dates = Vec::new();
    let mut in_credit = false;
    for (line, continues_line) in lines {
        if is_title_page_artifact(&line) || line.eq_ignore_ascii_case("(Date)") {
            in_credit = false;
        } else if is_part_label(&line) {
            if part.replace(line).is_some() {
                return None;
            }
            in_credit = false;
        } else if is_date_line(&line) {
            dates.push(clean_date_line(&line));
            in_credit = false;
        } else if let Some((label, name)) = is_credit_line(&line).or_else(|| director_credit(&line))
        {
            credits.push((label, name.unwrap_or_default()));
            in_credit = true;
        } else if line.chars().count() > 140 || is_scene_heading(&line) || is_transition(&line) {
            return None;
        } else if in_credit && !section_heading(&line) {
            let (_, author) = credits.last_mut()?;
            if !author.is_empty() && !continues_line {
                return None;
            }
            if !author.is_empty() {
                author.push(' ');
            }
            author.push_str(&line);
        } else if title.is_none() {
            title = Some(clean_html_title(&line));
        } else {
            return None;
        }
    }

    let title = title.filter(|title| !title.is_empty())?;
    if !credits
        .iter()
        .any(|(label, name)| label != "Directed by" && !name.is_empty())
    {
        return None;
    }
    Some(Cover {
        end,
        part,
        title,
        credits,
        dates,
    })
}

fn is_part_label(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let part = lower
        .strip_prefix("part ")
        .or_else(|| lower.strip_prefix("pilot - part "));
    matches!(
        part,
        Some("one" | "two" | "three" | "four" | "1" | "2" | "3" | "4" | "i" | "ii" | "iii" | "iv")
    )
}

impl Cover {
    fn merge_metadata(&self, page: &mut TitlePage, first: bool) {
        let primary = self
            .credits
            .iter()
            .enumerate()
            .filter(|(_, (label, name))| label != "Directed by" && !name.is_empty())
            .max_by_key(|(index, (label, _))| {
                (
                    !matches!(label.as_str(), "Story by" | "Created by"),
                    std::cmp::Reverse(*index),
                )
            });
        if let Some((_, (label, name))) = primary
            && (first || page.author.is_empty())
        {
            page.credit.clone_from(label);
            page.author.clone_from(name);
        }
        for (label, name) in &self.credits {
            if !name.is_empty() && (label != &page.credit || name != &page.author) {
                append_unique_line(&mut page.source, &format!("{label} {name}"));
            }
        }
        if first && !self.dates.is_empty() {
            page.draft_date.clear();
        }
        for date in &self.dates {
            append_unique_line(&mut page.draft_date, date);
        }
    }
}

fn append_unique_line(field: &mut String, line: &str) {
    if field
        .lines()
        .any(|existing| existing.eq_ignore_ascii_case(line))
    {
        return;
    }
    if !field.is_empty() {
        field.push('\n');
    }
    field.push_str(line);
}
