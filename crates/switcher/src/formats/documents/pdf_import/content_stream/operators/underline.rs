//! PDF producers commonly paint underlines as paths at the text baseline.
use super::super::super::model::TextToken;
use super::super::strings::extract_trailing_ascii_words;
use super::{TextState, operator_at};

type Point = (f32, f32);

struct Rule {
    left: f32,
    right: f32,
    y: f32,
    thickness: f32,
}

#[derive(Default)]
pub(super) struct UnderlinePaths {
    current: Vec<Point>,
    subpaths: Vec<Vec<Point>>,
    invalid: bool,
    rules: Vec<Rule>,
}

impl UnderlinePaths {
    pub(super) fn handle_operator(
        &mut self,
        data: &[u8],
        at: usize,
        state: &TextState,
    ) -> Option<usize> {
        let op = [
            b"m".as_slice(),
            b"l",
            b"h",
            b"re",
            b"c",
            b"v",
            b"y",
            b"n",
            b"S",
            b"s",
            b"f",
            b"F",
            b"f*",
            b"B",
            b"B*",
            b"b",
            b"b*",
        ]
        .into_iter()
        .find(|op| operator_at(data, at, op))?;
        let [a, b, c, d, e, f] = state.graphics.transform;
        let point = |x, y| (a * x + c * y + e, b * x + d * y + f);
        match op {
            b"m" | b"l" | b"re" => {
                let operands = extract_trailing_ascii_words(data, at, 96);
                let number = |word: &str| word.parse::<f32>().ok().filter(|v| v.is_finite());
                match (op, operands.as_slice()) {
                    (b"re", [.., x, y, w, h]) => {
                        self.finish_subpath();
                        if let (Some(x), Some(y), Some(w), Some(h)) =
                            (number(x), number(y), number(w), number(h))
                        {
                            self.current.extend([
                                point(x, y),
                                point(x + w, y),
                                point(x + w, y + h),
                                point(x, y + h),
                                point(x, y),
                            ]);
                        }
                    }
                    (b"m" | b"l", [.., x, y]) => {
                        if op == b"m" {
                            self.finish_subpath();
                        }
                        if let (Some(x), Some(y)) = (number(x), number(y)) {
                            self.add_point(point(x, y));
                        }
                    }
                    _ => {}
                }
            }
            b"h" => {
                if let Some(first) = self.current.first().copied()
                    && self.current.last() != Some(&first)
                {
                    self.add_point(first);
                }
            }
            b"c" | b"v" | b"y" => self.invalid = true,
            b"n" => {
                self.current.clear();
                self.subpaths.clear();
                self.invalid = false;
            }
            _ => {
                self.finish_subpath();
                let stroke_only = matches!(op, b"S" | b"s");
                let stroke_width = state.graphics.line_width * c.hypot(d);
                for path in self.subpaths.drain(..) {
                    if !stroke_only && let Some(rule) = thin_rectangle(&path) {
                        self.rules.push(rule);
                    } else if (stroke_only || matches!(op, b"B" | b"B*" | b"b" | b"b*"))
                        && let [start, end] = path.as_slice()
                        && (start.1 - end.1).abs() <= 0.1
                    {
                        self.rules.push(Rule {
                            left: start.0.min(end.0),
                            right: start.0.max(end.0),
                            y: (start.1 + end.1) * 0.5,
                            thickness: stroke_width,
                        });
                    }
                }
            }
        }
        Some(at + op.len())
    }

    fn add_point(&mut self, point: Point) {
        if self.current.len() < 5 {
            self.current.push(point);
        } else {
            self.invalid = true;
        }
    }

    fn finish_subpath(&mut self) {
        if !self.invalid && self.current.len() >= 2 {
            self.subpaths.push(std::mem::take(&mut self.current));
        }
        self.current.clear();
        self.invalid = false;
    }

    pub(super) fn apply(mut self, tokens: &mut [TextToken]) {
        if self.rules.is_empty() {
            return;
        }
        self.rules.retain(|rule| {
            rule.y.is_finite()
                && rule.left.is_finite()
                && rule.right.is_finite()
                && rule.thickness.is_finite()
        });
        self.rules.sort_by(|a, b| a.y.total_cmp(&b.y));
        for token in tokens {
            let Some(geometry) = &token.geometry else {
                continue;
            };
            let size = geometry.font_size;
            let distance = size * 0.25;
            let start = self
                .rules
                .partition_point(|rule| rule.y < geometry.baseline - distance);
            let candidates: Vec<_> = self.rules[start..]
                .iter()
                .take_while(|rule| rule.y <= geometry.baseline + distance)
                .filter(|rule| {
                    let down = (rule.y - geometry.baseline) * geometry.below_baseline;
                    down >= size * 0.02
                        && rule.thickness <= size * 0.15
                        && rule.right - rule.left >= size * 0.25
                })
                .collect();
            for (index, x) in geometry.centers.iter().enumerate() {
                if candidates
                    .iter()
                    .any(|rule| rule.left <= *x && *x <= rule.right)
                {
                    if let Some(last) = token
                        .underlines
                        .last_mut()
                        .filter(|range| range.end == index)
                    {
                        last.end += 1;
                    } else {
                        token.underlines.push(index..index + 1);
                    }
                }
            }
        }
    }
}

fn thin_rectangle(path: &[Point]) -> Option<Rule> {
    let corners = match path {
        [a, b, c, d] => [*a, *b, *c, *d],
        [a, b, c, d, end] if a == end => [*a, *b, *c, *d],
        _ => return None,
    };
    let (mut left, mut right, mut bottom, mut top) = (
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
    );
    for (x, y) in corners {
        left = left.min(x);
        right = right.max(x);
        bottom = bottom.min(y);
        top = top.max(y);
    }
    let height = top - bottom;
    if height <= 0.0 || height > 9.0 || right - left < height * 4.0 {
        return None;
    }
    let mut occupied = 0;
    for (x, y) in corners {
        let (dx, dy) = ((x - left).min(right - x), (y - bottom).min(top - y));
        if dx > 0.05 || dy > 0.05 {
            return None;
        }
        let right_side = x - left > right - x;
        let top_side = y - bottom > top - y;
        occupied |= 1 << (usize::from(right_side) + 2 * usize::from(top_side));
    }
    (occupied == 0b1111).then_some(Rule {
        left,
        right,
        y: (bottom + top) * 0.5,
        thickness: height,
    })
}
