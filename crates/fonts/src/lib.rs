//! Bundled variable fonts and their licenses.
#[derive(Clone, Copy)]
pub struct FontFace {
    pub bytes: &'static [u8],
    pub index: u32,
}

const SCREENPLAY: &[u8] =
    include_bytes!("../../../assets/fonts/Scrupulous-Screenplay-VariableFont.otc");
const SCREENPLAY_SANS: &[u8] =
    include_bytes!("../../../assets/fonts/Scrupulous-Screenplay-Sans-VariableFont.otc");
const NOVEL: &[u8] = include_bytes!("../../../assets/fonts/Scrupulous-Novel-VariableFont.otc");
const NOVEL_SANS: &[u8] =
    include_bytes!("../../../assets/fonts/Scrupulous-Novel-Sans-VariableFont.otc");
const ACADEMIC: &[u8] =
    include_bytes!("../../../assets/fonts/Scrupulous-Academic-VariableFont.otc");

// The font build writes upright first and italic second in each collection.
pub const REGULAR: FontFace = FontFace {
    bytes: SCREENPLAY,
    index: 0,
};
pub const ITALIC: FontFace = FontFace {
    bytes: SCREENPLAY,
    index: 1,
};
pub const SANS_REGULAR: FontFace = FontFace {
    bytes: SCREENPLAY_SANS,
    index: 0,
};
pub const SANS_ITALIC: FontFace = FontFace {
    bytes: SCREENPLAY_SANS,
    index: 1,
};

pub const NOVEL_VARIABLE_UPRIGHT: FontFace = FontFace {
    bytes: NOVEL,
    index: 0,
};
pub const NOVEL_VARIABLE_ITALIC: FontFace = FontFace {
    bytes: NOVEL,
    index: 1,
};
pub const NOVEL_SANS_VARIABLE_UPRIGHT: FontFace = FontFace {
    bytes: NOVEL_SANS,
    index: 0,
};
pub const NOVEL_SANS_VARIABLE_ITALIC: FontFace = FontFace {
    bytes: NOVEL_SANS,
    index: 1,
};
pub const ACADEMIC_VARIABLE_UPRIGHT: FontFace = FontFace {
    bytes: ACADEMIC,
    index: 0,
};
pub const ACADEMIC_VARIABLE_ITALIC: FontFace = FontFace {
    bytes: ACADEMIC,
    index: 1,
};

pub const LICENSE: &str = include_str!("../../../assets/fonts/OFL-Scrupulous.txt");
pub const EMOJI_COLOR: &[u8] = include_bytes!("../../../assets/emoji/NotoColorEmoji-2.057.ttf");
pub const EMOJI_COLOR_LICENSE: &str = include_str!("../../../assets/emoji/OFL-1.1.txt");
pub const EMOJI_METADATA_LICENSE: &str =
    include_str!("../../../assets/emoji/emoji-metadata-APACHE-2.0.txt");
pub fn unsupported(text: &str) -> Option<char> {
    unsupported_in(REGULAR, text)
}

pub fn unsupported_sans(text: &str) -> Option<char> {
    unsupported_in(SANS_REGULAR, text)
}

pub fn unsupported_novel(text: &str) -> Option<char> {
    unsupported_in(NOVEL_VARIABLE_UPRIGHT, text)
}

pub fn unsupported_academic(text: &str) -> Option<char> {
    unsupported_in(ACADEMIC_VARIABLE_UPRIGHT, text)
}

pub fn unsupported_novel_sans(text: &str) -> Option<char> {
    unsupported_in(NOVEL_SANS_VARIABLE_UPRIGHT, text)
}

fn unsupported_in(font: FontFace, text: &str) -> Option<char> {
    let face = ttf_parser::Face::parse(font.bytes, font.index).ok()?;
    text.chars()
        .find(|c| !c.is_whitespace() && face.glyph_index(*c).is_none())
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn supplied_sans_faces_have_the_correct_family_and_styles() {
        let weight_axis = ttf_parser::Tag::from_bytes(b"wght");
        for (font, italic) in [(SANS_REGULAR, false), (SANS_ITALIC, true)] {
            let mut face = ttf_parser::Face::parse(font.bytes, font.index).unwrap();
            assert!(
                face.names()
                    .into_iter()
                    .filter(|name| name.name_id == 1)
                    .filter_map(|name| name.to_string())
                    .any(|name| name == "Scrupulous-Screenplay-Sans")
            );
            assert_eq!(face.is_italic(), italic);
            assert!(face.is_monospaced());
            let axis = face
                .variation_axes()
                .into_iter()
                .find(|axis| axis.tag == weight_axis)
                .unwrap();
            assert_eq!(
                (axis.min_value, axis.def_value, axis.max_value),
                (400.0, 400.0, 700.0)
            );
            let glyph = face.glyph_index('O').unwrap();
            let regular = face.glyph_bounding_box(glyph).unwrap();
            let advance = face.glyph_hor_advance(glyph).unwrap();
            assert_eq!(face.set_variation(weight_axis, 700.0), Some(()));
            assert!(face.glyph_bounding_box(glyph).unwrap().width() > regular.width());
            assert_eq!(face.glyph_hor_advance(glyph), Some(advance));
        }
        assert!(LICENSE.contains("SIL OPEN FONT LICENSE Version 1.1"));
    }
    #[test]
    fn supplied_fonts_have_screenplay_metrics_and_weight_axis() {
        for font in [REGULAR, ITALIC] {
            let f = ttf_parser::Face::parse(font.bytes, font.index).unwrap();
            eprintln!(
                "{}",
                f.names()
                    .into_iter()
                    .filter(|n| [0, 1, 8, 13, 14].contains(&n.name_id))
                    .filter_map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            eprintln!(
                "axes: {:?}",
                f.variation_axes().into_iter().collect::<Vec<_>>()
            );
            let g = f.glyph_index('M').unwrap();
            let advance = f.glyph_hor_advance(g).unwrap() as f32 / f.units_per_em() as f32 * 12.0;
            assert!((advance - 7.2).abs() < 0.02);
            assert!(
                f.variation_axes()
                    .into_iter()
                    .any(|a| a.tag == ttf_parser::Tag::from_bytes(b"wght"))
            );
        }
    }
    #[test]
    fn supplied_novel_fonts_have_the_correct_designs_and_weight_axis() {
        let weight = ttf_parser::Tag::from_bytes(b"wght");
        for (upright, italic, family) in [
            (
                NOVEL_VARIABLE_UPRIGHT,
                NOVEL_VARIABLE_ITALIC,
                "Scrupulous-Novel",
            ),
            (
                NOVEL_SANS_VARIABLE_UPRIGHT,
                NOVEL_SANS_VARIABLE_ITALIC,
                "Scrupulous-Novel-Sans",
            ),
        ] {
            for (font, italic) in [(upright, false), (italic, true)] {
                let mut face = ttf_parser::Face::parse(font.bytes, font.index).unwrap();
                assert!(
                    face.names()
                        .into_iter()
                        .filter(|name| name.name_id == 1)
                        .filter_map(|name| name.to_string())
                        .any(|name| name == family)
                );
                assert_eq!(face.is_italic(), italic);
                assert!(!face.is_monospaced());
                let axes: Vec<_> = face.variation_axes().into_iter().collect();
                assert_eq!(axes.len(), 1);
                let axis = axes[0];
                assert_eq!(axis.tag, weight);
                assert_eq!(
                    (axis.min_value, axis.def_value, axis.max_value),
                    (400.0, 400.0, 700.0)
                );

                let glyph = face.glyph_index('n').unwrap();
                let advances = [400.0, 550.0, 700.0].map(|coordinate| {
                    assert_eq!(face.set_variation(weight, coordinate), Some(()));
                    face.glyph_hor_advance(glyph).unwrap()
                });
                assert!(advances[0] < advances[1] && advances[1] < advances[2]);
            }
        }
        assert!(LICENSE.contains("Reserved Font Name Libron"));
    }
}
