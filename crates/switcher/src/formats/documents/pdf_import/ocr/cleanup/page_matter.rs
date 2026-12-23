//! Remove cover repeats only when both the credited title and production layout agree.
use super::*;

fn compact(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn production_label(text: &str) -> bool {
    let text = compact(text);
    ["PROD", "PRODUCTION"].iter().any(|prefix| {
        text.strip_prefix(prefix)
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|c| c.is_ascii_digit()))
    })
}

fn matches_cover_title(cover: &str, text: &str) -> bool {
    let candidate = compact(text);
    if one_edit(cover, &candidate) {
        return true;
    }
    // A damaged opening quote can become a short word and a middle word can
    // disappear. Require both ends of a sufficiently long cover title.
    let words = text
        .split_whitespace()
        .map(compact)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let Some(first) = words.first() else {
        return false;
    };
    let Some(last) = words.last() else {
        return false;
    };
    words.len() >= 3
        && first.len() <= 3
        && cover.len() >= 10
        && candidate.strip_prefix(first).is_some_and(|rest| {
            rest.len() >= 6
                && cover.starts_with(&rest[..rest.len().min(3)])
                && cover.ends_with(last)
        })
}

pub(super) fn remove_repeated_titles(pages: &mut [Vec<LineFragment>], ocr_pages: &BTreeSet<usize>) {
    let Some(cover) = pages.first() else { return };
    if !cover.iter().any(|l| {
        l.text
            .trim_end_matches([':', ' '])
            .eq_ignore_ascii_case("written by")
    }) {
        return;
    }
    let titles = cover
        .iter()
        .filter(|line| {
            line.y < 580.0
                && !production_label(&line.text)
                && (line.text.starts_with(['"', '“'])
                    || line.text.chars().all(|c| !c.is_ascii_lowercase()))
        })
        .map(|line| compact(&line.text))
        .filter(|title| (8..=80).contains(&title.len()))
        .collect::<Vec<_>>();
    let running_header = |line: &LineFragment| {
        if line.y >= 80.0 || line.min_x >= 150.0 {
            return false;
        }
        let Some((label, title)) = line.text.split_once(char::is_whitespace) else {
            return false;
        };
        let label = compact(label);
        let title = compact(title);
        label.bytes().filter(u8::is_ascii_digit).count() >= 3
            && label.bytes().filter(u8::is_ascii_alphabetic).count() <= 1
            && titles.iter().any(|cover| {
                one_edit(cover, &title) || (title.len() >= 12 && cover.starts_with(&title))
            })
    };
    let recurring = ocr_pages
        .iter()
        .filter_map(|&i| pages.get(i))
        .filter(|page| page.iter().take(3).any(&running_header))
        .count()
        >= 2;
    for &index in ocr_pages {
        if index == 0 {
            continue;
        }
        let Some(page) = pages.get_mut(index) else {
            continue;
        };
        if recurring {
            page.retain(|line| !running_header(line));
        }
        let Some(start) = page.iter().take(8).position(|line| {
            is_centered_or_act_break(&line.text, line.min_x)
                || is_transition(&line.text, line.min_x)
                || is_scene_heading(&line.text)
        }) else {
            continue;
        };
        if start == 0
            || !page
                .iter()
                .skip(start)
                .take(8)
                .any(|line| is_scene_heading(&line.text))
        {
            continue;
        }
        let prefix = &page[..start];
        let title_match = prefix.iter().any(|line| {
            titles
                .iter()
                .any(|title| matches_cover_title(title, &line.text))
        });
        let production = prefix.iter().any(|line| production_label(&line.text));
        let act = is_centered_or_act_break(&page[start].text, page[start].min_x);
        if title_match
            && (act || production)
            && prefix.iter().all(|line| {
                let text = compact(&line.text);
                text.is_empty()
                    || production_label(&line.text)
                    || titles
                        .iter()
                        .any(|title| matches_cover_title(title, &line.text))
            })
        {
            page.drain(..start);
        }
    }
}
