//! Split visible screenplay lines from editorial material before classifying elements.
use std::borrow::Cow;

pub(crate) enum Annotation<'a> {
    Note(&'a str),
    Boneyard(&'a str),
}

pub(super) struct Line<'a> {
    pub text: Cow<'a, str>,
    pub annotations: Vec<Annotation<'a>>,
    /// Consecutive empty source lines can be represented by one entry.
    pub count: usize,
}

impl Line<'_> {
    pub fn hidden(&self) -> bool {
        !self.annotations.is_empty() && self.text.trim().is_empty()
    }
}

pub(super) fn normalize(source: &str) -> Cow<'_, str> {
    let source = source.trim_start_matches('\u{feff}');
    if source.contains('\r') {
        Cow::Owned(source.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(source)
    }
}

pub(super) fn blank(line: &str) -> bool {
    line != "  " && line.trim().is_empty()
}

pub(super) fn escaped(text: &str, offset: usize) -> bool {
    text.as_bytes()[..offset]
        .iter()
        .rev()
        .take_while(|&&byte| byte == b'\\')
        .count()
        % 2
        != 0
}

fn closing(source: &str, marker: &str, start: usize) -> usize {
    // Check overlapping pairs as well, so an escaped bracket followed by a delimiter works.
    let mut at = start;
    while let Some(offset) = source[at..].find(marker) {
        at += offset;
        if !escaped(source, at) {
            return at;
        }
        at += 1;
    }
    source.len()
}

pub(super) fn lines(source: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut line = Line {
        text: Cow::Borrowed(""),
        annotations: Vec::new(),
        count: 1,
    };
    let mut cursor = 0;
    let mut note_close = 0;
    let mut boneyard_close = 0;
    let mut blocked_note = 0;
    let bytes = source.as_bytes();

    for (at, pair) in bytes.windows(2).enumerate() {
        if at < cursor {
            continue;
        }
        let (annotation, end) = match pair {
            b"[[" if at >= blocked_note && !escaped(source, at) => {
                if note_close < at + 2 {
                    note_close = closing(source, "]]", at + 2);
                }
                if note_close == source.len() {
                    continue;
                }
                let note = &source[at + 2..note_close];
                if let Some(empty) = note
                    .split_inclusive('\n')
                    .skip(1)
                    .take_while(|line| line.ends_with('\n'))
                    .scan(
                        at + 2 + note.find('\n').map_or(0, |i| i + 1),
                        |offset, line| {
                            *offset += line.len();
                            Some((*offset, line))
                        },
                    )
                    .find(|(_, line)| blank(line.trim_end_matches('\n')))
                {
                    blocked_note = empty.0;
                    continue;
                }
                (Annotation::Note(note), note_close + 2)
            }
            b"/*" if !escaped(source, at) => {
                if boneyard_close < at + 2 {
                    boneyard_close = closing(source, "*/", at + 2);
                }
                if boneyard_close == source.len() {
                    continue;
                }
                let text = &source[at + 2..boneyard_close];
                (Annotation::Boneyard(text), boneyard_close + 2)
            }
            _ => continue,
        };
        push_visible(&mut lines, &mut line, &source[cursor..at]);
        line.annotations.push(annotation);
        cursor = end;
    }
    push_visible(&mut lines, &mut line, &source[cursor..]);
    if !line.text.is_empty() || !line.annotations.is_empty() {
        lines.push(line);
    }
    lines
}

fn push_visible<'a>(lines: &mut Vec<Line<'a>>, line: &mut Line<'a>, visible: &'a str) {
    let mut parts = visible.split('\n');
    let head = parts.next().unwrap_or_default();
    if line.text.is_empty() {
        line.text = Cow::Borrowed(head);
    } else if !head.is_empty() {
        line.text.to_mut().push_str(head);
    }
    for part in parts {
        if line.text.is_empty()
            && line.annotations.is_empty()
            && let Some(last) = lines
                .last_mut()
                .filter(|last| last.text.is_empty() && last.annotations.is_empty())
        {
            last.count += 1;
        } else {
            lines.push(Line {
                text: std::mem::take(&mut line.text),
                annotations: std::mem::take(&mut line.annotations),
                count: 1,
            });
        }
        line.text = Cow::Borrowed(part);
    }
}

pub(super) fn note_text(raw: &str) -> String {
    let mut text = String::new();
    let mut chars = raw.trim_matches([' ', '\t']).chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && matches!(chars.peek(), Some('\\' | '[' | ']')) {
            text.push(chars.next().unwrap_or_default());
        } else {
            text.push(ch);
        }
    }
    text.split('\n')
        .map(|line| if line == "  " { "" } else { line })
        .collect::<Vec<_>>()
        .join("\n")
}
