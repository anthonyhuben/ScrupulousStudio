//! Color glyphs extracted from the bundled Noto Color Emoji font.
use crate::{Error, Result};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

const CACHE_LIMIT: usize = 4096;
static PNG_CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<[u8]>>>>> = OnceLock::new();

/// Rasterize one Noto Color Emoji grapheme using its embedded color bitmap.
pub fn png_for_emoji(emoji: &str) -> Result<Option<Arc<[u8]>>> {
    if emoji.is_empty() || emoji.is_ascii() || emoji.len() > 128 {
        return Ok(None);
    }

    let cache = PNG_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache
        .lock()
        .map_err(|_| Error::Invalid("Noto emoji image cache is unavailable".into()))?;
    if let Some(image) = cache.get(emoji) {
        return Ok(image.clone());
    }

    let face = rustybuzz::Face::from_slice(scrupulous_studio_fonts::EMOJI_COLOR, 0)
        .ok_or_else(|| Error::Invalid("Could not load the bundled Noto Color Emoji font".into()))?;
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(emoji);
    let shaped = rustybuzz::shape(&face, &[], buffer);
    let infos = shaped.glyph_infos();
    let image = if infos.len() == 1 && infos[0].glyph_id != 0 {
        face.glyph_raster_image(
            rustybuzz::ttf_parser::GlyphId(infos[0].glyph_id as u16),
            128,
        )
        .filter(|image| image.format == rustybuzz::ttf_parser::RasterImageFormat::PNG)
        .map(|image| Arc::<[u8]>::from(image.data.to_vec()))
    } else {
        None
    };

    if cache.len() >= CACHE_LIMIT {
        cache.clear();
    }
    cache.insert(emoji.to_owned(), image.clone());
    Ok(image)
}
