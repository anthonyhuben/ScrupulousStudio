//! Bounded scan cleanup before text detection. Coordinates stay in the cleaned reading frame.
use image::{GrayImage, Luma};
mod row_traces;

/// Blank compact, dark components that sit well outside the printed text area. Scanned
/// screenplay pages often have binder punches that the OCR detector interprets as letters.
/// A second shape check handles clipped punch-hole crescents: unlike a full hole, these are
/// wide, shallow arcs near the paper edge and fail the nearly-round component test.
pub(super) fn remove_margin_punch_holes(image: &mut GrayImage, page_height: f32) -> usize {
    if image.width() == 0 || image.height() == 0 || !page_height.is_finite() || page_height <= 0.0 {
        return 0;
    }
    let scale = image.height() as f32 / page_height;
    if !scale.is_finite() || scale < 1.0 {
        return 0;
    }
    let width = image.width();
    let height = image.height();
    let max_dimension = width.max(height) as f32;
    let min_side = (scale * 11.0).ceil().max(12.0).min(max_dimension) as u32;
    let max_side = (scale * 64.0)
        .ceil()
        .max(min_side as f32)
        .min(max_dimension) as u32;
    let min_area = (u64::from(min_side) * u64::from(min_side) * 35 / 100) as usize;
    let arc_min_width = (scale * 12.0).ceil().max(8.0) as u32;
    let arc_min_height = (scale * 4.0).ceil().max(4.0) as u32;
    let arc_max_width = (scale * 40.0).ceil().max(arc_min_width as f32) as u32;
    let arc_max_height = (scale * 28.0).ceil().max(arc_min_height as f32) as u32;
    let arc_min_pixels = (f64::from(scale) * f64::from(scale) * 8.0).ceil().max(8.0) as usize;
    let max_component_pixels = 24_000;
    let y0 = height * 5 / 100;
    let y1 = height * 95 / 100;
    // The printed body usually ends near 88% of page width, while binder holes can
    // straddle the 94% edge. Include enough margin to measure the whole component.
    let margins = [(0, width * 10 / 100), (width * 90 / 100, width)];
    let mut seen = vec![false; image.as_raw().len()];
    let mut pending = Vec::new();
    let mut component = Vec::new();
    let mut removed = 0;

    for (margin_left, margin_right) in margins {
        if margin_right <= margin_left {
            continue;
        }
        for y in y0..y1 {
            for x in margin_left..margin_right {
                let start = y as usize * width as usize + x as usize;
                if seen[start] || image.as_raw()[start] >= 96 {
                    continue;
                }
                seen[start] = true;
                pending.push(start);
                component.clear();
                let (mut left, mut right, mut top, mut bottom) = (x, x, y, y);
                let mut pixel_count = 0_usize;
                let mut over_limit = false;
                while let Some(index) = pending.pop() {
                    let px = (index % width as usize) as u32;
                    let py = (index / width as usize) as u32;
                    pixel_count += 1;
                    if pixel_count <= max_component_pixels {
                        component.push(index);
                    } else {
                        over_limit = true;
                    }
                    left = left.min(px);
                    right = right.max(px);
                    top = top.min(py);
                    bottom = bottom.max(py);
                    for ny in py.saturating_sub(1)..=(py + 1).min(y1 - 1) {
                        for nx in
                            px.saturating_sub(1).max(margin_left)..=(px + 1).min(margin_right - 1)
                        {
                            let neighbor = ny as usize * width as usize + nx as usize;
                            if !seen[neighbor] && image.as_raw()[neighbor] < 96 {
                                seen[neighbor] = true;
                                pending.push(neighbor);
                            }
                        }
                    }
                }

                let box_width = right - left + 1;
                let box_height = bottom - top + 1;
                let box_area = u64::from(box_width) * u64::from(box_height);
                let aspect = box_width as f32 / box_height as f32;
                let safely_inside_margin = left > margin_left + min_side / 2
                    && right + min_side / 2 < margin_right
                    && top > y0 + min_side / 2
                    && bottom + min_side / 2 < y1;
                let in_outer_edge_strip = if margin_left == 0 {
                    // Some photocopies put the clipped arc slightly farther from the
                    // trim edge than modern scans. Keep this limit before the first
                    // screenplay text column (usually around 11% of page width).
                    left <= width * 8 / 100 && right <= width * 10 / 100
                } else {
                    left >= width * 92 / 100 && right >= width * 90 / 100
                };
                let is_clipped_punch_arc = in_outer_edge_strip
                    && top > y0 + arc_min_height
                    && bottom + arc_min_height < y1
                    && box_width >= arc_min_width
                    && box_height >= arc_min_height
                    && box_width <= arc_max_width
                    && box_height <= arc_max_height
                    && (1.1..=4.0).contains(&aspect)
                    && box_area > 0
                    && pixel_count >= arc_min_pixels
                    && pixel_count as f32 / box_area as f32 >= 0.12;
                let is_full_punch_hole = safely_inside_margin
                    && box_width >= min_side
                    && box_height >= min_side
                    && box_width <= max_side
                    && box_height <= max_side
                    && box_area > 0
                    && pixel_count >= min_area
                    && pixel_count as f32 / box_area as f32 >= 0.55
                    && (0.68..=1.47).contains(&aspect);
                if !over_limit && (is_full_punch_hole || is_clipped_punch_arc) {
                    if is_clipped_punch_arc {
                        // Clear the faint antialiased ring around an open punch arc too;
                        // whitening only thresholded ink leaves a pale crescent for OCR.
                        let padding = (scale * 1.0).ceil().max(1.0) as u32;
                        let clear_left = left.saturating_sub(padding);
                        let clear_right = (right + padding).min(width - 1);
                        let clear_top = top.saturating_sub(padding);
                        let clear_bottom = (bottom + padding).min(height - 1);
                        for y in clear_top..=clear_bottom {
                            for x in clear_left..=clear_right {
                                image.put_pixel(x, y, Luma([255]));
                            }
                        }
                    } else {
                        for index in &component {
                            image.as_mut()[*index] = 255;
                        }
                    }
                    removed += 1;
                }
            }
        }
    }
    removed
}

/// Remove isolated scanner dust smaller than a printed punctuation stroke. Work before
/// deskew can enlarge a two-pixel speck into a recognisable colon, quote or hyphen. The
/// threshold follows physical resolution; low-resolution punctuation is left untouched.
pub(super) fn remove_specks(image: &mut GrayImage, page_height: f32) {
    let scale = image.height() as f32 / page_height;
    if !scale.is_finite() || scale < 3.0 {
        return;
    }
    let maximum = (scale * scale * 0.4).floor().clamp(1.0, 12.0) as usize;
    let width = image.width() as usize;
    let height = image.height() as usize;
    let mut seen = vec![false; image.as_raw().len()];
    let mut pending = Vec::new();
    let mut small = Vec::with_capacity(maximum + 1);
    for start in 0..seen.len() {
        if seen[start] || image.as_raw()[start] >= 160 {
            continue;
        }
        seen[start] = true;
        pending.push(start);
        small.clear();
        let mut count = 0;
        while let Some(index) = pending.pop() {
            count += 1;
            if count <= maximum {
                small.push(index);
            }
            let (x, y) = (index % width, index / width);
            for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let neighbour = ny * width + nx;
                    if !seen[neighbour] && image.as_raw()[neighbour] < 160 {
                        seen[neighbour] = true;
                        pending.push(neighbour);
                    }
                }
            }
        }
        if count <= maximum {
            for &index in &small {
                image.as_mut()[index] = 255;
            }
        }
    }
}

/// Stretch faded scans without letting a few black specks or a dark scanner border set the
/// range. Invert negative scans, but do not threshold away antialiased character edges.
pub(super) fn improve_contrast(image: &mut GrayImage) {
    let mut histogram = [0_u64; 256];
    for value in image.as_raw() {
        histogram[*value as usize] += 1;
    }
    if histogram[..128].iter().sum::<u64>() > histogram[128..].iter().sum::<u64>() {
        for value in image.as_mut() {
            *value = 255 - *value;
        }
        histogram.reverse();
    }
    let tail = image.as_raw().len() as u64 / 100;
    let percentile = |reverse: bool| {
        let mut cumulative = 0_u64;
        for index in 0..256 {
            let value = if reverse { 255 - index } else { index };
            cumulative += histogram[value];
            if cumulative > tail {
                return value as u8;
            }
        }
        if reverse { 255 } else { 0 }
    };
    let low = percentile(false);
    let high = percentile(true);
    if high <= low.saturating_add(16) {
        return;
    }
    let range = u16::from(high - low);
    for value in image.as_mut() {
        *value = (u16::from(value.saturating_sub(low)) * 255 / range).min(255) as u8;
    }
}

/// Estimate small scanner skew from horizontal ink projections. Work on a thumbnail and
/// sample at most 60,000 ink points; photographs, blank sheets and borders cannot trigger
/// an expensive full-resolution angle search. The same estimate works upside down.
pub(super) fn skew_angle(image: &GrayImage) -> f32 {
    if image.width() < 80 || image.height() < 80 {
        return 0.0;
    }
    let thumb = image::imageops::thumbnail(image, 900, 1_200);
    let mut points = Vec::new();
    let x_margin = thumb.width() / 25;
    let y_margin = thumb.height() / 25;
    // Sampling alternate rows artificially doubles the unrotated projection peaks:
    // those points all start on the same parity. Subsample columns only.
    for y in y_margin..thumb.height() - y_margin {
        for x in (x_margin..thumb.width() - x_margin).step_by(4) {
            if thumb.get_pixel(x, y)[0] < 150 {
                points.push((x as f32 - thumb.width() as f32 / 2.0, y as f32));
                if points.len() > 60_000 {
                    return 0.0;
                }
            }
        }
    }
    if points.len() < 100 {
        return 0.0;
    }
    let mut projection = vec![0_u32; thumb.height() as usize + 200];
    let mut score = |degrees: f32| {
        projection.fill(0);
        let slope = degrees.to_radians().tan();
        for &(x, y) in &points {
            let row = (y - x * slope + 100.0).round().max(0.0) as usize;
            if let Some(count) = projection.get_mut(row) {
                *count += 1;
            }
        }
        projection.iter().map(|&n| u64::from(n).pow(2)).sum::<u64>()
    };
    let upright = score(0.0);
    let mut best = (0.0, upright);
    for step in -12..=12 {
        let angle = step as f32 * 0.5;
        let candidate = score(angle);
        if candidate > best.1 {
            best = (angle, candidate);
        }
    }
    let coarse = best.0;
    for step in -4..=4 {
        let angle = coarse + step as f32 * 0.1;
        let candidate = score(angle);
        if candidate > best.1 {
            best = (angle, candidate);
        }
    }
    // Avoid resampling an already straight page, especially a sparse title page.
    if best.0.abs() < 0.3 || best.1 < upright.saturating_mul(115) / 100 {
        0.0
    } else {
        best.0
    }
}

/// Rotate clockwise around the page centre, filling uncovered pixels with paper white.
/// Deskew is limited to a few degrees; preserving the canvas also preserves screenplay
/// margins and physical point sizes. Bilinear sampling retains faint character strokes.
pub(super) fn rotate_gray(image: &GrayImage, degrees: f32) -> GrayImage {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let cx = (image.width() as f32 - 1.0) / 2.0;
    let cy = (image.height() as f32 - 1.0) / 2.0;
    GrayImage::from_fn(image.width(), image.height(), |x, y| {
        let dx = x as f32 - cx;
        let dy = y as f32 - cy;
        let sx = cos * dx + sin * dy + cx;
        let sy = -sin * dx + cos * dy + cy;
        if sx < 0.0 || sy < 0.0 || sx > cx * 2.0 || sy > cy * 2.0 {
            Luma([255])
        } else {
            Luma([super::sample_gray(image, sx, sy)])
        }
    })
}

/// Locate separate printed rows before recognition. Old typewriter scans often make the
/// neural word detector join vertically adjacent words; reading their pixels as one line
/// then interleaves two sentences. Ink projections keep those rows separate.
pub(super) fn text_rows(image: &GrayImage, page_height: f32) -> Vec<[u32; 4]> {
    let scale = image.height() as f32 / page_height;
    let left = image.width() * 9 / 100;
    // Revision asterisks occupy a narrow right-margin column. They must not bridge the
    // white space between a cue and its dialogue in the vertical ink projection.
    let body_right = image.width() * 90 / 100;
    let right = image.width() * 98 / 100;
    let projection_right = image.width() * 88 / 100;
    let top = image.height() / 50;
    let bottom = image.height() * 98 / 100;
    let threshold = (image.width() / 400).max(3) as usize;
    let gap = 0_u32;
    let mut ink_rows = vec![0_usize; image.height() as usize];
    let mut ink_columns = vec![(u32::MAX, 0_u32, 0_u64); image.height() as usize];
    for y in top..bottom {
        let row_start = y as usize * image.width() as usize;
        let Some(row) = image
            .as_raw()
            .get(row_start + left as usize..row_start + projection_right as usize)
        else {
            continue;
        };
        for (offset, &value) in row.iter().enumerate() {
            if value < 160 {
                let x = left + offset as u32;
                ink_rows[y as usize] += 1;
                let (first, last, total) = &mut ink_columns[y as usize];
                *first = (*first).min(x);
                *last = x;
                *total += u64::from(x);
            }
        }
    }
    let mut bands: Vec<(u32, u32)> = Vec::new();
    let radius = (scale * 5.0).round().max(1.0) as usize;
    for y in top..bottom {
        let index = y as usize;
        let local_peak = ink_rows
            .get(index.saturating_sub(radius)..(index + radius + 1).min(ink_rows.len()))
            .unwrap_or_default()
            .iter()
            .copied()
            .max()
            .unwrap_or(0);
        if ink_rows[index] < threshold.max(local_peak / 16) {
            continue;
        }
        if let Some((_, end)) = bands.last_mut()
            && y <= end.saturating_add(gap + 1)
        {
            *end = y;
        } else {
            bands.push((y, y));
        }
    }
    let horizontal = bands
        .iter()
        .map(|&(top, bottom)| {
            let (mut first, mut last, mut sum, mut count) = (u32::MAX, 0_u32, 0_u64, 0_usize);
            for y in top..=bottom {
                let (left, right, total) = ink_columns[y as usize];
                first = first.min(left);
                last = last.max(right);
                sum += total;
                count += ink_rows[y as usize];
            }
            (first, last, sum as f32 / count.max(1) as f32)
        })
        .collect::<Vec<_>>();
    let bands = repair_row_bands(bands, &ink_rows, scale, &horizontal);
    let mut boxes = Vec::new();
    for (top, bottom) in bands {
        let height = bottom - top + 1;
        if height < (scale * 2.0).max(2.0) as u32 || height as f32 > scale * 22.0 {
            continue;
        }
        let mut columns = vec![0_u32; image.width() as usize];
        let mut column_tops = vec![u32::MAX; image.width() as usize];
        let mut column_bottoms = vec![0; image.width() as usize];
        let mut column_y_sums = vec![0_u64; image.width() as usize];
        let mut stroke_tops = vec![u32::MAX; image.width() as usize];
        let mut stroke_bottoms = vec![0; image.width() as usize];
        for x in left..right {
            let mut run = 0;
            let mut longest = 0;
            for y in top..=bottom {
                if image.get_pixel(x, y)[0] < 160 {
                    columns[x as usize] += 1;
                    column_tops[x as usize] = column_tops[x as usize].min(y);
                    column_bottoms[x as usize] = y + 1;
                    column_y_sums[x as usize] += u64::from(y);
                    run += 1;
                    if run > longest {
                        longest = run;
                        stroke_tops[x as usize] = y + 1 - run;
                        stroke_bottoms[x as usize] = y + 1;
                    }
                } else {
                    run = 0;
                }
            }
        }
        let mut segments: Vec<(u32, u32)> = Vec::new();
        let word_gap = (scale * 28.0).round().max(8.0) as u32;
        for x in left..right {
            if columns[x as usize] < 2 {
                continue;
            }
            if let Some((_, end)) = segments.last_mut()
                && x <= end.saturating_add(word_gap)
            {
                *end = x;
            } else {
                segments.push((x, x));
            }
        }
        let segments = row_traces::clean_segments(
            segments,
            &columns,
            &column_tops,
            &column_bottoms,
            &column_y_sums,
            (&stroke_tops, &stroke_bottoms),
            scale,
        );
        for (x0, x1) in segments {
            let margin_label = (x1 - x0) as f32 <= scale * 24.0
                && (x0..=x1).any(|x| {
                    columns[x as usize] as f32 >= scale * 3.5
                        && column_bottoms[x as usize].saturating_sub(column_tops[x as usize]) as f32
                            >= scale * 4.5
                })
                && ![
                    top.saturating_sub((scale * 3.0) as u32),
                    (bottom + (scale * 3.0) as u32).min(image.height() - 1),
                ]
                .iter()
                .any(|&y| image.get_pixel((x0 + x1) / 2, y)[0] < 160);
            if x0 >= body_right && !margin_label {
                continue;
            }
            // Right-aligned effects such as FREEZE FRAME can extend beyond the
            // narration/revision boundary. Isolated margin marks cannot qualify.
            let x1 = if x0 >= body_right
                || (margin_label && x0 >= image.width() * 70 / 100)
                || (x0 >= image.width() * 70 / 100 && (x1 - x0) as f32 >= scale * 18.0)
            {
                x1
            } else {
                x1.min(body_right - 1)
            };
            let ink = columns
                .get(x0 as usize..=x1 as usize)
                .unwrap_or_default()
                .iter()
                .sum::<u32>();
            if ink < (scale * scale * 3.0).max(8.0) as u32 {
                continue;
            }
            // A small paper margin around the ink avoids clipping serifs and parentheses.
            let pad = scale.round().max(1.0) as u32;
            let y_pad = pad;
            boxes.push([
                x0.saturating_sub(pad),
                top.saturating_sub(y_pad),
                (x1 + pad + 1).min(image.width()),
                (bottom + y_pad + 1).min(image.height()),
            ]);
            if boxes.len() > 256 {
                return Vec::new();
            }
        }
    }
    boxes
}

/// A projection can briefly dip inside a faint glyph, or stay above the dust threshold
/// between two underlined rows. Infer the normal ink height from the page before deciding
/// whether a band is a fragment or contains more than one line. This changes rectangles,
/// never the printed pixels (in particular, it does not erase underlines or punctuation).
fn repair_row_bands(
    bands: Vec<(u32, u32)>,
    projection: &[usize],
    scale: f32,
    horizontal: &[(u32, u32, f32)],
) -> Vec<(u32, u32)> {
    let mut heights = bands
        .iter()
        .map(|&(top, bottom)| bottom - top + 1)
        .filter(|&height| (scale * 4.0..=scale * 12.0).contains(&(height as f32)))
        .collect::<Vec<_>>();
    if heights.len() < 8 {
        return bands;
    }
    heights.sort_unstable();
    // Do not infer a whole glyph's height from the middle stroke alone. On clean
    // monospace scans, ascenders and descenders can each form tiny separate bands.
    let normal = heights[heights.len() / 2].max((scale * 7.0).round() as u32);
    let anchors = bands
        .iter()
        .enumerate()
        .filter(|(_, (top, bottom))| bottom - top + 1 >= normal * 60 / 100)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let mut merged = bands.clone();
    let mut absorbed = vec![false; bands.len()];
    for (index, &(top, bottom)) in bands.iter().enumerate() {
        let position = anchors.partition_point(|&anchor| anchor < index);
        if anchors.get(position) == Some(&index) {
            continue;
        }
        // Attach a detached top to the following row when it is closer. Greedily attaching
        // it to the preceding cue introduces the next line's letters into the speaker name.
        let neighbors = [
            position.checked_sub(1).and_then(|i| anchors.get(i)),
            anchors.get(position),
        ];
        let owner = neighbors
            .into_iter()
            .flatten()
            .filter_map(|&anchor| {
                // Descenders from left-aligned dialogue cannot belong to a narrower,
                // indented direction below it, even when their vertical gap is smaller.
                let (_, _, center) = horizontal.get(index)?;
                let (left, right, _) = horizontal.get(anchor)?;
                if *center < *left as f32 - scale * 2.0 || *center > *right as f32 + scale * 2.0 {
                    return None;
                }
                let (start, end) = bands[anchor];
                let distance = if anchor < index {
                    top - end
                } else {
                    start - bottom
                };
                let (combined_top, combined_bottom) =
                    (top.min(merged[anchor].0), bottom.max(merged[anchor].1));
                (distance <= normal / 2 && combined_bottom - combined_top < normal * 150 / 100)
                    .then_some((anchor, distance))
            })
            .min_by_key(|&(_, distance)| distance);
        if let Some((anchor, _)) = owner {
            merged[anchor].0 = merged[anchor].0.min(top);
            merged[anchor].1 = merged[anchor].1.max(bottom);
            absorbed[index] = true;
        }
    }
    let mut repaired = Vec::new();
    for (index, (mut top, bottom)) in merged.into_iter().enumerate() {
        if absorbed[index] {
            continue;
        }
        // Bounded by the source image height, even for malicious stripe patterns.
        while bottom - top + 1 > normal * 155 / 100 {
            let inset = normal * 65 / 100;
            let start = top + inset;
            let end = bottom.saturating_sub(inset);
            let cut = (start..=end)
                .filter_map(|y| projection.get(y as usize).map(|&ink| (y, ink)))
                .min_by_key(|&(_, ink)| ink);
            let Some((cut, ink)) = cut else { break };
            let peak = |start: u32, end: u32| {
                projection
                    .get(start as usize..=end as usize)
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .max()
                    .unwrap_or(0)
            };
            if ink * 100 > peak(top, cut).min(peak(cut, bottom)) * 30 {
                break;
            }
            repaired.push((top, cut));
            top = cut + 1;
        }
        repaired.push((top, bottom));
    }
    repaired
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deskew_detects_shallow_typewriter_slant_without_row_sampling_bias() {
        let page = GrayImage::from_fn(900, 1150, |x, y| {
            let printed_row = (120..1000).contains(&y) && (y - 120) % 18 < 6;
            let printed_glyph = (190..800).contains(&x) && x % 11 < 6;
            Luma([if printed_row && printed_glyph { 0 } else { 255 }])
        });
        assert_eq!(skew_angle(&page), 0.0);
        let tilted = rotate_gray(&page, -1.4);
        assert!((skew_angle(&tilted) + 1.4).abs() <= 0.2);
    }

    fn repair(bands: Vec<(u32, u32)>, projection: &[usize], scale: f32) -> Vec<(u32, u32)> {
        let horizontal = vec![(0, 1000, 500.0); bands.len()];
        repair_row_bands(bands, projection, scale, &horizontal)
    }

    fn ordinary_rows() -> Vec<(u32, u32)> {
        (0..10).map(|i| (40 + i * 46, 71 + i * 46)).collect()
    }

    #[test]
    fn faint_letter_tops_rejoin_their_row_without_joining_adjacent_rows() {
        let mut bands = ordinary_rows();
        bands.extend([(540, 548), (551, 575), (586, 617)]);
        let repaired = repair(bands, &vec![120; 800], 4.0);
        assert_eq!(&repaired[10..], &[(540, 575), (586, 617)]);
        let mut bands = ordinary_rows();
        bands.extend([(540, 571), (583, 586), (589, 620)]);
        let repaired = repair(bands, &vec![120; 800], 4.0);
        assert_eq!(&repaired[10..], &[(540, 571), (583, 620)]);
    }

    #[test]
    fn underlined_rows_split_at_an_ink_valley_without_erasing_strokes() {
        let mut bands = ordinary_rows();
        bands.push((540, 609));
        let mut projection = vec![120; 800];
        projection[574] = 15;
        let repaired = repair(bands.clone(), &projection, 4.0);
        assert_eq!(&repaired[10..], &[(540, 574), (575, 609)]);
        // Tall lettering with ink throughout its height is still a single row.
        projection[574] = 100;
        assert_eq!(repair(bands.clone(), &projection, 4.0), bands);
    }

    #[test]
    fn sparse_titles_do_not_infer_a_body_line_height() {
        let bands = vec![(100, 170), (400, 410), (414, 445)];
        assert_eq!(repair(bands.clone(), &[], 4.0), bands);
    }

    #[test]
    fn dialogue_descenders_do_not_become_a_prefix_to_an_indented_direction() {
        let mut bands = ordinary_rows();
        bands.extend([(540, 571), (581, 587), (591, 622)]);
        let mut horizontal = vec![(100, 900, 500.0); bands.len()];
        horizontal[11] = (205, 220, 212.0);
        horizontal[12] = (245, 350, 300.0);
        let repaired = repair_row_bands(bands, &vec![120; 800], 4.0, &horizontal);
        assert_eq!(&repaired[10..], &[(540, 587), (591, 622)]);
    }
}
