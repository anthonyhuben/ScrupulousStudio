//! Starter documents share the same persisted document and element model.
use crate::{
    Document, DocumentKind, Element, Paragraph, TitlePage, WriterPreferences,
    multi_cam_sitcom_elements,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DocumentTemplate {
    #[default]
    Screenplay,
    MultiCamSitcom,
    Storyboard,
    PitchDeck,
    Novel,
    AcademicWriting,
    FreeForm,
}

impl DocumentTemplate {
    pub const ALL: [Self; 7] = [
        Self::Screenplay,
        Self::MultiCamSitcom,
        Self::Storyboard,
        Self::PitchDeck,
        Self::Novel,
        Self::AcademicWriting,
        Self::FreeForm,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Screenplay => "Screenplay",
            Self::MultiCamSitcom => "Multi-Cam Sitcom",
            Self::Storyboard => "Storyboard",
            Self::PitchDeck => "Pitch Deck",
            Self::Novel => "Novel",
            Self::AcademicWriting => "Academic Writing",
            Self::FreeForm => "Free form",
        }
    }

    pub fn document(self) -> Document {
        match self {
            Self::Screenplay => Document {
                paragraphs: vec![
                    Paragraph::new(1, Element::Shot, "FADE IN:"),
                    Paragraph::new(2, Element::Action, ""),
                ],
                next_id: 3,
                ..Document::default()
            },
            Self::MultiCamSitcom => Document::new_multi_cam_sitcom(),
            Self::Storyboard => Document::new_storyboard(),
            Self::PitchDeck => Document::new_pitch_deck(),
            Self::Novel => Document::new_novel(),
            Self::AcademicWriting => Document::new_academic_writing(),
            Self::FreeForm => Document {
                kind: DocumentKind::FreeForm,
                paragraphs: vec![Paragraph::new(1, Element::General, "")],
                ..Document::default()
            },
        }
    }
}

impl Document {
    pub fn new_multi_cam_sitcom() -> Self {
        let mut act = Paragraph::new(1, Element::General, "");
        act.definition = Some("New Act".into());
        Self {
            writer_preferences: WriterPreferences {
                bold_scene_headings: false,
                underline_scene_headings: true,
                scene_heading_spacing: 1,
                ..WriterPreferences::default()
            },
            element_definitions: multi_cam_sitcom_elements(),
            title_page: TitlePage {
                title: "Untitled Multi-Cam Sitcom".into(),
                credit: "Written by".into(),
                ..TitlePage::default()
            },
            paragraphs: vec![act],
            include_title_page: true,
            page_goal: 50,
            ..Self::default()
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn templates_validate_and_sitcom_format_survives_save_reload() {
        for template in DocumentTemplate::ALL {
            template.document().validate().unwrap();
        }
        let mut document = Document::new_multi_cam_sitcom();
        document
            .paragraphs
            .push(Paragraph::new(2, Element::Action, "A guest enters."));
        document.next_id = 3;
        let saved = serde_json::to_vec(&document).unwrap();
        let loaded: Document = serde_json::from_slice(&saved).unwrap();
        assert_eq!(loaded.kind, DocumentKind::Screenplay);
        assert_eq!(loaded.element_definitions, document.element_definitions);
        assert_eq!(
            loaded.paragraph_text(&loaded.paragraphs[1]),
            "A GUEST ENTERS."
        );
        assert_eq!(loaded.element_name(&loaded.paragraphs[0]), "New Act");
    }
}
