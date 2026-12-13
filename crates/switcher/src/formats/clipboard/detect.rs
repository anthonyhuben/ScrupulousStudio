use super::{clean_text, fountain};
use scrupulous_studio_doc::{Document, Element};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasteSource {
    ScrupulousStudio,
    Screenplay,
    RichText,
    Web,
    WrappedText,
    Link,
    #[default]
    PlainText,
}

impl PasteSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::ScrupulousStudio => "Scrupulous text",
            Self::Screenplay => "screenplay text",
            Self::RichText => "formatted text",
            Self::Web => "HTML text",
            Self::WrappedText => "unwrapped text",
            Self::Link => "link",
            Self::PlainText => "text",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DetectedPaste {
    pub source: PasteSource,
    pub text: String,
    pub fountain: Option<String>,
}

/// Infer transferable content from clipboard representations and screenplay structure.
pub fn detect(text: &str, html: Option<&str>, rtf: Option<&[u8]>) -> DetectedPaste {
    let mut detected = DetectedPaste {
        source: PasteSource::PlainText,
        text: text.to_owned(),
        fountain: None,
    };
    if text.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return detected;
    }
    let rich_html = html.and_then(super::read_html).filter(|source| {
        matches_plain_text(source, text)
            || html.is_some_and(|html| matches_html_list(source, text, html))
    });
    if is_link(text.trim()) {
        detected.source = PasteSource::Link;
        detected.text = super::literal_text(text.trim());
        detected.fountain = rich_html.or_else(|| {
            rtf.and_then(super::read_rtf)
                .filter(|source| matches_plain_text(source, text))
        });
        return detected;
    }
    if let (Some(html), Some(source)) = (html, rich_html.as_ref())
        && html[crate::html::clipboard_fragment_range(html)]
            .to_ascii_lowercase()
            .contains("data-scriptcraft-fountain=")
    {
        detected.source = PasteSource::ScrupulousStudio;
        detected.fountain = Some(source.clone());
        return detected;
    }
    let rich = rich_html
        .map(|source| (PasteSource::Web, source))
        .or_else(|| {
            rtf.and_then(super::read_rtf)
                .filter(|source| matches_plain_text(source, text))
                .map(|source| (PasteSource::RichText, source))
        });
    if let Some(mut document) = screenplay(text) {
        if let Some((kind, source)) = &rich {
            let formatted = fountain::read(source).ok();
            let aligned = formatted.as_ref().is_some_and(|formatted| {
                document.paragraphs.len() == formatted.paragraphs.len()
                    && document.paragraphs.iter().zip(&formatted.paragraphs).all(
                        |(paragraph, styled)| {
                            comparable(&fountain::plain_text(&paragraph.text))
                                == comparable(&fountain::plain_text(&styled.text))
                        },
                    )
            });
            let unstyled = formatted.as_ref().is_some_and(|formatted| {
                formatted.paragraphs.iter().all(|p| {
                    fountain::styled_runs(&p.text, formatted.paragraph_style(p))
                        .iter()
                        .all(|(_, style)| *style == scrupulous_studio_doc::TextStyle::default())
                })
            });
            if !aligned && !unstyled {
                detected.source = *kind;
                detected.fountain = Some(source.clone());
                return detected;
            }
            if aligned && let Some(formatted) = formatted {
                for (paragraph, styled) in document.paragraphs.iter_mut().zip(&formatted.paragraphs)
                {
                    paragraph.text = styled.text.clone();
                }
            }
        }
        detected.source = PasteSource::Screenplay;
        detected.fountain = Some(fountain::write_fragment(&document));
    } else if let Some((kind, source)) = rich {
        if let Some(unwrapped) = unwrap_lines(text)
            && !text.replace("\r\n", "\n").contains("\n\n")
            && let Ok(document) = fountain::read(&source)
        {
            let joined = document
                .paragraphs
                .iter()
                .map(|p| p.text.replace('\n', " "))
                .collect::<Vec<_>>()
                .join(" ");
            if comparable(&fountain::plain_text(&joined)) == comparable(&unwrapped) {
                detected.source = PasteSource::WrappedText;
                detected.text = unwrapped;
                detected.fountain = Some(format!("!{joined}"));
                return detected;
            }
        }
        detected.source = kind;
        detected.fountain = Some(source);
    } else if let Some(unwrapped) = unwrap_lines(text) {
        detected.source = PasteSource::WrappedText;
        detected.text = unwrapped;
    } else {
        let normalized = clean_text(text);
        if normalized.trim().contains("\n\n") {
            let paragraphs = normalized
                .trim()
                .split("\n\n")
                .map(super::clean_formatted_text)
                .filter(|text| !text.is_empty())
                .take(scrupulous_studio_doc::MAX_PARAGRAPHS + 1)
                .enumerate()
                .map(|(index, text)| {
                    scrupulous_studio_doc::Paragraph::new(index as u64 + 1, Element::Action, text)
                })
                .collect::<Vec<_>>();
            if paragraphs.len() > 1 && paragraphs.len() <= scrupulous_studio_doc::MAX_PARAGRAPHS {
                let document = Document {
                    next_id: paragraphs.len() as u64 + 1,
                    paragraphs,
                    ..Default::default()
                };
                detected.fountain = Some(fountain::write_fragment(&document));
            }
        }
    }
    detected
}

fn comparable(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn matches_plain_text(source: &str, plain: &str) -> bool {
    fountain::read(source).is_ok_and(|document| {
        let visible = document
            .paragraphs
            .iter()
            .map(|paragraph| fountain::plain_text(&paragraph.text))
            .collect::<Vec<_>>()
            .join(" ");
        comparable(&visible) == comparable(plain)
    })
}

fn matches_html_list(source: &str, plain: &str, html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    if !lower.contains("<ul") && !lower.contains("<ol") {
        return false;
    }
    let strip_markers = |text: &str| {
        text.lines()
            .map(|line| {
                let line = line.trim();
                let normalized = line.replace('\t', " ");
                crate::markdown::list_item(&normalized)
                    .unwrap_or(&normalized)
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    fountain::read(source).is_ok_and(|document| {
        let visible = document
            .paragraphs
            .iter()
            .map(|p| fountain::plain_text(&p.text))
            .collect::<Vec<_>>()
            .join("\n");
        comparable(&strip_markers(&visible)) == comparable(&strip_markers(plain))
    })
}

fn screenplay(text: &str) -> Option<Document> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let document = fountain::read(&normalized).ok()?;
    let scenes = document
        .paragraphs
        .iter()
        .filter(|p| {
            p.kind == Element::SceneHeading
                && [
                    "INT.", "EXT.", "INT/EXT", "INT./EXT", "EXT/INT", "I/E", "EST.",
                ]
                .iter()
                .any(|prefix| p.text.to_uppercase().starts_with(prefix))
        })
        .count();
    let characters = document
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::Character)
        .count();
    let dialogue = document
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::Dialogue)
        .count();
    let forced = normalized
        .lines()
        .filter(|line| {
            line.trim_start().starts_with(['@', '!'])
                || line.trim_start().starts_with(">CUT TO:")
                || line
                    .trim_start()
                    .strip_prefix('.')
                    .is_some_and(|rest| rest.chars().next().is_some_and(char::is_alphanumeric))
        })
        .count();
    if scenes == 0 && !(characters >= 2 && dialogue >= 2) && forced < 2 {
        return None;
    }
    let indented = normalized
        .lines()
        .filter(|line| {
            !line.trim().is_empty() && line.chars().take_while(|ch| *ch == ' ').count() >= 7
        })
        .count();
    if scenes > 0 && forced == 0 && indented >= 2 {
        crate::text::read_formatted(&normalized).ok()
    } else {
        Some(document)
    }
}

fn is_link(text: &str) -> bool {
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return false;
    }
    text.split_once("://").is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    }) || text
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("mailto:"))
        || text
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("www."))
        || text.split_once('@').is_some_and(|(user, host)| {
            !user.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
        })
}

fn unwrap_lines(text: &str) -> Option<String> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<_> = normalized
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() < 3
        || lines
            .iter()
            .filter(|line| (45..=120).contains(&line.trim().chars().count()))
            .count()
            * 3
            < lines.len() * 2
    {
        return None;
    }
    let continuations = lines
        .windows(2)
        .filter(|pair| {
            pair[0].trim().chars().count() >= 45
                && !pair[0].trim().ends_with(['.', '!', '?', ':', ';'])
                && pair[1]
                    .trim_start()
                    .chars()
                    .next()
                    .is_some_and(char::is_lowercase)
        })
        .count();
    if continuations < 2 {
        return None;
    }
    if lines.iter().any(|line| {
        let line = line.trim();
        line.starts_with(['-', '*', '#', '>', '•', '|', '{', '}', '[', '`'])
            || line.contains('\t')
            || line.contains(';')
            || line.contains(" = ")
            || !line.chars().any(char::is_lowercase)
    }) {
        return None;
    }
    let mut result = String::new();
    let mut joined = false;
    let mut paragraph_start = true;
    for line in normalized.lines() {
        let line = line.trim();
        if line.is_empty() {
            if !result.is_empty() && !result.ends_with("\n\n") {
                result.push_str("\n\n");
            }
            paragraph_start = true;
            continue;
        }
        if !paragraph_start {
            let last = result.chars().next_back();
            if last == Some('\u{00ad}') {
                result.pop();
            } else if last != Some('-') {
                result.push(' ');
            }
            joined = true;
        }
        result.push_str(line);
        paragraph_start = false;
    }
    joined.then(|| clean_text(&result.replace('\u{00ad}', "")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn source_detection_preserves_native_elements_and_marks_partial_copies_as_inline() {
        let document = fountain::read(".INT. CAFÉ - DAY").unwrap();
        let full = super::super::write(&document);
        let detected = detect(&full.text, Some(&full.html), Some(full.rtf.as_bytes()));
        assert_eq!(detected.source, PasteSource::ScrupulousStudio);
        assert_eq!(
            fountain::read(&detected.fountain.unwrap())
                .unwrap()
                .paragraphs[0]
                .kind,
            Element::SceneHeading
        );
        let inline = super::super::write_inline(&document);
        let detected = detect(&inline.text, Some(&inline.html), None);
        let fragment = fountain::read(&detected.fountain.unwrap()).unwrap();
        assert_eq!(fragment.paragraphs[0].kind, Element::Action);
        assert!(fragment.paragraphs[0].text.contains("**INT. CAFÉ - DAY**"));
    }

    #[test]
    fn source_detection_recovers_indented_screenplays_and_keeps_rich_styles() {
        let text = "INT. CAFÉ - DAY\n\nMira looks up.\n\n                    MIRA\n               (softly)\n          Hello there.\n\n                                        CUT TO:";
        let detected = detect(text, None, None);
        assert_eq!(detected.source, PasteSource::Screenplay);
        let document = fountain::read(&detected.fountain.unwrap()).unwrap();
        assert_eq!(
            document
                .paragraphs
                .iter()
                .map(|p| p.kind)
                .collect::<Vec<_>>(),
            vec![
                Element::SceneHeading,
                Element::Action,
                Element::Character,
                Element::Parenthetical,
                Element::Dialogue,
                Element::Transition
            ]
        );
        let detected = detect(
            "INT. CAFÉ - DAY\n\nMIRA\nHello.",
            Some("<p>INT. CAFÉ - DAY</p><p><b>MIRA</b></p><p><i>Hello.</i></p>"),
            None,
        );
        assert_eq!(detected.source, PasteSource::Screenplay);
        let document = fountain::read(&detected.fountain.unwrap()).unwrap();
        assert_eq!(document.paragraphs[1].kind, Element::Character);
        assert_eq!(document.paragraphs[2].text, "*Hello.*");
        for text in [
            "@mira\nHello.",
            ".NET is useful.",
            "IMPORTANT\nPlease read this.",
            "contact@example.com",
        ] {
            assert_ne!(
                detect(text, None, None).source,
                PasteSource::Screenplay,
                "{text}"
            );
        }
    }

    #[test]
    fn source_detection_respects_html_selection_bounds_and_rtf_fallback() {
        let html = "<html><head><style>.mark {font-style:italic}</style></head><body>Before<b><!--StartFragment--><span class=\"mark\">selected</span><!--EndFragment--></b>After</body></html>";
        let detected = detect("selected", Some(html), None);
        assert_eq!(detected.source, PasteSource::Web);
        assert!(detected.fountain.unwrap().contains("***selected***"));
        let header = format!(
            "Version:0.9\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
            0, 0
        );
        let body = "<p>before</p><b>selected</b><p>after</p>";
        let start = header.len() + body.find("selected").unwrap();
        let html = format!(
            "Version:0.9\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n{body}",
            start,
            start + "selected".len()
        );
        assert!(
            detect("selected", Some(&html), None)
                .fountain
                .unwrap()
                .contains("**selected**")
        );
        let detected = detect(
            "correct",
            Some("<b>unrelated</b>"),
            Some(br"{\rtf1{\i correct}}"),
        );
        assert_eq!(detected.source, PasteSource::RichText);
        assert!(detected.fountain.unwrap().contains("*correct*"));
        assert!(
            detect("correct", Some("<b>unrelated</b>"), None)
                .fountain
                .is_none()
        );
    }

    #[test]
    fn source_detection_unwraps_prose_and_protects_links_lists_and_short_lines() {
        let wrapped = "This is a fairly long line copied from a document that was\nwrapped at a fixed page width and continues naturally into\nanother line that finishes the same paragraph.";
        let detected = detect(wrapped, None, None);
        assert_eq!(detected.source, PasteSource::WrappedText);
        assert!(!detected.text.contains('\n'));
        let html = wrapped
            .lines()
            .map(|line| format!("<p><b>{line}</b></p>"))
            .collect::<String>();
        let detected = detect(wrapped, Some(&html), None);
        assert_eq!(detected.source, PasteSource::WrappedText);
        let source = detected.fountain.unwrap();
        let document = fountain::read(&source).unwrap();
        assert_eq!(document.paragraphs.len(), 1);
        assert!(document.paragraphs[0].text.contains("**"));
        let mut document = Document::default();
        document.paragraphs[0].text = wrapped.into();
        let own = super::super::write(&document);
        assert_eq!(
            detect(&own.text, Some(&own.html), None).source,
            PasteSource::ScrupulousStudio
        );
        for text in [
            "First line\nsecond line\nthird line",
            "- First item\n- Second item\n- Third item",
            "Field\tValue\nOne\tTwo\nThree\tFour",
        ] {
            assert_eq!(detect(text, None, None).source, PasteSource::PlainText);
        }
        for text in [
            "https://example.com/a_b?q=don't--change...",
            "user_name@example.com",
            "HTTPS://example.com",
        ] {
            let detected = detect(text, None, None);
            assert_eq!(detected.source, PasteSource::Link);
            assert_eq!(fountain::plain_text(&detected.text), text);
        }
    }
}
