use super::entities::decode_entities_raw;
use super::{mac_roman, windows_1252};
use crate::{
    Result,
    import_text::{ImportedText, set_styles},
};
use scrupulous_studio_doc::{Document, Element, Paragraph, TextStyle};
use std::collections::{BTreeMap, BTreeSet};

mod archive;

// Expand after entity decoding but before computing inline style offsets.
fn decode_screenplay_text(input: &str) -> String {
    let text = decode_entities_raw(input);
    if text.contains('…') {
        text.replace('…', "...")
    } else {
        text
    }
}

fn decode_html_entities(input: &str) -> String {
    decode_screenplay_text(input).replace('\u{00a0}', " ")
}

pub fn read(html: &str) -> Result<Document> {
    let mut doc = read_screenplay(html)?;
    if let Some(fade) = doc.paragraphs.iter_mut().find(|p| {
        matches!(p.kind, Element::Transition | Element::Shot)
            && p.text.trim().eq_ignore_ascii_case("FADE IN:")
    }) {
        fade.kind = Element::Shot;
    }
    Ok(doc)
}

fn read_screenplay(html: &str) -> Result<Document> {
    let unwrapped = unwrap_mhtml(html);
    let html = unwrapped.as_deref().unwrap_or(html);

    let mut doc = Document::default();
    doc.title_page.title.clear();
    let has_title = extract_title_page(html, &mut doc);
    extract_meta_title_info(html, &mut doc);

    let pre_blocks = extract_pre_blocks(html);
    // Older transcript exports use spacing inside <pre> as their only layout signal. When
    // semantic tags exist, use the tagged reader so a preformatted block cannot take over.
    if !pre_blocks.is_empty() && !has_semantic_screenplay_tags(html) {
        let mut pre_doc =
            read_preformatted_html(&pre_blocks, &parse_stylesheet(html), doc.clone(), has_title)?;
        apply_fallback_title(html, &mut pre_doc);
        improve_html_screenplay_title(html, &mut pre_doc);
        if pre_doc.paragraphs.len() > 1
            || pre_doc
                .paragraphs
                .first()
                .is_some_and(|p| !p.text.trim().is_empty())
        {
            crate::text::classify_imported_screenplay(&mut pre_doc);
            pre_doc.validate()?;
            return Ok(pre_doc);
        }
    }

    if doc.title_page.title.trim().is_empty()
        && let Some(title) = html_tag_text(html, "title")
            .map(|title| clean_html_title(&title))
            .filter(|title| !title.is_empty() && !is_title_page_artifact(title))
    {
        doc.title_page.title = title;
        doc.include_title_page = true;
    }
    let mut document = read_tagged_html(html, doc, has_title)?;
    apply_fallback_title(html, &mut document);
    improve_html_screenplay_title(html, &mut document);
    Ok(document)
}

pub(crate) fn clipboard_fragment_range(html: &str) -> std::ops::Range<usize> {
    let lower = html.to_ascii_lowercase();
    if let (Some(start), Some(end)) = (
        lower.find("<!--startfragment-->"),
        lower.find("<!--endfragment-->"),
    ) {
        let start = start + "<!--startfragment-->".len();
        if start <= end {
            return start..end;
        }
    }
    let offset = |key: &str| {
        lower
            .lines()
            .find_map(|line| line.strip_prefix(key)?.trim().parse::<usize>().ok())
    };
    for (start_key, end_key) in [
        ("startfragment:", "endfragment:"),
        ("starthtml:", "endhtml:"),
    ] {
        if let (Some(start), Some(end)) = (offset(start_key), offset(end_key))
            && start <= end
            && end <= html.len()
            && html.is_char_boundary(start)
            && html.is_char_boundary(end)
        {
            return start..end;
        }
    }
    0..html.len()
}

pub(crate) fn read_clipboard(html: &str) -> Option<String> {
    let stylesheet = parse_stylesheet(html);
    let fragment = clipboard_fragment_range(html);
    let mut output = crate::clipboard::StyledText::default();
    let mut stack: Vec<(String, TextStyle, bool)> = Vec::new();
    let mut lists: Vec<(String, usize)> = Vec::new();
    let mut style = TextStyle::default();
    let mut hidden = false;
    let mut cursor = 0;
    while cursor < html.len() {
        if !html[cursor..].starts_with('<') {
            let end = html[cursor..]
                .find('<')
                .map_or(html.len(), |end| cursor + end);
            let included = cursor.max(fragment.start)..end.min(fragment.end);
            if !hidden && included.start < included.end {
                let text = decode_entities_raw(&html[included]);
                if stack.iter().any(|(tag, _, _)| tag == "pre") {
                    output.push(&text, style);
                } else {
                    output.push(&text.replace(['\r', '\n', '\t'], " "), style);
                }
            }
            cursor = end;
            continue;
        }
        if html[cursor..].starts_with("<!--") {
            cursor += 4 + html[cursor + 4..].find("-->")? + 3;
            continue;
        }
        let start = cursor + 1;
        let mut quoted = None;
        let mut end = start;
        for (offset, ch) in html[start..].char_indices() {
            if Some(ch) == quoted {
                quoted = None;
            } else if quoted.is_none() && matches!(ch, '\'' | '"') {
                quoted = Some(ch);
            } else if quoted.is_none() && ch == '>' {
                end = start + offset;
                break;
            }
        }
        if end == start {
            return None;
        }
        let tag = html[start..end].trim();
        cursor = end + 1;
        let included = fragment.contains(&(start - 1));
        if included
            && let Some(encoded) =
                html_attribute_values(tag, &["data-scriptcraft-fountain"]).first()
            && let Some(source) = crate::clipboard::decode_fragment(encoded)
        {
            return Some(source);
        }
        let lower = tag.to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name = lower
            .trim_start_matches('/')
            .split_whitespace()
            .next()?
            .trim_end_matches('/');
        let block = matches!(
            name,
            "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote"
        );
        if block && !hidden && included {
            output.paragraph_break();
        }
        if closing {
            if matches!(name, "ol" | "ul")
                && let Some(index) = lists.iter().rposition(|(tag, _)| tag == name)
            {
                lists.truncate(index);
            }
            if let Some(index) = stack.iter().rposition(|(tag, _, _)| tag == name) {
                (_, style, hidden) = stack[index].clone();
                stack.truncate(index);
            }
            continue;
        }
        let css = resolve_tag_css(&lower, name, &stylesheet);
        if matches!(name, "ol" | "ul") {
            let first = html_attribute_values(&lower, &["start"])
                .first()
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(1);
            lists.push((name.to_owned(), first));
        }
        if name == "li" {
            let value = html_attribute_values(&lower, &["value"])
                .first()
                .and_then(|value| value.parse::<usize>().ok());
            let nested = lists.len() > 1;
            let marker = if let Some((tag, next)) = lists.last_mut()
                && tag == "ol"
            {
                let index = value.unwrap_or(*next);
                *next = index.saturating_add(1);
                format!("{index}. ")
            } else {
                if nested { "◦ " } else { "• " }.to_owned()
            };
            if included && !hidden && !css.display_none {
                output.push(&marker, TextStyle::default());
            }
        }
        if matches!(name, "td" | "th") && included && !hidden {
            output.push("\t", TextStyle::default());
        }
        if name == "br" && !hidden && included {
            output.push("\n", style);
        }
        if tag.starts_with('!')
            || matches!(
                name,
                "br" | "hr" | "img" | "meta" | "link" | "input" | "wbr"
            )
            || tag.ends_with('/')
        {
            continue;
        }
        if stack.len() > 256 {
            return None;
        }
        stack.push((name.to_owned(), style, hidden));
        hidden |= css.display_none || matches!(name, "head" | "script" | "style" | "noscript");
        style.bold |= matches!(name, "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
        style = css.text_style(style, name);
    }
    output.fountain()
}

/// Decode common screenplay HTML encodings. Older exports frequently use
/// Windows-1252 or MacRoman, while current exports are UTF-8 or UTF-16.
pub fn read_bytes(bytes: &[u8]) -> Result<Document> {
    let decoded = if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        String::from_utf8(rest.to_vec())
            .map_err(|e| crate::Error::Invalid(format!("HTML document is not valid UTF-8: {e}")))?
    } else if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        decode_utf16(rest, true)?
    } else if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        decode_utf16(rest, false)?
    } else if bytes.len() >= 4
        && bytes.len().is_multiple_of(2)
        && bytes[1] == 0
        && bytes[3] == 0
        && bytes[0] != 0
    {
        decode_utf16(bytes, true)?
    } else if bytes.len() >= 4
        && bytes.len().is_multiple_of(2)
        && bytes[0] == 0
        && bytes[2] == 0
        && bytes[1] != 0
    {
        decode_utf16(bytes, false)?
    } else if let Ok(text) = std::str::from_utf8(bytes) {
        text.to_owned()
    } else if is_macroman_declared(bytes) {
        bytes.iter().map(|byte| mac_roman(*byte)).collect()
    } else {
        bytes.iter().map(|byte| windows_1252(*byte)).collect()
    };
    read(&decoded)
}

fn is_macroman_declared(bytes: &[u8]) -> bool {
    let prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
    prefix.contains("charset=macintosh")
        || prefix.contains("charset=\"macintosh\"")
        || prefix.contains("x-mac-roman")
        || prefix.contains("macroman")
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Result<String> {
    if !bytes.len().is_multiple_of(2) {
        return Err(crate::Error::Invalid(
            "HTML UTF-16 has an incomplete code unit".into(),
        ));
    }
    let words = bytes.as_chunks::<2>().0.iter().map(|&unit| {
        if little_endian {
            u16::from_le_bytes(unit)
        } else {
            u16::from_be_bytes(unit)
        }
    });
    Ok(char::decode_utf16(words)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect())
}

fn unwrap_mhtml(input: &str) -> Option<String> {
    // This handles archives with a literal HTML start tag and recognizes quoted-printable.
    // Selecting the HTML MIME part by its headers would support base64 and keep unrelated
    // attachments from influencing the chosen transfer encoding.
    let lower = input.to_ascii_lowercase();
    if !lower.contains("content-transfer-encoding:") && !lower.contains("mime-version:") {
        return None;
    }
    let html_start = lower
        .find("<!doctype html")
        .or_else(|| lower.find("<html"))?;
    let header_part = &lower[..html_start];
    if header_part.contains("quoted-printable") {
        Some(decode_quoted_printable(&input[html_start..]))
    } else {
        Some(input[html_start..].to_owned())
    }
}

fn decode_quoted_printable(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            if i + 2 < bytes.len() && bytes[i + 1] == b'\r' && bytes[i + 2] == b'\n' {
                i += 3;
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < bytes.len()
                && let (Some(hi), Some(lo)) = (
                    (bytes[i + 1] as char).to_digit(16),
                    (bytes[i + 2] as char).to_digit(16),
                )
            {
                decoded.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(decoded)
        .unwrap_or_else(|e| e.into_bytes().into_iter().map(windows_1252).collect())
}

fn apply_fallback_title(html: &str, doc: &mut Document) {
    if doc.title_page.title.is_empty()
        && let Some(raw_title) = html_tag_text(html, "title")
    {
        let cleaned = clean_html_title(&raw_title);
        if !cleaned.is_empty() {
            doc.title_page.title = cleaned;
            doc.include_title_page = true;
        }
    }
    if doc.title_page.title.is_empty() {
        doc.title_page.title = "Untitled Screenplay".to_owned();
    }
}

fn clean_html_title(raw: &str) -> String {
    let mut title = raw.trim().to_owned();
    // Strip common site suffixes like " - IMSDb" or " | SimplyScripts"
    for suffix in [
        " - IMSDb",
        " | IMSDb",
        " - Daily Script",
        " - SimplyScripts",
    ] {
        if let Some(start) = title.len().checked_sub(suffix.len())
            && let Some((prefix, tail)) = title.split_at_checked(start)
            && tail.eq_ignore_ascii_case(suffix)
        {
            title = prefix.trim().to_owned();
            break;
        }
    }

    // Archive page titles often include the series, episode number, or production draft label.
    // Prefer the quoted episode name when the title follows the common `Episode 1x01 - "Name"`
    // pattern, then remove trailing labels such as `Script - Writer's Draft`.
    let lower = title.to_ascii_lowercase();
    if let Some(episode) = lower.find("episode ")
        && let Some(open_rel) = title[episode..].find(['\"', '\u{201c}', '\u{2018}'])
    {
        let open = episode + open_rel;
        let quote = title[open..].chars().next().unwrap_or('"');
        let close_quote = match quote {
            '\u{201c}' => '\u{201d}',
            '\u{2018}' => '\u{2019}',
            other => other,
        };
        if let Some(close_rel) = title[open + quote.len_utf8()..].find(close_quote) {
            title = title[open + quote.len_utf8()..open + quote.len_utf8() + close_rel]
                .trim()
                .to_owned();
        }
    }

    for _ in 0..3 {
        let lower = title.to_ascii_lowercase();
        let Some(suffix) = [
            " - writer's draft",
            " - writers draft",
            " - first draft",
            " - revised draft",
            " - shooting script",
            " - complete script",
            " - script",
            " writer's draft",
            " writers draft",
            " first draft",
            " revised draft",
            " shooting script",
            " complete script",
            " script",
        ]
        .into_iter()
        .find(|suffix| lower.ends_with(suffix)) else {
            break;
        };
        title.truncate(title.len() - suffix.len());
        title = title.trim().to_owned();
    }

    title
        .trim_matches(['\"', '\'', '\u{201c}', '\u{201d}', '\u{2018}', '\u{2019}'])
        .trim()
        .to_owned()
}

fn is_title_page_artifact(title: &str) -> bool {
    let lower = title.trim().to_ascii_lowercase();
    is_generic_html_title(title)
        || lower.contains("formerly")
        || lower.starts_with("episode ")
        || (lower.len() <= 40
            && (lower.starts_with("writer")
                || lower.starts_with("first draft")
                || lower.starts_with("revised draft"))
            && lower.contains("draft"))
        || matches!(
            lower.as_str(),
            "draft"
                | "writer's draft"
                | "writers draft"
                | "first draft"
                | "revised draft"
                | "shooting script"
                | "complete script"
        )
}

fn improve_html_screenplay_title(html: &str, doc: &mut Document) {
    let Some(title_tag) = html_tag_text(html, "title") else {
        return;
    };
    let candidate = clean_html_title(&title_tag);
    if candidate.is_empty() || is_title_page_artifact(&candidate) {
        return;
    }
    if is_title_page_artifact(&doc.title_page.title) {
        doc.title_page.title = candidate;
        doc.include_title_page = true;
    } else {
        let cleaned = clean_html_title(&doc.title_page.title);
        if !cleaned.is_empty() {
            doc.title_page.title = cleaned;
        }
    }
}

fn extract_meta_title_info(html: &str, doc: &mut Document) {
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find("<meta") {
        let start = cursor + rel;
        let Some(close) = lower[start..].find('>') else {
            break;
        };
        let end = start + close;
        let raw_tag = &html[start + 1..end];
        let lower_tag = &lower[start + 1..end];
        cursor = end + 1;
        let names = html_attribute_values(lower_tag, &["name", "property"]);
        let contents = html_attribute_values(raw_tag, &["content", "CONTENT", "Content"]);
        let content_val = if let Some(first) = contents.first() {
            decode_html_entities(first).trim().to_owned()
        } else if let Some(lower_content) = html_attribute_values(lower_tag, &["content"]).first() {
            let offset = lower_content.as_ptr() as usize - lower_tag.as_ptr() as usize;
            decode_html_entities(&raw_tag[offset..offset + lower_content.len()])
                .trim()
                .to_owned()
        } else {
            String::new()
        };
        if content_val.is_empty() {
            continue;
        }
        for name in names {
            match name.trim().to_ascii_lowercase().as_str() {
                "author" | "dc.creator" | "dcterms.creator" if doc.title_page.author.is_empty() => {
                    doc.title_page.author = content_val.clone();
                    if doc.title_page.credit.is_empty() {
                        doc.title_page.credit = "Written by".into();
                    }
                    doc.include_title_page = true;
                }
                "date" | "dc.date" | "dcterms.date" if doc.title_page.draft_date.is_empty() => {
                    doc.title_page.draft_date = content_val.clone();
                    doc.include_title_page = true;
                }
                _ => {}
            }
        }
    }
}

fn has_semantic_screenplay_tags(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("data-element=")
        || lower.contains("divtype0")
        || lower.contains("divtype3")
        || lower.contains("class=\"scene-heading\"")
        || lower.contains("class=\"sceneheading\"")
        || lower.contains("class='scene-heading'")
        || lower.contains("class='sceneheading'")
}

fn extract_pre_blocks(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut blocks = Vec::new();
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find("<pre") {
        let start = cursor + rel;
        let after_name = start + 4;
        if after_name < lower.len()
            && !matches!(
                lower.as_bytes()[after_name],
                b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/'
            )
        {
            cursor = after_name;
            continue;
        }
        let Some(open_end) = html[start..].find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let rest_lower = &lower[content_start..];
        let end_rel = rest_lower
            .find("</pre>")
            .or_else(|| rest_lower.find("<pre"))
            .unwrap_or(rest_lower.len());
        let block = &html[content_start..content_start + end_rel];
        let stripped = strip_html_tags(block);
        // Ignore tiny navigation footers such as "[Prev | Next]"
        if stripped.len() >= 80 || blocks.is_empty() {
            blocks.push(block.to_owned());
        }
        cursor = content_start + end_rel;
        if lower[cursor..].starts_with("</pre>") {
            cursor += 6;
        }
    }
    blocks
}

#[derive(Default)]
struct PreLine {
    indent: usize,
    content: ImportedText,
    scene_number_column: Option<String>,
    bold: bool,
    page_break: bool,
}

fn parse_pre_lines(pre_blocks: &[String], stylesheet: &BTreeMap<String, CssRule>) -> Vec<PreLine> {
    let mut raw_lines = Vec::new();
    let flush_line = |raw_lines: &mut Vec<PreLine>, current: &mut ImportedText| {
        let indent = current
            .text
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t' | '\u{00a0}'))
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum();
        let scene_number_column = separated_scene_number(&current.text).map(str::to_owned);
        let content = normalize_html_text(std::mem::take(current), false);
        raw_lines.push(PreLine {
            indent,
            bold: !content.styles.is_empty() && content.styles.iter().all(|range| range.style.bold),
            content,
            scene_number_column,
            page_break: false,
        });
    };
    for block in pre_blocks {
        let mut cursor = 0;
        let mut emphasis = EmphasisScopes::default();
        let mut current = ImportedText::default();
        while cursor < block.len() {
            let text_end = block[cursor..]
                .find('<')
                .map_or(block.len(), |end| cursor + end);
            for (index, part) in block[cursor..text_end].split('\n').enumerate() {
                if index > 0 {
                    flush_line(&mut raw_lines, &mut current);
                }
                current.push(
                    &decode_screenplay_text(part.trim_end_matches('\r')),
                    emphasis.style,
                );
            }
            if text_end == block.len() {
                break;
            }

            if block[text_end..].starts_with("<!--")
                && let Some(end) = block[text_end + 4..].find("-->")
            {
                cursor = text_end + 4 + end + 3;
                continue;
            }
            let Some(rel_close) = block[text_end..].find('>') else {
                break;
            };
            let tag_end = text_end + rel_close;
            let tag = block[text_end + 1..tag_end].trim().to_ascii_lowercase();
            cursor = tag_end + 1;
            let closing = tag.starts_with('/');
            let name = tag
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or_default();
            if matches!(name, "p" | "div") || !closing && matches!(name, "br" | "hr") {
                flush_line(&mut raw_lines, &mut current);
            }
            if name == "hr" && !closing {
                raw_lines.push(PreLine {
                    page_break: true,
                    ..PreLine::default()
                });
            }
            let css = resolve_tag_css(&tag, name, stylesheet);
            emphasis.update(&tag, name, &css, matches!(name, "p" | "div"));
        }
        if !current.text.is_empty() {
            flush_line(&mut raw_lines, &mut current);
        }
    }

    let base_indent = raw_lines
        .iter()
        .filter(|l| !l.content.text.is_empty() && parse_scene_heading(&l.content.text).is_some())
        .map(|l| l.indent)
        .min()
        .or_else(|| {
            raw_lines
                .iter()
                .filter(|l| !l.content.text.is_empty())
                .map(|l| l.indent)
                .min()
        })
        .unwrap_or(0);

    for line in &mut raw_lines {
        line.indent = line.indent.saturating_sub(base_indent);
    }
    raw_lines
}

fn read_preformatted_html(
    pre_blocks: &[String],
    stylesheet: &BTreeMap<String, CssRule>,
    mut doc: Document,
    has_title: bool,
) -> Result<Document> {
    doc.paragraphs.clear();
    let lines = parse_pre_lines(pre_blocks, stylesheet);

    // Check if there is a title page preamble before the script starts
    let first_script_idx = lines
        .iter()
        .position(|l| {
            !l.content.text.is_empty()
                && (parse_scene_heading(&l.content.text).is_some()
                    || is_transition(&l.content.text)
                    || section_heading(&l.content.text))
        })
        .unwrap_or(0);

    let mut start_idx = 0;
    if !has_title && first_script_idx > 0 && first_script_idx <= 45 {
        let preamble: Vec<&PreLine> = lines[..first_script_idx]
            .iter()
            .filter(|l| !l.content.text.is_empty() && !l.page_break)
            .collect();
        let has_byline = preamble
            .iter()
            .any(|l| is_credit_line(&l.content.text).is_some());
        if has_byline {
            let mut pending_credit: Option<String> = None;
            for l in &preamble {
                let text = l.content.text.trim();
                if let Some((credit, inline_author)) = is_credit_line(text) {
                    doc.title_page.credit = credit;
                    doc.include_title_page = true;
                    if let Some(author) = inline_author {
                        doc.title_page.author = author;
                        pending_credit = None;
                    } else {
                        pending_credit = Some(doc.title_page.credit.clone());
                    }
                } else if pending_credit.take().is_some() && doc.title_page.author.is_empty() {
                    doc.title_page.author = text.to_owned();
                    doc.include_title_page = true;
                } else if is_date_line(text) && doc.title_page.draft_date.is_empty() {
                    doc.title_page.draft_date = clean_date_line(text);
                    doc.include_title_page = true;
                } else if doc.title_page.title.is_empty() {
                    doc.title_page.title = text.trim_matches('"').to_owned();
                    doc.include_title_page = true;
                } else if doc.title_page.source.is_empty() && l.indent >= 10 {
                    doc.title_page.source = text.to_owned();
                } else if l.indent <= 4 {
                    if !doc.title_page.contact.is_empty() {
                        doc.title_page.contact.push('\n');
                    }
                    doc.title_page.contact.push_str(text);
                }
            }
            start_idx = first_script_idx;
        }
    }

    let mut current_kind = Element::Action;
    let mut current = ImportedText::default();
    let mut current_scene_num: Option<String> = None;
    let mut in_dialogue = false;
    let mut in_parenthetical = false;

    let flush = |doc: &mut Document,
                 kind: Element,
                 current: &mut ImportedText,
                 scene_num: &mut Option<String>|
     -> Result<()> {
        let imported = std::mem::take(current);
        if imported.text.is_empty() {
            *scene_num = None;
            return Ok(());
        }
        let mut p = Paragraph::new(doc.allocate_id()?, kind, imported.text);
        set_styles(&mut p, imported.styles);
        if kind == Element::SceneHeading {
            p.scene_number = scene_num.take();
        } else {
            *scene_num = None;
        }
        doc.paragraphs.push(p);
        Ok(())
    };

    for idx in start_idx..lines.len() {
        let line = &lines[idx];
        if line.page_break || is_page_break_line(&line.content.text) {
            flush(&mut doc, current_kind, &mut current, &mut current_scene_num)?;
            if !doc.paragraphs.is_empty() {
                let id = doc.allocate_id()?;
                doc.paragraphs
                    .push(Paragraph::new(id, Element::PageBreak, ""));
            }
            in_dialogue = false;
            in_parenthetical = false;
            continue;
        }

        if line.content.text.is_empty() {
            flush(&mut doc, current_kind, &mut current, &mut current_scene_num)?;
            current_kind = Element::Action;
            in_dialogue = false;
            in_parenthetical = false;
            continue;
        }

        if is_page_header_or_continued(&line.content.text) {
            continue;
        }

        let content = line.content.text.as_str();
        let indent = line.indent;

        // Multi-line parenthetical continuation
        if in_parenthetical {
            current.push(" ", TextStyle::default());
            current.append(content, &line.content.styles);
            if content.ends_with(')') {
                in_parenthetical = false;
                flush(
                    &mut doc,
                    Element::Parenthetical,
                    &mut current,
                    &mut current_scene_num,
                )?;
                in_dialogue = true;
            }
            continue;
        }

        let next_non_empty = lines[idx + 1..]
            .iter()
            .find(|l| !l.page_break && !is_page_header_or_continued(&l.content.text));

        let mut extracted_scene_num = None;
        let mut final_content = content.to_owned();

        let line_kind = if section_heading(content) {
            Element::Section
        } else if let Some((num, mut heading)) = parse_scene_heading(content) {
            extracted_scene_num = num.or_else(|| {
                take_scene_number_column(&mut heading, line.scene_number_column.as_deref())
            });
            final_content = heading;
            Element::SceneHeading
        } else if is_shot(content) {
            Element::Shot
        } else if is_transition(content) || (indent >= 34 && is_short_all_caps(content)) {
            Element::Transition
        } else if content.starts_with('(') && (indent >= 8 || in_dialogue) {
            if !content.ends_with(')') {
                in_parenthetical = true;
            }
            Element::Parenthetical
        } else if is_character_cue(content)
            && (indent >= 14
                || (line.bold && next_non_empty.is_some_and(|n| !n.content.text.is_empty()))
                || (!in_dialogue
                    && next_non_empty.is_some_and(|n| {
                        !n.content.text.is_empty()
                            && (n.content.text.starts_with('(')
                                || (n.indent >= 5 && n.indent < 18)
                                || (!is_short_all_caps(&n.content.text)
                                    && parse_scene_heading(&n.content.text).is_none()))
                    })))
        {
            Element::Character
        } else if (content.starts_with('~') || content.starts_with('♪') || content.starts_with('♫'))
            && (indent >= 5 || in_dialogue)
        {
            final_content = content
                .trim_start_matches(['~', '♪', '♫'])
                .trim()
                .to_owned();
            Element::Lyrics
        } else if in_dialogue || (5..18).contains(&indent) {
            Element::Dialogue
        } else {
            Element::Action
        };

        in_dialogue = matches!(
            line_kind,
            Element::Character | Element::Parenthetical | Element::Dialogue | Element::Lyrics
        );

        let can_merge = line_kind == current_kind
            && !current.text.is_empty()
            && matches!(line_kind, Element::Action | Element::Dialogue);

        if can_merge {
            current.push(" ", TextStyle::default());
        } else {
            flush(&mut doc, current_kind, &mut current, &mut current_scene_num)?;
            current_kind = line_kind;
            current_scene_num = extracted_scene_num;
        }
        let ranges = content.find(&final_content).map_or_else(Vec::new, |start| {
            line.content
                .style_ranges(start..start + final_content.len())
        });
        current.append(&final_content, &ranges);
    }

    flush(&mut doc, current_kind, &mut current, &mut current_scene_num)?;

    if doc.paragraphs.is_empty() {
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }

    Ok(doc)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, Default)]
struct CssRule {
    left_indent_in: Option<f32>,
    align: Option<TextAlign>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strikethrough: Option<bool>,
    uppercase: bool,
    page_break_before: bool,
    page_break_after: bool,
    display_none: bool,
    background: Option<bool>,
}

impl CssRule {
    fn merge(&mut self, other: &CssRule) {
        if other.left_indent_in.is_some() {
            self.left_indent_in = other.left_indent_in;
        }
        if other.align.is_some() {
            self.align = other.align;
        }
        self.bold = other.bold.or(self.bold);
        self.italic = other.italic.or(self.italic);
        self.underline = other.underline.or(self.underline);
        self.strikethrough = other.strikethrough.or(self.strikethrough);
        self.uppercase |= other.uppercase;
        self.page_break_before |= other.page_break_before;
        self.page_break_after |= other.page_break_after;
        self.display_none |= other.display_none;
        self.background = other.background.or(self.background);
    }

    fn text_style(&self, inherited: TextStyle, tag: &str) -> TextStyle {
        TextStyle {
            bold: self
                .bold
                .unwrap_or(inherited.bold || matches!(tag, "b" | "strong")),
            italic: self
                .italic
                .unwrap_or(inherited.italic || matches!(tag, "i" | "em")),
            underline: self.underline.unwrap_or(inherited.underline || tag == "u"),
            strikethrough: self
                .strikethrough
                .unwrap_or(inherited.strikethrough || matches!(tag, "s" | "del" | "strike")),
            highlight: false,
        }
    }
}

fn parse_stylesheet(html: &str) -> BTreeMap<String, CssRule> {
    let mut rules = BTreeMap::new();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find("<style") {
        let start = cursor + rel;
        let Some(open_end) = lower[start..].find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let end = lower[content_start..]
            .find("</style")
            .map(|i| content_start + i)
            .unwrap_or(lower.len());
        let css = &lower[content_start..end];
        parse_css_block(css, &mut rules);
        cursor = end;
    }
    rules
}

fn parse_css_block(css: &str, rules: &mut BTreeMap<String, CssRule>) {
    // Strip CSS comments
    let mut clean = String::with_capacity(css.len());
    let mut idx = 0;
    while idx < css.len() {
        if css[idx..].starts_with("/*") {
            if let Some(end) = css[idx + 2..].find("*/") {
                idx += 2 + end + 2;
            } else {
                break;
            }
        } else if let Some(ch) = css[idx..].chars().next() {
            clean.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }

    let mut pos = 0;
    while let Some(open_brace) = clean[pos..].find('{') {
        let sel_str = clean[pos..pos + open_brace].trim();
        let body_start = pos + open_brace + 1;
        let Some(close_brace) = clean[body_start..].find('}') else {
            break;
        };
        let body = &clean[body_start..body_start + close_brace];
        pos = body_start + close_brace + 1;

        if sel_str.starts_with('@') {
            continue;
        }
        let rule = parse_css_declarations(body);
        for raw_sel in sel_str.split(',') {
            let sel = raw_sel.split_whitespace().last().unwrap_or_default().trim();
            if sel.is_empty() {
                continue;
            }
            rules
                .entry(sel.to_owned())
                .and_modify(|existing: &mut CssRule| existing.merge(&rule))
                .or_insert_with(|| rule.clone());
        }
    }
}

fn parse_css_declarations(decls: &str) -> CssRule {
    let mut rule = CssRule::default();
    let mut margin_left: Option<f32> = None;
    let mut padding_left: Option<f32> = None;
    let mut text_indent: Option<f32> = None;

    for part in decls.split(';') {
        let Some((k, v)) = part.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v
            .trim()
            .trim_end_matches("!important")
            .trim()
            .to_ascii_lowercase();
        match key.as_str() {
            "margin-left" | "left" => {
                if let Some(inches) = parse_css_length_inches(&val) {
                    margin_left = Some(inches);
                }
            }
            "padding-left" => {
                if let Some(inches) = parse_css_length_inches(&val) {
                    padding_left = Some(inches);
                }
            }
            "text-indent" => {
                if let Some(inches) = parse_css_length_inches(&val) {
                    text_indent = Some(inches);
                }
            }
            "margin" | "padding" => {
                let parts: Vec<&str> = val.split_whitespace().collect();
                let left_part = match parts.len() {
                    2 | 3 => Some(parts[1]),
                    4 => Some(parts[3]),
                    _ => None,
                };
                if let Some(lp) = left_part
                    && let Some(inches) = parse_css_length_inches(lp)
                {
                    if key == "margin" {
                        margin_left = Some(inches);
                    } else {
                        padding_left = Some(inches);
                    }
                }
            }
            "text-align" => {
                rule.align = match val.as_str() {
                    "center" | "middle" | "-webkit-center" | "-moz-center" => {
                        Some(TextAlign::Center)
                    }
                    "right" | "end" | "-webkit-right" => Some(TextAlign::Right),
                    "left" | "start" | "justify" => Some(TextAlign::Left),
                    _ => rule.align,
                };
            }
            "font-weight" => {
                rule.bold = match val.as_str() {
                    "bold" | "bolder" => Some(true),
                    "normal" | "lighter" => Some(false),
                    _ => val
                        .parse::<u16>()
                        .ok()
                        .map(|value| value >= 600)
                        .or(rule.bold),
                };
            }
            "font-style" => {
                rule.italic = match val.as_str() {
                    "italic" | "oblique" => Some(true),
                    "normal" => Some(false),
                    _ => rule.italic,
                };
            }
            "text-decoration" | "text-decoration-line" => {
                if val == "none" {
                    rule.underline = Some(false);
                    rule.strikethrough = Some(false);
                } else {
                    if val.split_whitespace().any(|part| part == "underline") {
                        rule.underline = Some(true);
                    }
                    if val.split_whitespace().any(|part| part == "line-through") {
                        rule.strikethrough = Some(true);
                    }
                }
            }
            "text-transform" if val == "uppercase" => {
                rule.uppercase = true;
            }
            "page-break-before" | "break-before" if matches!(val.as_str(), "always" | "page") => {
                rule.page_break_before = true;
            }
            "page-break-after" | "break-after" if matches!(val.as_str(), "always" | "page") => {
                rule.page_break_after = true;
            }
            "background" | "background-color" => {
                rule.background = Some(!matches!(
                    val.as_str(),
                    "" | "transparent" | "none" | "inherit"
                ));
            }
            "display" if val == "none" => {
                rule.display_none = true;
            }
            "visibility" if val == "hidden" => {
                rule.display_none = true;
            }
            _ => {}
        }
    }

    let total_left = margin_left.unwrap_or(0.0)
        + padding_left.unwrap_or(0.0)
        + text_indent.unwrap_or(0.0).max(0.0);
    if margin_left.is_some() || padding_left.is_some() || text_indent.is_some_and(|t| t > 0.0) {
        rule.left_indent_in = Some(total_left);
    }
    rule
}

fn parse_css_length_inches(val: &str) -> Option<f32> {
    let val = val.trim();
    if val == "0" || val == "0.0" {
        return Some(0.0);
    }
    let (num_str, unit) = if let Some(n) = val.strip_suffix("in") {
        (n, "in")
    } else if let Some(n) = val.strip_suffix("pt") {
        (n, "pt")
    } else if let Some(n) = val.strip_suffix("px") {
        (n, "px")
    } else if let Some(n) = val.strip_suffix("pc") {
        (n, "pc")
    } else if let Some(n) = val.strip_suffix("cm") {
        (n, "cm")
    } else if let Some(n) = val.strip_suffix("mm") {
        (n, "mm")
    } else if let Some(n) = val.strip_suffix("rem") {
        (n, "em")
    } else if let Some(n) = val.strip_suffix("em") {
        (n, "em")
    } else if let Some(n) = val.strip_suffix("ch") {
        (n, "ch")
    } else if let Some(n) = val.strip_suffix('%') {
        (n, "%")
    } else {
        (val, "px")
    };
    let num: f32 = num_str.trim().parse().ok()?;
    if !num.is_finite() {
        return None;
    }
    let inches = match unit {
        "in" => num,
        "pt" => num / 72.0,
        "px" => num / 96.0,
        "pc" => num / 6.0,
        "cm" => num / 2.54,
        "mm" => num / 25.4,
        "em" => num * (12.0 / 72.0),
        "ch" => num * 0.1,
        "%" => (num / 100.0) * 6.5,
        _ => return None,
    };
    Some(inches)
}

fn resolve_tag_css(tag_lower: &str, name: &str, stylesheet: &BTreeMap<String, CssRule>) -> CssRule {
    let mut rule = CssRule::default();
    if let Some(tag_rule) = stylesheet.get(name) {
        rule.merge(tag_rule);
    }
    for class_attr in html_attribute_values(tag_lower, &["class"]) {
        for class in class_attr.split_whitespace() {
            let dot_class = format!(".{class}");
            if let Some(r) = stylesheet.get(&dot_class) {
                rule.merge(r);
            }
            let tag_class = format!("{name}.{class}");
            if let Some(r) = stylesheet.get(&tag_class) {
                rule.merge(r);
            }
        }
    }
    for id_attr in html_attribute_values(tag_lower, &["id"]) {
        let hash_id = format!("#{}", id_attr.trim());
        if let Some(r) = stylesheet.get(&hash_id) {
            rule.merge(r);
        }
    }
    for style_attr in html_attribute_values(tag_lower, &["style"]) {
        let inline = parse_css_declarations(style_attr);
        rule.merge(&inline);
    }
    for align_attr in html_attribute_values(tag_lower, &["align"]) {
        let a = align_attr.trim();
        if a == "center" || a == "middle" {
            rule.align = Some(TextAlign::Center);
        } else if a == "right" || a == "righ" {
            rule.align = Some(TextAlign::Right);
        } else if a == "left" || a == "justify" {
            rule.align = Some(TextAlign::Left);
        }
    }
    rule
}

fn classify_by_indent(indent_in: f32, text: &str, in_dialogue: bool) -> Option<Element> {
    if indent_in >= 3.4 {
        Some(Element::Transition)
    } else if indent_in >= 1.65 {
        if text.starts_with('(') && text.ends_with(')') {
            Some(Element::Parenthetical)
        } else if is_character_cue(text) {
            Some(Element::Character)
        } else if in_dialogue {
            Some(Element::Dialogue)
        } else {
            None
        }
    } else if indent_in >= 1.15 {
        if text.starts_with('(') && text.ends_with(')') {
            Some(Element::Parenthetical)
        } else if is_character_cue(text) {
            Some(Element::Character)
        } else {
            Some(Element::Dialogue)
        }
    } else if indent_in >= 0.55 {
        if text.starts_with('(') && text.ends_with(')') {
            Some(Element::Parenthetical)
        } else {
            Some(Element::Dialogue)
        }
    } else {
        None
    }
}

#[derive(Clone, Debug)]
struct AlignScope {
    tag: String,
    align: Option<TextAlign>,
    indent: Option<f32>,
    is_table_boundary: bool,
    page_break_after: bool,
}

fn compute_effective_align(stack: &[AlignScope]) -> Option<TextAlign> {
    for scope in stack.iter().rev() {
        if scope.align.is_some() {
            return scope.align;
        }
        if scope.is_table_boundary {
            return None;
        }
    }
    None
}

fn single_speech(cell: &[Paragraph]) -> bool {
    let Some((cue, body)) = cell.split_first() else {
        return false;
    };
    cue.kind == Element::Character
        && body.iter().all(|p| {
            matches!(
                p.kind,
                Element::Parenthetical | Element::Dialogue | Element::Lyrics
            )
        })
        && body
            .iter()
            .any(|p| matches!(p.kind, Element::Dialogue | Element::Lyrics))
}

fn read_tagged_html(html: &str, mut doc: Document, has_title: bool) -> Result<Document> {
    doc.paragraphs.clear();
    let stylesheet = parse_stylesheet(html);
    let covers = if has_title {
        BTreeMap::new()
    } else {
        archive::read_table_title_pages(html, &mut doc, &stylesheet)
    };
    let mut current = ImportedText::default();
    let mut explicit_kind = None;
    let mut has_link = false;
    let mut align_stack: Vec<AlignScope> = Vec::new();
    let mut centered = false;
    let mut right_aligned = false;
    let mut inside_paragraph = false;
    let mut emphasis = EmphasisScopes::default();
    let mut current_indent_in: Option<f32> = None;
    let mut base_indent_in: Option<f32> = None;
    let mut blockquote_depth = 0usize;
    let mut dual_depth = 0usize;
    let mut dual_characters_seen = 0usize;
    let mut next_character_is_dual = false;

    let mut centered_dialogue = false;
    let mut dialogue_flow = false;
    let mut after_br = false;
    let mut script_started = false;
    let mut title_seen = has_title || !doc.title_page.title.trim().is_empty();
    let mut pending_credit: Option<String> = None;
    let mut known_characters: BTreeSet<String> = BTreeSet::new();

    let mut scene_number = None;
    let mut scene_number_text = String::new();
    let mut reading_scene_number = false;
    let mut section_cell_end = 0;
    let mut row_start = None;
    let mut second_cell = None;
    let mut row_cells_count = 0usize;
    let mut cell_paragraphs_count = 0usize;
    let mut character_cell_index: Option<usize> = None;
    let mut saw_tag = false;
    let mut cursor = 0;
    let mut broken_center_break = false;
    let mut explicit_elements = BTreeSet::new();

    #[allow(clippy::too_many_arguments)]
    let mut flush = |doc: &mut Document,
                     current: &mut ImportedText,
                     explicit_kind: &mut Option<Element>,
                     has_link: &mut bool,
                     archive_section: bool,
                     centered: bool,
                     right_aligned: bool,
                     current_indent_in: Option<f32>,
                     base_indent_in: &mut Option<f32>,
                     blockquote_depth: usize,
                     centered_dialogue: &mut bool,
                     dialogue_flow: &mut bool,
                     is_br_flush: bool,
                     after_br: &mut bool,
                     script_started: &mut bool,
                     title_seen: &mut bool,
                     pending_credit: &mut Option<String>,
                     known_characters: &mut BTreeSet<String>,
                     scene_number: &mut Option<String>,
                     scene_number_text: &mut String,
                     row_start: Option<usize>,
                     row_cells_count: usize,
                     cell_paragraphs_count: &mut usize,
                     character_cell_index: &mut Option<usize>,
                     dual_active: bool,
                     dual_characters_seen: &mut usize,
                     next_character_is_dual: &mut bool|
     -> Result<()> {
        // Count leading non-breaking spaces before normalizing whitespace
        let nbsp_indent = current
            .text
            .chars()
            .take_while(|&c| c == '\u{00a0}' || c == ' ')
            .filter(|&c| c == '\u{00a0}')
            .count();

        let scene_number_column = separated_scene_number(&current.text).map(str::to_owned);
        let imported = normalize_html_text(std::mem::take(current), true);
        let text = imported.text.as_str();
        let make_paragraph = |id, kind, value: &str, start: Option<usize>| {
            let mut paragraph = Paragraph::new(id, kind, value);
            if let Some(start) = start {
                set_styles(
                    &mut paragraph,
                    imported.style_ranges(start..start + value.len()),
                );
            }
            paragraph
        };

        let push_speech =
            |doc: &mut Document, direction: Option<&str>, speech: &str| -> Result<()> {
                if let Some(direction) = direction {
                    let paragraph = make_paragraph(
                        doc.allocate_id()?,
                        Element::Parenthetical,
                        direction,
                        text.find(direction),
                    );
                    doc.paragraphs.push(paragraph);
                }
                if !speech.is_empty() {
                    let kind = if direction.is_some_and(singing_direction) {
                        Element::Lyrics
                    } else {
                        Element::Dialogue
                    };
                    let paragraph = make_paragraph(
                        doc.allocate_id()?,
                        kind,
                        speech,
                        Some(text.len() - speech.len()),
                    );
                    doc.paragraphs.push(paragraph);
                }
                Ok(())
            };

        let kind_hint = explicit_kind.take();
        let linked = std::mem::take(has_link);
        if text.is_empty()
            || kind_hint.is_none()
                && linked
                && centered
                && !(*after_br && *dialogue_flow)
                && is_archive_navigation(text)
        {
            return Ok(());
        }
        *cell_paragraphs_count += 1;

        let in_table_row = row_start.is_some();
        let previous = doc.paragraphs.last();
        let continued_speech = *after_br && *dialogue_flow;
        let lyric_marker = text.starts_with(['~', '♪', '♫']);

        // A repeated right-hand scene number belongs to the scene. Numbers spoken
        // inside a layout cell are ordinary text, even when they are on their own line.
        if kind_hint.is_none()
            && row_cells_count == 3
            && *cell_paragraphs_count == 1
            && row_start.is_some_and(|start| doc.paragraphs.len() == start + 1)
            && previous.is_some_and(|p| {
                p.kind == Element::SceneHeading
                    && p.scene_number.as_deref() == Some(text.trim_matches('.'))
            })
        {
            return Ok(());
        }

        // Compute relative CSS indent if present
        let rel_indent_in = if let Some(ind) = current_indent_in {
            if is_scene_heading(text) {
                let base = base_indent_in.get_or_insert(ind);
                if ind < *base {
                    *base = ind;
                }
            }
            let base = (*base_indent_in).unwrap_or_else(|| {
                if ind <= 1.6 {
                    *base_indent_in = Some(ind);
                    ind
                } else {
                    0.0
                }
            });
            Some((ind - base).max(0.0))
        } else {
            None
        };

        // Check for missing-<br> inline character cue inside centered dialogue block
        // (e.g. `<P>CHARACTER Dialogue starts here.`)
        if centered
            && !*after_br
            && *script_started
            && kind_hint.is_none()
            && let Some((cue, rest_diag)) = split_inline_character_dialogue(text, known_characters)
        {
            known_characters.insert(base_character_name(cue));
            let mut char_p = make_paragraph(doc.allocate_id()?, Element::Character, cue, Some(0));
            if dual_active && *dual_characters_seen > 0 || *next_character_is_dual {
                char_p.dual = true;
                *next_character_is_dual = false;
            }
            if dual_active {
                *dual_characters_seen += 1;
            }
            doc.paragraphs.push(char_p);
            let (direction, speech) = leading_parenthetical(rest_diag)
                .map_or((None, rest_diag), |(direction, speech)| {
                    (Some(direction), speech)
                });
            push_speech(doc, direction, speech)?;
            *centered_dialogue = true;
            *dialogue_flow = true;
            *script_started = true;
            *after_br = is_br_flush;
            return Ok(());
        }

        if continued_speech
            && kind_hint.is_none()
            && let Some((direction, speech)) = leading_parenthetical(text)
            && !speech.is_empty()
        {
            push_speech(doc, Some(direction), speech)?;
            *after_br = is_br_flush;
            return Ok(());
        }

        // Check for colon-prefixed transcript dialogue (`CHARACTER: Dialogue starts here.` or `<b>CHARACTER:</b> ...`)
        if kind_hint.is_none()
            && !centered
            && !continued_speech
            && (*script_started || is_credit_line(text).is_none())
            && !is_scene_heading(text)
            && !is_shot(text)
            && !is_transition(text)
            && !section_heading(text)
            && let Some((cue, paren, diag)) = split_colon_speaker_dialogue(text)
        {
            known_characters.insert(base_character_name(&cue));
            let char_p = make_paragraph(
                doc.allocate_id()?,
                Element::Character,
                &cue,
                text.find(&cue),
            );
            doc.paragraphs.push(char_p);
            if let Some(p_text) = paren {
                let paren_p = make_paragraph(
                    doc.allocate_id()?,
                    Element::Parenthetical,
                    &p_text,
                    text.find(&p_text),
                );
                doc.paragraphs.push(paren_p);
            }
            let diag_p = make_paragraph(
                doc.allocate_id()?,
                Element::Dialogue,
                &diag,
                text.rfind(&diag),
            );
            doc.paragraphs.push(diag_p);
            *script_started = true;
            *dialogue_flow = false;
            *after_br = is_br_flush;
            return Ok(());
        }

        let mut extracted_scene_num = None;
        let mut final_text = text.to_owned();

        let section = archive_section || section_heading(text);
        let split_scene = kind_hint
            .is_none()
            .then(|| split_scene_heading_action(text))
            .flatten();
        let (scene_match, trailing_scene_action) = if let Some((heading, action)) = split_scene {
            (parse_scene_heading(heading), Some(action))
        } else {
            (parse_scene_heading(text), None)
        };

        let kind = if kind_hint.is_none()
            && continued_speech
            && (centered || blockquote_depth > 0 || scene_match.is_none())
        {
            if text.starts_with('(') && text.ends_with(')') {
                Element::Parenthetical
            } else if lyric_marker
                || previous.is_some_and(|p| {
                    p.kind == Element::Lyrics
                        || (p.kind == Element::Parenthetical && singing_direction(&p.text))
                })
            {
                if lyric_marker {
                    final_text = text.trim_start_matches(['~', '♪', '♫']).trim().to_owned();
                }
                Element::Lyrics
            } else {
                Element::Dialogue
            }
        } else if kind_hint == Some(Element::Section) && scene_match.is_some() {
            if let Some((num, clean_heading)) = scene_match {
                extracted_scene_num = num;
                final_text = clean_heading;
            }
            Element::SceneHeading
        } else if kind_hint == Some(Element::Dialogue)
            && text.starts_with('(')
            && text.ends_with(')')
        {
            Element::Parenthetical
        } else if let Some(hint) = kind_hint {
            if hint == Element::SceneHeading
                && let Some((num, clean_heading)) = scene_match
            {
                extracted_scene_num = num;
                final_text = clean_heading;
            }
            hint
        } else if section {
            Element::Section
        } else if is_omitted_scene_marker(text) {
            Element::Action
        } else if let Some((num, clean_heading)) = scene_match {
            extracted_scene_num = num;
            final_text = clean_heading;
            Element::SceneHeading
        } else if *dialogue_flow && text.starts_with('(') && text.ends_with(')') {
            Element::Parenthetical
        } else if is_shot(text) {
            Element::Shot
        } else if is_transition(text)
            || (right_aligned && text.chars().count() <= 60 && is_all_caps_text(text))
        {
            Element::Transition
        } else if let Some(ind_kind) =
            rel_indent_in.and_then(|ind| classify_by_indent(ind, text, *dialogue_flow))
        {
            ind_kind
        } else if nbsp_indent >= 34 && is_short_all_caps(text) {
            Element::Transition
        } else if nbsp_indent >= 12 && is_character_cue(text) {
            Element::Character
        } else if nbsp_indent >= 5 && (*dialogue_flow || nbsp_indent < 18) {
            Element::Dialogue
        } else if (centered || blockquote_depth > 0) && is_character_cue(text) {
            Element::Character
        } else if (centered && *centered_dialogue)
            || (blockquote_depth > 0 && *dialogue_flow)
            || (in_table_row && character_cell_index.is_some_and(|idx| row_cells_count > idx))
        {
            Element::Dialogue
        } else if in_table_row
            && row_cells_count == 1
            && *cell_paragraphs_count == 1
            && !centered
            && is_character_cue(text)
        {
            *character_cell_index = Some(row_cells_count);
            Element::Character
        } else if is_br_flush && !*after_br && is_character_cue(text) {
            // Uncentered `<p>CHARACTER<br>Dialogue</p>`
            Element::Character
        } else {
            Element::Action
        };

        // Handle early centered title page metadata before script starts
        if !*script_started && (centered || pending_credit.is_some()) {
            if kind == Element::SceneHeading || kind == Element::Transition {
                *script_started = true;
                *pending_credit = None;
            } else if let Some((credit, inline_author)) = is_credit_line(&final_text) {
                doc.title_page.credit = credit;
                doc.include_title_page = true;
                if let Some(author) = inline_author {
                    doc.title_page.author = author;
                    *pending_credit = None;
                } else {
                    *pending_credit = Some(doc.title_page.credit.clone());
                }
                return Ok(());
            } else if pending_credit.take().is_some() && doc.title_page.author.is_empty() {
                doc.title_page.author = final_text;
                doc.include_title_page = true;
                return Ok(());
            } else if is_date_line(&final_text) && doc.title_page.draft_date.is_empty() {
                doc.title_page.draft_date = clean_date_line(&final_text);
                doc.include_title_page = true;
                return Ok(());
            } else if !*title_seen && !section {
                // Archive pages often title partial scripts "Selected Scenes from …";
                // the next centered line is the episode title users expect to see.
                if is_title_page_artifact(&final_text) {
                    return Ok(());
                }
                doc.title_page.title = final_text;
                doc.include_title_page = true;
                *title_seen = true;
                return Ok(());
            }
        }

        // The page heading is often repeated in the centered title block, along with labels
        // such as "Writer's Draft" or "Episode 100". Those lines belong on the title page,
        // not in the screenplay body. Explicit section labels such as "Teaser" still pass.
        if !*script_started
            && centered
            && *title_seen
            && !section
            && (is_title_page_artifact(&final_text)
                || (doc.title_page.author.is_empty()
                    && doc.title_page.draft_date.is_empty()
                    && clean_html_title(&final_text).eq_ignore_ascii_case(&doc.title_page.title)))
        {
            return Ok(());
        }

        let kind = if !*script_started
            && centered
            && kind == Element::Action
            && *title_seen
            && looks_like_centered_section(&final_text)
        {
            Element::Section
        } else {
            kind
        };

        if centered {
            *centered_dialogue = match kind {
                Element::Character | Element::Dialogue | Element::Parenthetical => true,
                Element::Section
                | Element::SceneHeading
                | Element::Action
                | Element::Transition
                | Element::Shot => false,
                _ => *centered_dialogue,
            };
        }
        *dialogue_flow = matches!(
            kind,
            Element::Character | Element::Parenthetical | Element::Dialogue | Element::Lyrics
        );
        if kind == Element::Character {
            known_characters.insert(base_character_name(&final_text));
        }
        if kind == Element::SceneHeading && extracted_scene_num.is_none() {
            extracted_scene_num =
                take_scene_number_column(&mut final_text, scene_number_column.as_deref());
        }
        if !matches!(kind, Element::Section | Element::Synopsis) {
            *script_started = true;
        }

        let start = text.find(&final_text);
        let mut paragraph = make_paragraph(0, kind, &final_text, start);
        // Archive line breaks wrap dialogue and mark individual lines of lyrics.
        if *after_br
            && matches!(kind, Element::Dialogue | Element::Lyrics)
            && kind_hint.is_none()
            && let Some(last) = doc.paragraphs.last_mut()
            && last.kind == kind
        {
            let offset = last.text.chars().count();
            if !last.text.ends_with(' ') && !final_text.starts_with(' ') {
                last.append_style_ranges(offset, 1, last.style.intersection(paragraph.style), &[]);
                last.text
                    .push(if kind == Element::Lyrics { '\n' } else { ' ' });
            }
            last.append_style_ranges(
                last.text.chars().count(),
                final_text.chars().count(),
                paragraph.style,
                &paragraph.style_ranges,
            );
            last.style_override |= !last.style_ranges.is_empty();
            last.text.push_str(&final_text);
            *after_br = is_br_flush;
            return Ok(());
        }

        paragraph.id = doc.allocate_id()?;
        if kind_hint.is_some()
            || kind == Element::Action
                && (text.to_ascii_uppercase().ends_with(" TO:") || is_omitted_scene_marker(text))
        {
            // The general text classifier accepts any action ending in "TO:" as a
            // transition. HTML can distinguish the prose using its layout and wording.
            explicit_elements.insert(paragraph.id);
        }
        if kind == Element::Character {
            if (dual_active && *dual_characters_seen > 0) || *next_character_is_dual {
                paragraph.dual = true;
                *next_character_is_dual = false;
            }
            if dual_active {
                *dual_characters_seen += 1;
            }
        }
        if kind == Element::SceneHeading {
            if row_cells_count == 2
                && *cell_paragraphs_count == 1
                && row_start.is_some_and(|start| doc.paragraphs.len() == start + 1)
                && doc
                    .paragraphs
                    .last()
                    .is_some_and(|p| p.kind == Element::Action && is_scene_number_token(&p.text))
                && let Some(number) = doc.paragraphs.pop()
            {
                *scene_number = Some(number.text.trim_matches('.').to_owned());
            }
            paragraph.scene_number = scene_number.take().or(extracted_scene_num);
        } else if !in_table_row {
            *scene_number = None;
        }
        scene_number_text.clear();
        doc.paragraphs.push(paragraph);
        if kind == Element::SceneHeading
            && let Some(action) = trailing_scene_action
        {
            let action_start = text.find(action);
            let kind = if is_shot(action) {
                Element::Shot
            } else {
                Element::Action
            };
            let action_paragraph = make_paragraph(doc.allocate_id()?, kind, action, action_start);
            doc.paragraphs.push(action_paragraph);
            *dialogue_flow = false;
        }
        *after_br = is_br_flush;
        Ok(())
    };

    while cursor < html.len() {
        let broken_break = std::mem::take(&mut broken_center_break);
        if let Some(rel_open) = if broken_break {
            Some(0)
        } else {
            html[cursor..].find('<')
        } {
            let text_end = cursor + rel_open;
            if text_end > cursor {
                let raw_slice = &html[cursor..text_end];
                let text = decode_screenplay_text(raw_slice);
                if !text.trim().is_empty() {
                    if reading_scene_number {
                        scene_number_text.push_str(text.trim());
                    } else {
                        append_html_text(&mut current, &text, emphasis.style);
                    }
                } else if !current.text.is_empty()
                    && !current.text.ends_with([' ', '\n', '\u{00a0}'])
                {
                    // Pure whitespace between inline tags (e.g. `<b>Hello</b> <i>world</i>`)
                    current.push(" ", emphasis.style);
                }
            }
            let tag_start = text_end;
            let token = if broken_break {
                Some(("br", tag_start + 3))
            } else {
                html_tag_at(html, tag_start)
            };
            let Some((mut raw_tag, next)) = token else {
                if reading_scene_number {
                    scene_number_text.push('<');
                } else {
                    current.push("<", emphasis.style);
                }
                cursor = tag_start + 1;
                continue;
            };
            cursor = next;
            if let Some(cover) = covers.get(&tag_start) {
                if let Some(part) = &cover.part {
                    let mut paragraph = Paragraph::new(doc.allocate_id()?, Element::Section, part);
                    paragraph.style.bold = true;
                    paragraph.style_override = true;
                    doc.paragraphs.push(paragraph);
                }
                cursor = cover.end;
                continue;
            }
            saw_tag = true;
            if raw_tag.starts_with(['!', '?']) {
                continue;
            }
            let closing = raw_tag.starts_with('/');
            let raw_name = raw_tag
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or_default();
            // Common archive typos include <P.CUE><BR>, <P.CUE<BR>, and <P<CUE<BR>.
            let cue = if !closing
                && raw_tag.eq_ignore_ascii_case("p")
                && cursor == tag_start + 2
                && html[cursor..].starts_with('<')
                && let Some((cue, end)) = html_tag_at(html, cursor)
                && cue
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                && starts_html_break(&html[end..])
            {
                cursor = end;
                Some(cue)
            } else if !closing && raw_tag == raw_name && starts_html_break(&html[cursor..]) {
                raw_name
                    .strip_prefix("P.")
                    .or_else(|| raw_name.strip_prefix("p."))
                    .filter(|cue| is_character_cue(cue))
            } else {
                None
            };
            let centered_cue = (!closing)
                .then(|| malformed_centered_cue(raw_tag, &html[cursor..]))
                .flatten();
            if let Some((_, broken_break)) = centered_cue {
                broken_center_break = broken_break;
                raw_tag = "center";
            } else if cue.is_some() {
                raw_tag = "p";
            }
            let tag = raw_tag.trim_start_matches('/').trim_end_matches('/');
            let tag_lower = tag.to_ascii_lowercase();
            let name = if centered_cue.is_some() {
                "center".to_owned()
            } else if cue.is_some() {
                "p".to_owned()
            } else {
                raw_name.to_ascii_lowercase()
            };
            let name = match name.as_str() {
                "br." => "br".to_owned(),
                "pp" => "p".to_owned(),
                "cetner" => "center".to_owned(),
                _ => name,
            };

            if closing && name == "span" && reading_scene_number {
                reading_scene_number = false;
                scene_number = Some(scene_number_text.trim().to_owned());
                continue;
            }
            if !closing
                && name == "span"
                && html_attribute_values(&tag_lower, &["class"])
                    .iter()
                    .any(|value| {
                        value.split_whitespace().any(|class| {
                            matches!(class, "scene-num" | "scenenumber" | "scene-number")
                        })
                    })
            {
                reading_scene_number = true;
                scene_number_text.clear();
                continue;
            }
            if !closing
                && html_attribute_values(&tag_lower, &["class", "id"])
                    .iter()
                    .any(|value| {
                        value
                            .split_whitespace()
                            .any(|class| matches!(class, "title-page" | "titlepage"))
                    })
                && let Some(end) = matching_tag_end(html, cursor, &name)
            {
                cursor = end;
                continue;
            }
            if matches!(
                name.as_str(),
                "style" | "script" | "noscript" | "svg" | "template"
            ) && !closing
            {
                let marker = format!("</{name}");
                if let Some(end) = html[cursor..].to_ascii_lowercase().find(&marker) {
                    cursor += end;
                    if let Some(close_end) = html[cursor..].find('>') {
                        cursor += close_end + 1;
                    }
                }
                continue;
            }
            if name == "head" || name == "title" || name == "meta" || name == "link" {
                if !closing && matches!(name.as_str(), "head" | "title") {
                    let marker = format!("</{name}");
                    if let Some(end) = html[cursor..].to_ascii_lowercase().find(&marker) {
                        cursor += end;
                        if let Some(close_end) = html[cursor..].find('>') {
                            cursor += close_end + 1;
                        }
                    }
                }
                continue;
            }

            let tag_css = if !closing {
                resolve_tag_css(&tag_lower, &name, &stylesheet)
            } else {
                CssRule::default()
            };
            if !closing && name == "a" && !html_attribute_values(tag, &["href"]).is_empty() {
                has_link = true;
            }
            let export_navigation = !closing
                && name == "nav"
                && html_attribute_values(&tag_lower, &["class"])
                    .iter()
                    .any(|value| {
                        value
                            .split_whitespace()
                            .any(|class| class == "export-navigation")
                    });
            if !closing
                && tag_css.display_none
                && let Some(end) = matching_tag_end(html, cursor, &name)
            {
                cursor = end;
                continue;
            }

            if !closing
                && name == "td"
                && tag_css
                    .background
                    .unwrap_or_else(|| !html_attribute_values(&tag_lower, &["bgcolor"]).is_empty())
            {
                section_cell_end =
                    archive::section_cell_end(html, cursor, &tag_css, &stylesheet).unwrap_or(0);
            }
            let kind = (!closing).then(|| classify_tag(tag, &name)).flatten();
            let page_break_marker = !closing && (name == "hr" || kind == Some(Element::PageBreak));
            let br_page_break =
                !closing && name == "br" && (tag_css.page_break_before || tag_css.page_break_after);
            let kind_after_break = if br_page_break { explicit_kind } else { kind };
            let block = matches!(
                name.as_str(),
                "p" | "div"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "li"
                    | "dt"
                    | "dd"
                    | "td"
                    | "th"
                    | "tr"
                    | "table"
                    | "blockquote"
                    | "pre"
                    | "center"
                    | "hr"
                    | "section"
                    | "article"
            ) || export_navigation
                || page_break_marker
                || br_page_break;

            if !closing && name == "br" && !br_page_break {
                if inside_paragraph && explicit_kind.is_some() {
                    current.push("\n", emphasis.style);
                    continue;
                }
                if current.text.trim().is_empty() {
                    // Blank `<br><br>` line resets `<br>` continuation state
                    current = ImportedText::default();
                    has_link = false;
                    after_br = false;
                    dialogue_flow = false;
                    continue;
                }
                if after_br
                    && dialogue_flow
                    && current.text.trim_start().starts_with('(')
                    && leading_parenthetical(current.text.trim_start()).is_none()
                    && !starts_html_break(html[cursor..].trim_start())
                {
                    // Keep a direction split across hard wraps together until the closing
                    // parenthesis is available to the speech parser.
                    current.push(" ", emphasis.style);
                    continue;
                }
                let kind = explicit_kind;
                flush(
                    &mut doc,
                    &mut current,
                    &mut explicit_kind,
                    &mut has_link,
                    tag_start < section_cell_end,
                    centered,
                    right_aligned,
                    current_indent_in,
                    &mut base_indent_in,
                    blockquote_depth,
                    &mut centered_dialogue,
                    &mut dialogue_flow,
                    true,
                    &mut after_br,
                    &mut script_started,
                    &mut title_seen,
                    &mut pending_credit,
                    &mut known_characters,
                    &mut scene_number,
                    &mut scene_number_text,
                    row_start,
                    row_cells_count,
                    &mut cell_paragraphs_count,
                    &mut character_cell_index,
                    dual_depth > 0,
                    &mut dual_characters_seen,
                    &mut next_character_is_dual,
                )?;
                explicit_kind = kind;
                continue;
            }

            if block {
                let carries_cue = !closing
                    && name == "center"
                    && current.text.trim().is_empty()
                    && after_br
                    && doc.paragraphs.last().is_some_and(|p| {
                        matches!(p.kind, Element::Character | Element::Parenthetical)
                    });
                flush(
                    &mut doc,
                    &mut current,
                    &mut explicit_kind,
                    &mut has_link,
                    tag_start < section_cell_end,
                    centered,
                    right_aligned,
                    current_indent_in,
                    &mut base_indent_in,
                    blockquote_depth,
                    &mut centered_dialogue,
                    &mut dialogue_flow,
                    false,
                    &mut after_br,
                    &mut script_started,
                    &mut title_seen,
                    &mut pending_credit,
                    &mut known_characters,
                    &mut scene_number,
                    &mut scene_number_text,
                    row_start,
                    row_cells_count,
                    &mut cell_paragraphs_count,
                    &mut character_cell_index,
                    dual_depth > 0,
                    &mut dual_characters_seen,
                    &mut next_character_is_dual,
                )?;
                after_br = carries_cue;
            }

            // Generated scene lists are navigation aids, not part of the screenplay body.
            if export_navigation && let Some(end) = matching_tag_end(html, cursor, &name) {
                cursor = end;
                continue;
            }

            // Track table row/cell state
            if name == "tr" {
                // Legacy shooting scripts put parallel dialogue in unlabelled tables.
                // Require a complete speech in each cell, excluding cue/text columns
                // and the large layout tables surrounding entire acts.
                if closing
                    && row_cells_count == 2
                    && let (Some(start), Some(mid)) = (row_start, second_cell)
                    && let Some(row) = doc.paragraphs.get_mut(start..)
                    && let Some((left, right)) = row.split_at_mut_checked(mid - start)
                    && single_speech(left)
                    && single_speech(right)
                {
                    right[0].dual = true;
                }
                second_cell = None;
                row_start = (!closing).then_some(doc.paragraphs.len());
                row_cells_count = 0;
                cell_paragraphs_count = 0;
                character_cell_index = None;
            } else if matches!(name.as_str(), "td" | "th") && !closing {
                row_cells_count += 1;
                if row_cells_count == 2 {
                    second_cell = Some(doc.paragraphs.len());
                }
                cell_paragraphs_count = 0;
            }

            // Track blockquote depth
            if name == "blockquote" {
                if closing {
                    blockquote_depth = blockquote_depth.saturating_sub(1);
                } else {
                    blockquote_depth += 1;
                }
            }

            // Track dual-dialogue containers
            if !closing && is_dual_dialogue_tag(&tag_lower) {
                if is_dual_right_tag(&tag_lower) {
                    next_character_is_dual = true;
                } else {
                    dual_depth += 1;
                    dual_characters_seen = 0;
                }
            } else if closing
                && dual_depth > 0
                && matches!(name.as_str(), "div" | "table" | "tr")
                && dual_characters_seen >= 2
            {
                dual_depth = dual_depth.saturating_sub(1);
                dual_characters_seen = 0;
            }

            emphasis.update(raw_tag, &name, &tag_css, block);
            if name == "p" {
                inside_paragraph = !closing;
            }

            // Update alignment stack
            let mut closed_page_break_after = false;
            if block && !br_page_break {
                let closing_scope = if closing { name.as_str() } else { "p" };
                if let Some(index) = align_stack
                    .iter()
                    .rposition(|scope| scope.tag == closing_scope)
                {
                    closed_page_break_after = align_stack[index..]
                        .iter()
                        .any(|scope| scope.page_break_after);
                    align_stack.truncate(index);
                }
                if !closing && !page_break_marker && name != "br" {
                    let scope_align = if name == "center" {
                        Some(TextAlign::Center)
                    } else {
                        tag_css.align
                    };
                    let is_table_boundary = matches!(name.as_str(), "table" | "td" | "th");
                    align_stack.push(AlignScope {
                        tag: name.clone(),
                        align: scope_align,
                        indent: tag_css.left_indent_in,
                        is_table_boundary,
                        page_break_after: tag_css.page_break_after,
                    });
                }
                current_indent_in = align_stack
                    .iter()
                    .rev()
                    .find(|scope| scope.indent.is_some() || scope.is_table_boundary)
                    .and_then(|scope| scope.indent);
                let eff_align = compute_effective_align(&align_stack);
                centered = eff_align == Some(TextAlign::Center);
                right_aligned = eff_align == Some(TextAlign::Right);
                if !centered {
                    centered_dialogue = false;
                }
            }

            if block
                && (page_break_marker
                    || br_page_break
                    || tag_css.page_break_before
                    || closed_page_break_after)
            {
                if script_started {
                    let id = doc.allocate_id()?;
                    doc.paragraphs
                        .push(Paragraph::new(id, Element::PageBreak, ""));
                }
                dialogue_flow = false;
                centered_dialogue = false;
                after_br = false;
            }
            if block || kind.is_some() {
                explicit_kind = kind_after_break.filter(|&kind| kind != Element::PageBreak);
            }
            if let Some(cue) = cue.or(centered_cue.map(|(cue, _)| cue)) {
                current.push(cue, emphasis.style);
            }
        } else {
            let text = decode_screenplay_text(&html[cursor..]);
            if !text.trim().is_empty() {
                if reading_scene_number {
                    scene_number_text.push_str(text.trim());
                } else {
                    append_html_text(&mut current, &text, emphasis.style);
                }
            }
            cursor = html.len();
        }
    }

    flush(
        &mut doc,
        &mut current,
        &mut explicit_kind,
        &mut has_link,
        false,
        centered,
        right_aligned,
        current_indent_in,
        &mut base_indent_in,
        blockquote_depth,
        &mut centered_dialogue,
        &mut dialogue_flow,
        false,
        &mut after_br,
        &mut script_started,
        &mut title_seen,
        &mut pending_credit,
        &mut known_characters,
        &mut scene_number,
        &mut scene_number_text,
        row_start,
        row_cells_count,
        &mut cell_paragraphs_count,
        &mut character_cell_index,
        dual_depth > 0,
        &mut dual_characters_seen,
        &mut next_character_is_dual,
    )?;

    // Archive covers identify a layout where cues and speech share a block.
    // A standalone flush-left subject followed by prose is an action beat.
    if !covers.is_empty() && doc.paragraphs.iter().any(|p| p.kind == Element::Character) {
        explicit_elements.extend(
            doc.paragraphs
                .iter()
                .filter(|p| p.kind == Element::Action && is_character_cue(&p.text))
                .map(|p| p.id),
        );
    }

    // Post-process uncentered/unclassed HTML scripts where Character cues are standalone <p> tags
    promote_unindented_character_cues(&mut doc, &explicit_elements);

    if doc.paragraphs.is_empty() {
        let plain = decode_html_entities(html);
        if saw_tag {
            return crate::text::read_unformatted(&plain);
        }
        return crate::text::read_unformatted(html);
    }
    crate::text::classify_imported_screenplay_preserving(&mut doc, &explicit_elements);
    doc.validate()?;
    Ok(doc)
}

#[derive(Default)]
struct EmphasisScopes {
    style: TextStyle,
    stack: Vec<(String, TextStyle)>,
    open_paragraph: Option<usize>,
}

impl EmphasisScopes {
    fn close(&mut self, index: usize) {
        self.style = self.stack[index].1;
        self.stack.truncate(index);
        if self
            .open_paragraph
            .is_some_and(|paragraph| paragraph >= index)
        {
            self.open_paragraph = None;
        }
    }

    fn update(&mut self, tag: &str, name: &str, css: &CssRule, block: bool) {
        if tag.starts_with('/') {
            if let Some(index) = self.stack.iter().rposition(|(tag, _)| tag == name) {
                self.close(index);
            }
        } else if !tag.ends_with('/')
            && !name.is_empty()
            && !name.starts_with('!')
            && !matches!(
                name,
                "area"
                    | "base"
                    | "br"
                    | "col"
                    | "embed"
                    | "hr"
                    | "img"
                    | "input"
                    | "link"
                    | "meta"
                    | "param"
                    | "source"
                    | "track"
                    | "wbr"
            )
        {
            // A new block implicitly closes an open paragraph in loose HTML exports.
            if block && let Some(index) = self.open_paragraph {
                self.close(index);
            }
            if name == "p" {
                self.open_paragraph = Some(self.stack.len());
            }
            self.stack.push((name.to_owned(), self.style));
            self.style = css.text_style(self.style, name);
        }
    }
}

fn normalize_html_text(imported: ImportedText, preserve_line_breaks: bool) -> ImportedText {
    let mut normalized = ImportedText::default();
    let mut separator = None;
    let mut styles = imported.styles.into_iter();
    let mut range = styles.next();
    for (offset, character) in imported.text.chars().enumerate() {
        if range.is_some_and(|range| range.end == offset) {
            range = styles.next();
        }
        let style = range.map_or(TextStyle::default(), |range| range.style);
        if character.is_whitespace() {
            if !normalized.text.is_empty() {
                if character == '\n' && preserve_line_breaks {
                    separator = Some(("\n", TextStyle::default()));
                } else if separator.is_none() {
                    separator = Some((" ", style));
                }
            }
        } else {
            if let Some((whitespace, style)) = separator.take() {
                normalized.push(whitespace, style);
            }
            normalized.push(character.encode_utf8(&mut [0; 4]), style);
        }
    }
    normalized
}

fn append_html_text(current: &mut ImportedText, text: &str, style: TextStyle) {
    let mut in_collapsible_whitespace = false;
    for character in text.chars() {
        if character.is_ascii_whitespace() {
            if !in_collapsible_whitespace
                && !current.text.is_empty()
                && !current.text.ends_with([' ', '\n', '\u{00a0}'])
            {
                current.push(" ", style);
            }
            in_collapsible_whitespace = true;
        } else {
            current.push(character.encode_utf8(&mut [0; 4]), style);
            in_collapsible_whitespace = false;
        }
    }
}

fn is_generic_html_title(text: &str) -> bool {
    let normalized = text.trim().to_ascii_lowercase();
    normalized == "screenplay"
        || normalized == "untitled screenplay"
        || normalized.starts_with("selected scenes from ")
}

fn looks_like_centered_section(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.chars().count() <= 60
        && trimmed.split_whitespace().count() <= 8
        && !trimmed.ends_with(['.', '?', '!', ':', ';', ','])
        && is_credit_line(trimmed).is_none()
        && !is_date_line(trimmed)
        && !is_character_cue(trimmed)
}

/// If a tagged HTML screenplay had no `<center>` tags and no CSS classes/indents for
/// character cues, promote standalone all-caps character cue paragraphs that precede
/// parentheticals or dialogue.
fn promote_unindented_character_cues(
    doc: &mut Document,
    explicit: &BTreeSet<scrupulous_studio_doc::Id>,
) {
    if doc.paragraphs.iter().any(|p| p.kind == Element::Character) {
        return;
    }
    let len = doc.paragraphs.len();
    let mut i = 0;
    while i + 1 < len {
        let can_be_cue = doc.paragraphs[i].kind == Element::Action
            && !explicit.contains(&doc.paragraphs[i].id)
            && !doc.paragraphs[i].style.bold
            && is_character_cue(&doc.paragraphs[i].text);
        if can_be_cue {
            let next_kind = doc.paragraphs[i + 1].kind;
            let next_text = doc.paragraphs[i + 1].text.as_str();
            let next_is_speech = next_kind == Element::Parenthetical
                || (next_kind == Element::Action
                    && !is_scene_heading(next_text)
                    && !is_shot(next_text)
                    && !is_transition(next_text)
                    && !is_character_cue(next_text));
            if next_is_speech && !explicit.contains(&doc.paragraphs[i + 1].id) {
                doc.paragraphs[i].kind = Element::Character;
                if doc.paragraphs[i + 1].kind == Element::Action {
                    doc.paragraphs[i + 1].kind = Element::Dialogue;
                    i += 2;
                    continue;
                } else if doc.paragraphs[i + 1].kind == Element::Parenthetical
                    && i + 2 < len
                    && doc.paragraphs[i + 2].kind == Element::Action
                    && !explicit.contains(&doc.paragraphs[i + 2].id)
                {
                    doc.paragraphs[i + 2].kind = Element::Dialogue;
                    i += 3;
                    continue;
                }
            }
        }
        i += 1;
    }
}

fn extract_title_page(html: &str, doc: &mut Document) -> bool {
    let lower = html.to_ascii_lowercase();
    let mut search = 0;
    let (content_start, tag_name) = loop {
        let Some(marker) = lower[search..]
            .find("title-page")
            .or_else(|| lower[search..].find("titlepage"))
            .map(|i| search + i)
        else {
            return false;
        };
        let Some(tag_start) = lower[..marker].rfind('<') else {
            return false;
        };
        let Some(tag_end) = lower[marker..].find('>').map(|offset| marker + offset) else {
            return false;
        };
        let tag_slice = &lower[tag_start + 1..tag_end];
        let name = tag_slice
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("div")
            .to_owned();
        if html_attribute_values(tag_slice, &["class", "id"])
            .iter()
            .any(|value| {
                value
                    .split_whitespace()
                    .any(|class| matches!(class, "title-page" | "titlepage"))
            })
        {
            break (tag_end + 1, name);
        }
        search = marker + 9;
    };
    let block_end = matching_tag_end(html, content_start, &tag_name)
        .map(|end| end.saturating_sub(tag_name.len() + 3))
        .unwrap_or(lower.len());
    let block = &html[content_start..block_end.max(content_start)];
    doc.title_page.title = html_tag_text(block, "h1")
        .or_else(|| html_class_text(block, "title"))
        .unwrap_or_default();
    for (class, field) in [
        ("author", &mut doc.title_page.author),
        ("credit", &mut doc.title_page.credit),
        ("source", &mut doc.title_page.source),
        ("draft-date", &mut doc.title_page.draft_date),
        ("contact", &mut doc.title_page.contact),
    ] {
        if field.is_empty()
            && let Some(text) = html_class_text(block, class)
        {
            *field = text;
        }
    }
    if doc.title_page.draft_date.is_empty()
        && let Some(text) = html_class_text(block, "date")
    {
        doc.title_page.draft_date = text;
    }
    doc.include_title_page = true;
    true
}

fn matching_tag_end(html: &str, content_start: usize, target_tag: &str) -> Option<usize> {
    let mut cursor = content_start;
    let mut depth = 1usize;
    while let Some(open) = html[cursor..].find('<') {
        let tag_start = cursor + open;
        let Some((tag, end)) = html_tag_at(html, tag_start) else {
            cursor = tag_start + 1;
            continue;
        };
        let closing = tag.starts_with('/');
        let tag_name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or_default();
        if tag_name.eq_ignore_ascii_case(target_tag) {
            if closing {
                depth -= 1;
                if depth == 0 {
                    return Some(end);
                }
            } else if !tag.ends_with('/') {
                depth += 1;
            }
        }
        cursor = end;
    }
    None
}

/// Read a tag without treating quoted angle brackets or a stray less-than sign as markup.
/// An unquoted less-than sign also lets the next tag survive a missing closing bracket.
fn html_tag_at(html: &str, start: usize) -> Option<(&str, usize)> {
    let content = html.get(start + 1..)?;
    if content.starts_with(char::is_whitespace)
        && let Some((tag, _)) = content.split_once('>')
        && ["td", "/td", "tr", "/tr"]
            .iter()
            .any(|name| tag.trim().eq_ignore_ascii_case(name))
    {
        return Some((tag.trim(), start + tag.len() + 2));
    }
    if let Some(comment) = content.strip_prefix("!--") {
        let end = comment
            .find("-->")
            .map_or(html.len(), |end| start + 4 + end + 3);
        return Some(("!--", end));
    }
    let initial = content
        .strip_prefix('/')
        .unwrap_or(content)
        .as_bytes()
        .first()?;
    if !(initial.is_ascii_alphabetic() || matches!(initial, b'!' | b'?')) {
        return None;
    }
    let mut quote = None;
    let mut expecting_value = false;
    for (offset, byte) in content.bytes().enumerate() {
        if let Some(open) = quote {
            if byte == open {
                quote = None;
            }
        } else if byte == b'>' || byte == b'<' {
            let next = start + 1 + offset + usize::from(byte == b'>');
            return Some((content[..offset].trim_end(), next));
        } else if expecting_value && matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
            expecting_value = false;
        } else if !byte.is_ascii_whitespace() {
            expecting_value = byte == b'=';
        }
    }
    None
}

/// Older hand-edited scripts sometimes run a cue into its opening CENTER tag.
fn malformed_centered_cue<'a>(tag: &'a str, following: &str) -> Option<(&'a str, bool)> {
    let (prefix, rest) = tag.split_at_checked("center".len())?;
    if !prefix.eq_ignore_ascii_case("center") {
        return None;
    }
    let cue = if let Some(rest) = rest.strip_prefix('?') {
        rest.trim()
    } else {
        if rest.starts_with(char::is_whitespace) || rest.contains('=') {
            return None;
        }
        rest
    };
    let broken_break = following
        .get(..3)
        .is_some_and(|tag| tag.eq_ignore_ascii_case("br>"));
    (is_character_cue(cue) && (starts_html_break(following) || broken_break))
        .then_some((cue, broken_break))
}

fn starts_html_break(html: &str) -> bool {
    html.get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("<br"))
        && html.as_bytes().get(3).is_some_and(|byte| {
            byte.is_ascii_whitespace() || matches!(byte, b'>' | b'.' | b'/' | b'<')
        })
}

fn html_tag_text(html: &str, tag: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let start = lower.find(&open)?;
    let content_start = start + lower[start..].find('>')? + 1;
    let end = lower[content_start..].find(&format!("</{tag}"))? + content_start;
    Some(decode_html_entities(&strip_html_tags(
        &html[content_start..end],
    )))
}

fn html_class_text(html: &str, class: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut search = 0;
    while let Some(rel) = lower[search..].find(class) {
        let start = search + rel;
        search = start + class.len();
        let Some(tag_start) = lower[..start].rfind('<') else {
            continue;
        };
        let Some(tag_end) = lower[tag_start..].find('>').map(|i| tag_start + i) else {
            continue;
        };
        let tag_slice = &lower[tag_start + 1..tag_end];
        let tag_name = tag_slice
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("div");
        if !html_attribute_values(tag_slice, &["class", "id"])
            .iter()
            .any(|value| value.split_whitespace().any(|part| part == class))
        {
            continue;
        }
        let content_start = tag_end + 1;
        let close_marker = format!("</{tag_name}");
        let end = lower[content_start..]
            .find(&close_marker)
            .map(|i| content_start + i)?;
        let inner = html[content_start..end]
            .replace("<br>", "\n")
            .replace("<br/>", "\n")
            .replace("<br />", "\n")
            .replace("<BR>", "\n");
        let lines: Vec<String> = inner
            .lines()
            .map(|l| decode_html_entities(&strip_html_tags(l)))
            .filter(|l| !l.is_empty())
            .collect();
        return Some(lines.join("\n"));
    }
    None
}

fn strip_html_tags(input: &str) -> String {
    let mut output = String::new();
    let mut in_tag = false;
    for c in input.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => output.push(c),
            _ => {}
        }
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_dual_dialogue_tag(tag_lower: &str) -> bool {
    let attrs = html_attribute_values(tag_lower, &["class", "data-type", "data-element", "id"]);
    attrs.iter().any(|val| {
        val.split(|c: char| c.is_whitespace()).any(|tok| {
            matches!(
                tok,
                "dual-dialogue" | "dualdialogue" | "dual" | "dual-right"
            )
        })
    }) || html_attribute_values(tag_lower, &["data-dual"])
        .iter()
        .any(|v| matches!(*v, "true" | "yes" | "1"))
}

fn is_dual_right_tag(tag_lower: &str) -> bool {
    html_attribute_values(tag_lower, &["class", "data-type", "id"])
        .iter()
        .any(|val| {
            val.split_whitespace()
                .any(|tok| matches!(tok, "dual-right" | "dual-column-right" | "right-dialogue"))
        })
}

fn classify_tag(tag: &str, name: &str) -> Option<Element> {
    if name == "dt" {
        return Some(Element::Character);
    }
    if name == "dd" {
        return Some(Element::Dialogue);
    }

    let lower = tag.to_ascii_lowercase();
    let attrs = html_attribute_values(&lower, &["data-element", "data-type", "type", "class"]);
    let mut tokens: Vec<String> = Vec::new();
    let mut phrases: Vec<String> = Vec::new();

    for attr in attrs {
        let normalized = attr.replace('_', "-");
        phrases.push(normalized.trim().to_owned());
        for word in normalized.split_whitespace() {
            tokens.push(word.to_owned());
            for sub in word.split('-') {
                if !sub.is_empty() {
                    tokens.push(sub.to_owned());
                }
            }
        }
    }

    let has_token = |wanted: &[&str]| tokens.iter().any(|t| wanted.contains(&t.as_str()));
    let has_phrase = |wanted: &[&str]| phrases.iter().any(|p| wanted.iter().any(|w| p == w));

    if has_token(&[
        "divtype0",
        "scene-heading",
        "sceneheading",
        "scene-header",
        "sceneheader",
        "slugline",
        "slug-line",
        "slug",
    ]) || has_phrase(&["scene heading", "scene header", "slug line"])
    {
        Some(Element::SceneHeading)
    } else if has_token(&["divtype1", "divtype2"]) {
        Some(Element::Action)
    } else if has_token(&[
        "divtype3",
        "character",
        "speaker",
        "cue",
        "character-cue",
        "char",
        "charname",
        "character-name",
    ]) || has_phrase(&["character", "character name", "character cue"])
    {
        Some(Element::Character)
    } else if has_token(&[
        "divtype4",
        "parenthetical",
        "parenthesis",
        "paren",
        "wryly",
        "actor-direction",
        "attitude",
    ]) || has_phrase(&["parenthetical", "actor direction"])
    {
        Some(Element::Parenthetical)
    } else if has_token(&[
        "divtype5",
        "dialogue",
        "dialog",
        "speech",
        "character-dialogue",
    ]) || has_phrase(&["dialogue", "dialog"])
    {
        Some(Element::Dialogue)
    } else if has_token(&["divtype6", "transition", "trans", "cut-to"])
        || has_phrase(&["transition"])
    {
        Some(Element::Transition)
    } else if has_token(&["divtype7", "shot", "camera", "angle"]) || has_phrase(&["shot"]) {
        Some(Element::Shot)
    } else if has_token(&["synopsis", "outline", "outline-body", "beat"])
        || has_phrase(&["synopsis", "outline body"])
    {
        Some(Element::Synopsis)
    } else if has_token(&["divtype8", "general"]) || has_phrase(&["general"]) {
        Some(Element::General)
    } else if has_token(&[
        "action",
        "description",
        "stage-direction",
        "narrative",
        "business",
        "scene-description",
    ]) || has_phrase(&["action", "scene description", "stage direction"])
    {
        Some(Element::Action)
    } else if has_token(&[
        "section",
        "act",
        "act-break",
        "new-act",
        "end-of-act",
        "teaser",
        "cold-open",
        "prologue",
        "epilogue",
    ]) || has_phrase(&[
        "section",
        "new act",
        "end of act",
        "teaser/act one",
        "cold open",
        "outline 1",
        "outline 2",
        "outline 3",
        "outline 4",
    ]) {
        Some(Element::Section)
    } else if has_token(&["page-break", "pagebreak", "new-page"]) || has_phrase(&["page break"]) {
        Some(Element::PageBreak)
    } else if has_token(&["centered", "centered-text", "center-text"]) || has_phrase(&["centered"])
    {
        Some(Element::Centered)
    } else if has_token(&["lyrics", "lyric", "song", "singing"]) || has_phrase(&["lyrics"]) {
        Some(Element::Lyrics)
    } else if matches!(name, "h1" | "h2" | "h3" | "h4") {
        Some(Element::Section)
    } else {
        None
    }
}

fn html_attribute_values<'a>(tag: &'a str, wanted: &[&str]) -> Vec<&'a str> {
    let bytes = tag.as_bytes();
    let mut values = Vec::new();
    let mut cursor = tag.find(char::is_whitespace).unwrap_or(tag.len());
    while cursor < bytes.len() {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let key_start = cursor;
        while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() && bytes[cursor] != b'='
        {
            cursor += 1;
        }
        let key_end = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] != b'=' {
            while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            continue;
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let (value_start, value_end) =
            if cursor < bytes.len() && matches!(bytes[cursor], b'\'' | b'"') {
                let quote = bytes[cursor];
                cursor += 1;
                let start = cursor;
                while cursor < bytes.len() && bytes[cursor] != quote {
                    cursor += 1;
                }
                let end = cursor;
                cursor = (cursor + 1).min(bytes.len());
                (start, end)
            } else {
                let start = cursor;
                while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                (start, cursor)
            };
        if key_start < key_end
            && wanted
                .iter()
                .any(|key| tag[key_start..key_end].eq_ignore_ascii_case(key))
        {
            values.push(&tag[value_start..value_end]);
        }
    }
    values
}

fn is_scene_number_token(text: &str) -> bool {
    let trimmed = text.trim().trim_matches('.');
    !trimmed.is_empty()
        && trimmed.len() <= 6
        && trimmed.chars().next().is_some_and(|c| c.is_ascii_digit())
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn separated_scene_number(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    let (before, number) = trimmed.rsplit_once(char::is_whitespace)?;
    let separator = trimmed.as_bytes()[before.len()];
    (is_scene_number_token(number) && (separator == b'\t' || before.ends_with(char::is_whitespace)))
        .then_some(number)
}

fn take_scene_number_column(heading: &mut String, column: Option<&str>) -> Option<String> {
    let column = column?;
    let (slug, last) = heading.rsplit_once(' ')?;
    if last != column {
        return None;
    }
    heading.truncate(slug.len());
    Some(column.trim_matches('.').to_owned())
}

/// Parses a scene heading and optionally extracts leading/trailing scene numbers
/// (e.g. `12 INT. CLASSROOM - DAY 12` or `[Scene: a room]`).
fn parse_scene_heading(text: &str) -> Option<(Option<String>, String)> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.chars().count() > 120 {
        return None;
    }

    // Bracketed scene headings like `[Scene: The Bronze]` or `[INT. HALL - NIGHT]`
    if let Some(inner) = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .map(str::trim)
    {
        let upper = inner.to_uppercase();
        if let Some(rest) = upper.strip_prefix("SCENE:") {
            let clean = rest.trim();
            if !clean.is_empty() {
                return Some((None, format!("INT. {clean}")));
            }
        } else if has_scene_heading_prefix(&upper) {
            return Some((None, inner.to_uppercase()));
        }
    }

    let upper = trimmed.to_uppercase();
    if has_scene_heading_prefix(&upper) {
        return Some((None, trimmed.to_owned()));
    }

    // Check for leading scene number before `INT.` / `EXT.` (e.g. `12A INT. LAB - NIGHT 12A`)
    if let Some((first_tok, rest)) = trimmed.split_once(char::is_whitespace)
        && is_scene_number_token(first_tok)
    {
        let rest_trimmed = rest.trim_start();
        if has_scene_heading_prefix(&rest_trimmed.to_uppercase()) {
            let num = first_tok.trim_matches('.').to_owned();
            let heading = rest_trimmed
                .rsplit_once(char::is_whitespace)
                .filter(|(_, last)| last.trim_matches('.') == num)
                .map_or(rest_trimmed, |(heading, _)| heading.trim_end());
            return Some((Some(num), heading.to_owned()));
        }
    }

    None
}

/// Recovers a scene heading that was run together with following action text in malformed HTML.
/// Use the time in an uppercase slug line as the boundary when the source
/// omitted a paragraph or break before a shot or action.
fn split_scene_heading_action(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    if !has_scene_heading_prefix(&text.to_ascii_uppercase()) {
        return None;
    }

    for (index, _) in text.match_indices(' ') {
        let heading = &text[..index];
        if !is_all_caps_text(heading) {
            break;
        }
        let Some((_, time)) = heading.rsplit_once(['–', '—', '-']) else {
            continue;
        };
        let time = time.split_once(" (").map_or(time, |(time, _)| time).trim();
        if !matches!(
            time,
            "DAY"
                | "NIGHT"
                | "MORNING"
                | "EVENING"
                | "DAWN"
                | "DUSK"
                | "CONTINUOUS"
                | "CONTINUING"
                | "LATER"
                | "MOMENTS LATER"
                | "SAME TIME"
        ) || (heading.contains(" (")
            && !heading.ends_with(')')
            && heading.matches('(').count() > heading.matches(')').count())
        {
            continue;
        }
        let action = &text[index + 1..];
        let first = action.split_whitespace().next()?;
        if (action.contains(':') && is_shot(action))
            || (first.chars().next().is_some_and(char::is_uppercase)
                && first.chars().skip(1).any(char::is_lowercase)
                && action.split_whitespace().count() >= 3
                && action.ends_with(['.', '!', '?', ':', '—', '-', '…']))
        {
            return Some((heading, action));
        }
    }
    None
}

fn has_scene_heading_prefix(upper: &str) -> bool {
    [
        "INT.",
        "EXT.",
        "ITN.",
        "INT ",
        "EXT ",
        "INT/EXT",
        "INT./EXT",
        "EXT/INT",
        "EXT./INT",
        "I/E.",
        "I/E ",
        "E/I.",
        "EST.",
        "INT-",
        "EXT-",
        "INTERIOR ",
        "EXTERIOR ",
        "MONTAGE:",
        "MONTAGE -",
        "SERIES OF SHOTS",
        "FLASHBACK:",
        "FLASHBACK -",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
        || matches!(
            upper,
            "MONTAGE" | "OPENING MONTAGE" | "END MONTAGE" | "END FLASHBACK"
        )
}

fn is_scene_heading(text: &str) -> bool {
    parse_scene_heading(text).is_some()
}

fn is_shot(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.contains('\n')
        || trimmed.chars().count() > 80
        || !is_all_caps_text(trimmed)
    {
        return false;
    }
    // POV may follow its subject, with a lens direction after the label.
    let upper = trimmed.replace(['–', '—'], "-").replace("P.O.V.", "POV");
    if upper
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word == "POV")
        || matches!(
            upper.trim_end_matches([':', '.', ' ', '-']),
            "WIDER"
                | "WIDEN"
                | "WIDEN TO INCLUDE"
                | "RESUME"
                | "REVERSE"
                | "WIDE ON"
                | "CLOSE-ON"
                | "WIDE ANGLE"
                | "LOW ANGLE"
                | "HIGH ANGLE"
                | "EXTREME CLOSE ON"
                | "HIGH ANGLE WIDE SHOT"
        )
    {
        return true;
    }
    [
        "BACK ON ",
        "CLOSE - ",
        "CLOSE-ON ",
        "REVERSE - ",
        "WIDE ON ",
        "HIGH ANGLE ON",
        "LOW ANGLE ON",
        "EXTREME CLOSE ON ",
        "ANGLE:",
        "ANGLE ON",
        "ANGLE -",
        "WIDER ANGLE:",
        "WIDER ANGLE -",
        "WIDER ANGLE ON",
        "WIDE ANGLE:",
        "WIDE ANGLE ON",
        "WIDE ANGLE FROM ",
        "DRAMATIC ANGLE ",
        "ANGLE TO INCLUDE ",
        "WIDEN TO INCLUDE ",
        "PUSH IN ON ",
        "NEW ANGLE:",
        "NEW ANGLE ON",
        "NEW ANGLE -",
        "ANOTHER ANGLE:",
        "ANOTHER ANGLE -",
        "ANOTHER ANGLE ON",
        "REVERSE ANGLE:",
        "REVERSE ANGLE ON",
        "LOW ANGLE:",
        "HIGH ANGLE:",
        "CLOSE UP:",
        "CLOSE UP -",
        "CLOSE UP ON",
        "CLOSE-UP:",
        "CLOSE-UP -",
        "CLOSE-UP ON",
        "CLOSEUP:",
        "CLOSE ON:",
        "CLOSE ON ",
        "CLOSER ON:",
        "CLOSER ON ",
        "EXTREME CLOSE UP:",
        "EXTREME CLOSE-UP:",
        "ECU:",
        "CU:",
        "INSERT:",
        "INSERT -",
        "BACK TO:",
        "BACK TO SCENE",
        "RESUME ",
        "MOVING SHOT:",
        "TRACKING SHOT:",
        "TWO SHOT:",
        "THREE SHOT:",
        "ESTABLISHING SHOT:",
        "WIDE SHOT:",
        "AERIAL SHOT:",
        "SUPER:",
        "SUPERIMPOSE:",
        "CHYRON:",
        "INTERCUT:",
        "INTERCUT WITH:",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
        || upper
            .strip_prefix("WHAT ")
            .is_some_and(|rest| rest.ends_with(" SEES") || rest.ends_with(" SEE"))
        || crate::text::is_screenplay_shot(trimmed)
        || matches!(
            upper.as_str(),
            "BACK TO SCENE"
                | "BACK TO PRESENT"
                | "WIDE SHOT"
                | "TWO SHOT"
                | "NEW ANGLE"
                | "REVERSE ANGLE"
                | "ANOTHER ANGLE"
                | "CLOSER ANGLE"
                | "WIDER ANGLE"
        )
}

fn is_transition(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.contains('\n')
        || trimmed.chars().count() > 60
        || is_scene_heading(trimmed)
        || is_shot(trimmed)
    {
        return false;
    }
    let upper = trimmed.to_ascii_uppercase();
    let mut command = upper
        .trim_start_matches(['-', '–', '—', ' '])
        .trim_end_matches(['.', ':']);
    for prefix in ["THEN ", "AND WE ", "WE "] {
        if let Some(rest) = command.strip_prefix(prefix) {
            command = rest;
            break;
        }
    }
    matches!(
        command,
        "FADE IN"
            | "FADE OUT"
            | "FADEOUT"
            | "BLACKOUT"
            | "BLACK OUT"
            | "WHITEOUT"
            | "WHITE OUT"
            | "TIME CUT"
            | "FLASH INTO"
            | "FLASHCUT"
            | "FLASHCUTS"
            | "FLASH CUT"
            | "FLASH CUTS"
            | "IRIS IN"
            | "IRIS OUT"
            | "FREEZE FRAME"
            | "TITLES UP"
            | "TITLE UP"
            | "CREDITS UP"
    ) || command.split_once(" TO").is_some_and(|(head, tail)| {
        matches!(tail, "" | " BLACK" | " WHITE" | " TITLE" | " TITLES")
            && matches!(
                head,
                "CUT"
                    | "CUT BACK"
                    | "DISSOLVE"
                    | "DISSOLVES"
                    | "WIPE"
                    | "FADE"
                    | "SMASH CUT"
                    | "MATCH CUT"
                    | "JUMP CUT"
                    | "QUICK CUT"
                    | "HARD CUT"
                    | "SUDDEN CUT"
                    | "TIME CUT"
                    | "FLASH CUT"
                    | "SMASH"
                    | "FLASH"
                    | "FLASHBACK"
                    | "FLASH BACK"
                    | "FLASH FORWARD"
                    | "TIME JUMP"
                    | "OVERLAPPING DISSOLVE"
                    | "SLOW DISSOLVE"
                    | "RIPPLE DISSOLVE"
                    | "MATCH DISSOLVE"
                    | "TIME DISSOLVE"
            )
    })
}

fn is_archive_navigation(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("continue on to ")
        || lower.starts_with("go to ")
        || lower.starts_with("read ")
            && [" scene", " draft", " act "]
                .iter()
                .any(|phrase| lower.contains(phrase))
        || lower.starts_with("special thanks to ") && lower.contains("post this")
}

fn is_omitted_scene_marker(text: &str) -> bool {
    text.eq_ignore_ascii_case("omitted")
        || (text.starts_with(|ch: char| ch.is_ascii_digit())
            && text.to_ascii_uppercase().ends_with(" OMITTED")
            && is_all_caps_text(text))
}

fn is_all_caps_text(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
        && text.chars().all(|c| !c.is_alphabetic() || c.is_uppercase())
}

fn is_short_all_caps(text: &str) -> bool {
    text.chars().count() <= 45 && is_all_caps_text(text)
}

fn is_character_cue(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.contains('\n')
        || trimmed.starts_with(['"', '“', '”', '\'', '‘', '’', '(', '['])
        || trimmed.ends_with(['"', '“', '”'])
    {
        return false;
    }
    let name = trimmed.split(['(', '[']).next().unwrap_or(trimmed).trim();
    let mut tail = trimmed[name.len()..].trim_start();
    while let Some(open) = tail.chars().next().filter(|ch| matches!(ch, '(' | '[')) {
        let close = if open == '(' { ')' } else { ']' };
        let Some((_, rest)) = tail.split_once(close) else {
            return false;
        };
        tail = rest.trim_start();
    }
    // Retain the spelling of names such as McKAY and dotted initials.
    let initials = name.strip_suffix('.').is_some_and(|stem| {
        stem.contains('.')
            && stem
                .split('.')
                .all(|part| matches!(part.as_bytes(), [b'A'..=b'Z']))
    });
    let cue_case = is_short_all_caps(name)
        || (name.contains("Mc")
            && name.chars().count() <= 45
            && name.split_whitespace().all(|word| {
                let stem = word.strip_prefix("Mc").unwrap_or(word);
                !stem.is_empty() && stem.chars().all(|c| !c.is_alphabetic() || c.is_uppercase())
            }));
    cue_case
        && tail.trim_matches(['.', '-', '–', '—']).is_empty()
        && (initials || !name.ends_with(['!', '?', '.', ',', ':']))
        && !is_transition(trimmed)
        && !is_scene_heading(trimmed)
        && !is_shot(trimmed)
        && !section_heading(trimmed)
        && !is_omitted_scene_marker(trimmed)
}

fn base_character_name(cue: &str) -> String {
    cue.split(['(', '['])
        .next()
        .unwrap_or(cue)
        .trim()
        .to_uppercase()
}

fn split_inline_character_dialogue<'a>(
    text: &'a str,
    known_characters: &BTreeSet<String>,
) -> Option<(&'a str, &'a str)> {
    let trimmed = text.trim();
    if trimmed.is_empty() || is_character_cue(trimmed) {
        return None;
    }
    if let Some(break_start) = trimmed.to_ascii_lowercase().find(",br>")
        && let (cue, speech) = trimmed.split_at(break_start)
        && is_character_cue(cue)
        && !speech[4..].trim().is_empty()
    {
        return Some((cue, speech[4..].trim_start()));
    }
    if let Some(open) = trimmed.find('(')
        && is_character_cue(trimmed[..open].trim_end())
        && let Some((direction, speech)) = leading_parenthetical(&trimmed[open..])
        && !speech.is_empty()
    {
        let extension = direction
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_uppercase();
        if matches!(
            extension.as_str(),
            "VO" | "V0" | "OS" | "OC" | "CONT" | "CONTD" | "CONTINUED" | "PRELAP" | "ONPHONE"
        ) {
            return Some((trimmed[..open + direction.len()].trim_end(), speech));
        }
    }
    // Check if the line starts with a known character name (or single uppercase word >= 2 chars)
    // followed by a sentence starting with Uppercase + lowercase.
    for known in known_characters {
        if known.len() >= 2
            && let Some(rest) = trimmed.strip_prefix(known.as_str())
            && let Some(after_space) = rest.strip_prefix(' ')
        {
            let after_trimmed = after_space.trim_start();
            let mut chars = after_trimmed.chars();
            if let (Some(c1), Some(c2)) = (chars.next(), chars.next())
                && (c1.is_uppercase() || matches!(c1, '“' | '"' | '\'' | '('))
                && (c2.is_lowercase() || matches!(c2, '.' | ',' | '!' | '?' | '’' | '\''))
            {
                return Some((&trimmed[..known.len()], after_trimmed));
            }
        }
    }
    let (first_word, rest) = trimmed.split_once(' ')?;
    if first_word.len() >= 2
        && first_word.len() <= 20
        && first_word.chars().all(|c| c.is_ascii_uppercase())
        && !matches!(first_word, "INT" | "EXT" | "ANGLE" | "CLOSE" | "THE")
    {
        let rest_trimmed = rest.trim_start();
        let mut chars = rest_trimmed.chars();
        if let (Some(c1), Some(c2)) = (chars.next(), chars.next())
            && c1.is_uppercase()
            && (c2.is_lowercase() || matches!(c2, '.' | ',' | '!' | '?'))
        {
            return Some((first_word, rest_trimmed));
        }
    }
    None
}

fn leading_parenthetical(text: &str) -> Option<(&str, &str)> {
    if !text.starts_with('(') {
        return None;
    }
    let mut depth = 0;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&text[..=index], text[index + 1..].trim_start()));
                }
            }
            _ => {}
        }
    }
    None
}

fn split_colon_speaker_dialogue(text: &str) -> Option<(String, Option<String>, String)> {
    let trimmed = text.trim();
    let (speaker_raw, rest_raw) = trimmed.split_once(':')?;
    let speaker = speaker_raw.trim();
    let rest = rest_raw.trim();
    if speaker.is_empty()
        || rest.is_empty()
        || speaker.chars().count() > 32
        || !is_character_cue(speaker)
    {
        return None;
    }
    let upper_speaker = speaker.to_uppercase();
    if matches!(
        upper_speaker.as_str(),
        "NOTE"
            | "NOTES"
            | "SCENE"
            | "SETTING"
            | "TIME"
            | "PLACE"
            | "AT RISE"
            | "TITLE"
            | "AUTHOR"
            | "WRITTEN BY"
            | "TELEPLAY BY"
            | "SCREENPLAY BY"
            | "STORY BY"
            | "DIRECTED BY"
            | "CREATED BY"
            | "DATE"
            | "DRAFT"
            | "CUT TO"
            | "FADE IN"
            | "DISSOLVE TO"
            | "ANGLE"
            | "CLOSE UP"
            | "CLOSE-UP"
            | "POV"
            | "INSERT"
            | "SUPER"
            | "SFX"
            | "MUSIC"
    ) {
        return None;
    }
    // Require the dialogue after `:` to not be all-caps scene/shot description
    if is_all_caps_text(rest) && rest.len() > 25 {
        return None;
    }
    if let Some(after_open) = rest.strip_prefix('(')
        && let Some((paren_inner, after_close)) = after_open.split_once(')')
    {
        let diag = after_close.trim();
        if !diag.is_empty() {
            return Some((
                speaker.to_owned(),
                Some(format!("({})", paren_inner.trim())),
                diag.to_owned(),
            ));
        }
    }
    Some((speaker.to_owned(), None, rest.to_owned()))
}

fn section_heading(text: &str) -> bool {
    let normalized = text
        .trim()
        .trim_matches(['*', '_', '-', '=', '~'])
        .trim()
        .to_ascii_lowercase();
    let normalized = normalized.trim_matches(['.', '…']).trim();
    matches!(
        normalized,
        "teaser"
            | "cold open"
            | "cold opening"
            | "prologue"
            | "epilogue"
            | "tag"
            | "coda"
            | "act one"
            | "act two"
            | "act three"
            | "act four"
            | "act five"
            | "act six"
            | "act seven"
            | "act eight"
            | "act nine"
            | "act ten"
            | "act i"
            | "act ii"
            | "act iii"
            | "act iv"
            | "act v"
            | "act vi"
            | "act vii"
            | "act viii"
            | "act ix"
            | "act x"
            | "end of teaser"
            | "end teaser"
            | "appendix"
            | "end of appendix"
            | "end of season"
            | "end cold open"
            | "end of cold open"
            | "end of prologue"
            | "end of tag"
            | "end of epilogue"
            | "end of act"
            | "end of show"
            | "end of episode"
            | "credits"
            | "opening credits"
            | "end credits"
            | "closing credits"
            | "main titles"
            | "end titles"
            | "the end"
            | "to be continued"
            | "fin"
    ) || (normalized.starts_with("act ") && normalized.len() <= 24)
        || (normalized.starts_with("end of act ") || normalized.starts_with("end act "))
            && normalized.len() <= 24
        || (normalized.starts_with("part ")
            && normalized.len() <= 16
            && matches!(
                normalized.strip_prefix("part ").unwrap_or_default(),
                "one" | "two" | "three" | "four" | "1" | "2" | "3" | "4" | "i" | "ii" | "iii"
            ))
        || (normalized.starts_with("end of part ") || normalized.starts_with("end part "))
            && normalized.len() <= 24
}

fn is_credit_line(text: &str) -> Option<(String, Option<String>)> {
    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();
    for (prefix, canonical) in [
        ("written & directed by", "Written & Directed by"),
        ("written and directed by", "Written and Directed by"),
        ("written by", "Written by"),
        ("teleplay by", "Teleplay by"),
        ("screenplay by", "Screenplay by"),
        ("story by", "Story by"),
        ("created by", "Created by"),
        ("by", "By"),
    ] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with(':') || prefix != "by" && rest.starts_with(' '))
        {
            let author = trimmed[prefix.len()..]
                .trim()
                .trim_start_matches(':')
                .trim();
            return Some((
                canonical.to_owned(),
                (!author.is_empty()).then(|| author.to_owned()),
            ));
        }
    }
    None
}

fn director_credit(text: &str) -> Option<(String, Option<String>)> {
    let rest = text.to_ascii_lowercase();
    let rest = rest.strip_prefix("directed by")?;
    if !rest.is_empty() && !rest.starts_with([' ', ':']) {
        return None;
    }
    let name = text[text.len() - rest.len()..]
        .trim()
        .trim_start_matches(':')
        .trim();
    Some((
        "Directed by".into(),
        (!name.is_empty()).then(|| name.to_owned()),
    ))
}

fn singing_direction(text: &str) -> bool {
    text.trim_start_matches('(')
        .split(|c: char| !c.is_alphabetic())
        .next()
        .is_some_and(|word| {
            ["sings", "singing", "sung"]
                .iter()
                .any(|v| word.eq_ignore_ascii_case(v))
        })
}

fn is_date_line(text: &str) -> bool {
    let text = text.trim().trim_matches(['(', ')']).trim();
    if text.is_empty() || text.len() > 64 || !text.bytes().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let first = text.split_whitespace().next().unwrap_or_default();
    let numeric_parts: Vec<_> = first.split(['/', '-']).collect();
    if numeric_parts.len() == 3
        && numeric_parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 4 && part.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    let mut words = lower.split_whitespace();
    let month = words.next().unwrap_or_default();
    let month = if month.bytes().all(|c| c.is_ascii_digit()) {
        words.next().unwrap_or_default()
    } else {
        month
    }
    .trim_end_matches('.');
    [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ]
    .iter()
    .any(|m| *m == month || &m[..3] == month)
}

fn clean_date_line(text: &str) -> String {
    let trimmed = text.trim();
    let unwrapped = trimmed
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
        .unwrap_or(trimmed);
    unwrapped.trim().to_owned()
}

fn is_page_break_line(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.contains('\u{000c}')
        || trimmed.eq_ignore_ascii_case("=== page break ===")
        || trimmed.eq_ignore_ascii_case("================ page break ================")
}

fn is_page_header_or_continued(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = trimmed.to_uppercase();
    if matches!(
        upper.as_str(),
        "(CONTINUED)" | "CONTINUED:" | "(MORE)" | "MORE:" | "(CONT'D)"
    ) {
        return true;
    }
    if upper.starts_with("CONTINUED:") && upper.len() <= 20 {
        return true;
    }
    // Standalone page number like `12.` or `- 12 -`
    let stripped = trimmed.trim_matches(['-', '.', ' ']);
    !stripped.is_empty() && stripped.len() <= 4 && stripped.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
