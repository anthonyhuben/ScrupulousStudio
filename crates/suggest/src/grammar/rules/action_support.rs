pub(super) fn is_within_double_quotes(text: &str, byte_pos: usize) -> bool {
    let mut in_straight_quote = false;
    let mut in_curly_quote = false;
    for (index, character) in text.char_indices() {
        if index >= byte_pos {
            break;
        }
        match character {
            '"' => in_straight_quote = !in_straight_quote,
            '“' => in_curly_quote = true,
            '”' => in_curly_quote = false,
            _ => {}
        }
    }
    in_straight_quote || in_curly_quote
}
