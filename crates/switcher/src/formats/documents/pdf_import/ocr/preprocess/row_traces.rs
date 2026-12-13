//! Keep shallow, detached carbon-copy traces out of recognition regions.
//! Pixels are retained; printed punctuation at the text baseline remains in its region.
pub(super) fn clean_segments(
    segments: Vec<(u32, u32)>,
    counts: &[u32],
    tops: &[u32],
    bottoms: &[u32],
    y_sums: &[u64],
    strokes: (&[u32], &[u32]),
    scale: f32,
) -> Vec<(u32, u32)> {
    let (stroke_tops, stroke_bottoms) = strokes;
    let letter = |x: usize| stroke_bottoms[x].saturating_sub(stroke_tops[x]) as f32 >= scale * 4.5;
    let bounds = |left: u32, right: u32| {
        let mut top = u32::MAX;
        let mut bottom = 0;
        for x in left..=right {
            if counts[x as usize] > 0 {
                top = top.min(tops[x as usize]);
                bottom = bottom.max(bottoms[x as usize]);
            }
        }
        (top < bottom).then_some((top, bottom))
    };
    let mut text_top = u32::MAX;
    let mut text_bottom = 0;
    for x in 0..counts.len() {
        if letter(x) {
            text_top = text_top.min(stroke_tops[x]);
            text_bottom = text_bottom.max(stroke_bottoms[x]);
        }
    }
    if text_bottom <= text_top {
        return segments;
    }
    let detached_trace =
        |left: u32, right: u32, top: u32, bottom: u32, text_top: u32, text_bottom: u32| {
            let height = (text_bottom - text_top) as f32;
            let columns = &counts[left as usize..=right as usize];
            let occupied = columns.iter().filter(|&&count| count > 0).count().max(1) as f32;
            let ink = columns.iter().sum::<u32>().max(1) as f32;
            let mean_y = y_sums[left as usize..=right as usize].iter().sum::<u64>() as f32 / ink;
            ((bottom - top) as f32 <= height * 0.4
                && bottom as f32 <= text_top as f32 + height * 0.45)
                || ((bottom - top) as f32 <= height * 0.4
                    && top as f32 >= text_bottom as f32 + scale * 1.5)
                || ((right - left) as f32 >= scale * 14.0
                    && ink / occupied <= scale * 2.2
                    && (mean_y <= text_top as f32 + height * 0.45
                        || mean_y >= text_bottom as f32 + scale * 1.5))
        };
    segments
        .into_iter()
        .filter_map(|(mut left, right)| {
            let first_letter = (left..=right).find(|&x| letter(x as usize));
            let Some(first_letter) = first_letter else {
                // A punctuation-only row has no tall anchor and was returned above.
                // Here another region on this same baseline supplies the anchor.
                return bounds(left, right).and_then(|(top, bottom)| {
                    (!detached_trace(left, right, top, bottom, text_top, text_bottom))
                        .then_some((left, right))
                });
            };
            let mut text_left = first_letter;
            let mut gap = 0;
            for x in (left..first_letter).rev() {
                if counts[x as usize] > 0 {
                    text_left = x;
                    gap = 0;
                } else {
                    gap += 1;
                    if gap as f32 > scale * 2.0 {
                        break;
                    }
                }
            }
            let mut glyph_top = u32::MAX;
            let mut glyph_bottom = 0;
            for x in text_left..=right {
                if letter(x as usize) {
                    glyph_top = glyph_top.min(stroke_tops[x as usize]);
                    glyph_bottom = glyph_bottom.max(stroke_bottoms[x as usize]);
                }
            }
            if (text_left - left) as f32 >= scale * 14.0
                && let Some((top, bottom)) = bounds(left, text_left - 1)
                && detached_trace(left, text_left - 1, top, bottom, glyph_top, glyph_bottom)
            {
                left = text_left;
            }
            Some((left, right))
        })
        .collect()
}
