use super::super::super::model::TextToken;
use super::super::super::screenplay::is_scene_number_token;

pub(in crate::pdf_import) fn is_margin_noise_token(t: &TextToken, page_height: f32) -> bool {
    // Header and footer zones should not have individual tokens stripped by margin noise filters;
    // they are evaluated as full lines by `is_page_header_or_noise`.
    if t.y < 75.0 || t.y > page_height - 67.0 {
        return false;
    }

    let text = t.text.trim();
    if t.x >= 470.0 {
        // Lone asterisk(s) or asterisk with whitespace
        if text.chars().all(|c| c == '*' || c.is_ascii_whitespace()) {
            return true;
        }
        // Scene number with asterisk(s), e.g. "9 *", "11 *", "12 *", "18F *"
        if let Some((first, rest)) = text.split_once(char::is_whitespace)
            && is_scene_number_token(first)
            && rest.chars().all(|c| c == '*' || c.is_ascii_whitespace())
        {
            return true;
        }
        // Lone scene number in far right margin (e.g. repeated scene number "12" at x >= 500)
        if t.x >= 500.0 && is_scene_number_token(text) {
            return true;
        }
    }
    false
}
