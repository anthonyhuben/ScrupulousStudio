pub(in crate::pdf_import) fn is_all_caps(line: &str) -> bool {
    let has_letters = line.chars().any(|c| c.is_alphabetic());
    has_letters && line.chars().all(|c| !c.is_alphabetic() || c.is_uppercase())
}
