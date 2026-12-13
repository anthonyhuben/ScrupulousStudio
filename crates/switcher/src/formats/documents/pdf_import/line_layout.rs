mod grouping;
mod page_filtering;

pub(in crate::pdf_import) use grouping::*;
pub(in crate::pdf_import) use page_filtering::*;

pub(in crate::pdf_import) fn normalize_import_text(text: &str) -> String {
    let normalized = normalize_scene_heading_prefix(text);
    normalize_scene_heading_case(&normalized)
}

fn normalize_scene_heading_prefix(text: &str) -> String {
    let leading_bytes = text.len() - text.trim_start().len();
    let trimmed = &text[leading_bytes..];
    let mut start = leading_bytes;
    let first_end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    if trimmed[..first_end]
        .chars()
        .all(|character| character.is_ascii_digit())
    {
        start += first_end;
        start += text[start..].len() - text[start..].trim_start().len();
    }
    let end = text[start..]
        .find(char::is_whitespace)
        .map(|offset| start + offset)
        .unwrap_or(text.len());
    let heading_prefix = text[start..end].trim_end_matches('.').to_ascii_uppercase();
    let compact_prefix = heading_prefix
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>();
    let normalized_prefix = match compact_prefix.as_str() {
        "INT" => Some("INT."),
        "EXT" => Some("EXT."),
        "INTEXT" => Some("INT./EXT."),
        _ => None,
    };
    if let Some(normalized_prefix) = normalized_prefix {
        let mut normalized = String::with_capacity(text.len());
        normalized.push_str(&text[..start]);
        normalized.push_str(normalized_prefix);
        normalized.push_str(&text[end..]);
        normalized
    } else {
        text.to_owned()
    }
}

fn normalize_scene_heading_case(text: &str) -> String {
    let leading_bytes = text.len() - text.trim_start().len();
    let trimmed = &text[leading_bytes..];
    let mut start = leading_bytes;
    let first_end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    if trimmed[..first_end]
        .chars()
        .all(|character| character.is_ascii_digit())
    {
        start += first_end;
        start += text[start..].len() - text[start..].trim_start().len();
    }

    let heading = text[start..].to_uppercase();
    if super::screenplay::has_scene_heading_prefix(&heading) {
        text.to_uppercase()
    } else {
        text.to_owned()
    }
}
