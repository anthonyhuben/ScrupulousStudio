use super::super::text_utils::is_all_caps;

pub(in crate::pdf_import) fn is_transition(text: &str, min_x: f32) -> bool {
    let text = text.trim();
    let upper = text.to_uppercase();
    let label = upper.trim_end_matches([':', '.', ' ']);
    let punctuated = label.len() != upper.len();
    let all_caps = is_all_caps(text);
    let right_aligned = min_x >= 360.0;

    if (all_caps || punctuated || right_aligned)
        && matches!(
            label,
            "FADE IN"
                | "FADE OUT"
                | "FADE TO BLACK"
                | "FADE TO WHITE"
                | "FADE TO TITLE"
                | "CUT TO BLACK"
                | "SMASH CUT TO BLACK"
                | "SMASH TO BLACK"
                | "BLACKOUT"
                | "BLACK OUT"
                | "INTERCUT"
                | "INTERCUT WITH"
                | "TIME CUT"
                | "JUMP CUT"
                | "CUT BACK"
                | "DISSOLVE"
                | "TITLES UP"
                | "TITLE UP"
                | "CREDITS UP"
                | "FREEZE FRAME"
        )
    {
        return true;
    }

    if label.starts_with("INTERCUT ") && (punctuated || right_aligned) {
        return true;
    }

    // Keep directed cuts such as "We cut back to:" and let a right-hand
    // transition use the writer's own wording. Match TO as a separate word.
    let directed_cut = label.split_whitespace().any(|word| {
        matches!(
            word,
            "CUT" | "CUTTING" | "DISSOLVE" | "FADE" | "SMASH" | "FLASHBACK"
        )
    });
    (label.ends_with(" TO")
        && (right_aligned || upper.ends_with(':') && (directed_cut || all_caps)))
        || (right_aligned
            && text.chars().count() <= 40
            && (upper.ends_with(':') || (all_caps && upper.ends_with('.'))))
}
