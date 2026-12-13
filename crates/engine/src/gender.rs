pub use scrupulous_studio_analysis::gender::{analyze, detect};
use scrupulous_studio_doc::{Document, Element, Gender, character_name};

pub(crate) fn assign(doc: &mut Document, name: &str, gender: Option<Gender>) -> crate::Result<()> {
    let name = character_name(name);
    if name.is_empty()
        || !doc
            .paragraphs
            .iter()
            .any(|p| p.kind == Element::Character && character_name(&p.text) == name)
    {
        return Err(crate::Error::Invalid(
            "Choose a character in this screenplay.".into(),
        ));
    }
    if let Some(gender) = gender {
        doc.character_genders.insert(name, gender);
    } else {
        doc.character_genders.remove(&name);
    }
    Ok(())
}
