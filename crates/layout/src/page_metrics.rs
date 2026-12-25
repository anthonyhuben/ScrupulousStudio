use crate::FONT_SIZE;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::Document;

/// Vertical settings shared by the editor, print preview and export.
#[derive(Clone, Copy, Debug)]
pub struct PageMetrics {
    pub top_margin: f32,
    pub bottom_margin: f32,
    pub leading_scale: f32,
    pub break_at_sentences: bool,
}

impl Default for PageMetrics {
    fn default() -> Self {
        Self {
            top_margin: 72.0,
            bottom_margin: 72.0,
            leading_scale: 1.0,
            break_at_sentences: true,
        }
    }
}

impl PageMetrics {
    pub fn body_height(self, paper_height: f32) -> f32 {
        paper_height - self.top_margin - self.bottom_margin
    }

    pub(crate) fn advance(self, height: f32) -> f32 {
        height * self.leading_scale
    }

    pub(crate) fn rows(self, paper_height: f32, advance: f32) -> usize {
        (self.body_height(paper_height) / advance).floor() as usize
    }
}

/// Geometry of the first paragraph in an FDX running header or footer.
#[derive(Clone, Copy, Debug, Default)]
pub struct RunningTextMetrics {
    pub margin: Option<f32>,
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub center_tab: Option<f32>,
    pub right_tab: Option<f32>,
}

/// Read only the page and running text geometry from retained FDX. Keeping the
/// source as the input also supports native documents saved before these settings
/// were used in the editor.
#[derive(Clone, Copy, Debug, Default)]
pub struct PrintSettings {
    metrics: PageMetrics,
    leading: Option<f32>,
    pub header: RunningTextMetrics,
    pub footer: RunningTextMetrics,
}

impl PrintSettings {
    pub fn for_document(doc: &Document) -> Self {
        doc.fdx_source
            .as_ref()
            .map_or_else(Self::default, |source| Self::from_fdx(&source.xml))
    }

    pub fn page_metrics(self, doc: &Document) -> PageMetrics {
        let mut metrics = self.metrics;
        // Final Draft's Normal screenplay pitch advances the 12 pt Courier grid by 12 pt.
        metrics.leading_scale = self.leading.unwrap_or(1.0);
        // Book prose flows across pages at the line boundary.
        if doc.kind.is_novel() {
            metrics.break_at_sentences = false;
        }
        if metrics.body_height(doc.paper.size().1) < 72.0 {
            metrics.top_margin = 72.0;
            metrics.bottom_margin = 72.0;
        }
        metrics
    }

    pub(crate) fn from_fdx(xml: &str) -> Self {
        let mut settings = Self::default();
        let Some((_, body)) = elements(xml).find(|(node, _)| node.name().as_ref() == "FinalDraft")
        else {
            return settings;
        };
        for (node, body) in elements(body) {
            match node.name().as_ref() {
                "PageLayout" => {
                    settings.metrics.top_margin = points(&node, "TopMargin").unwrap_or(72.0);
                    settings.metrics.bottom_margin = points(&node, "BottomMargin").unwrap_or(72.0);
                    settings.metrics.break_at_sentences =
                        attribute(&node, "BreakDialogueAndActionAtSentences").as_deref()
                            != Some("No");
                    settings.leading =
                        attribute(&node, "DocumentLeading")
                            .as_deref()
                            .map(|value| match value {
                                // FDX DocumentLeading is expressed as a screenplay pitch;
                                // Normal is the 12 pt baseline grid used by Final Draft 13.
                                "Normal" => 1.0,
                                "Loose" => 14.0 / FONT_SIZE,
                                "VeryTight" | "Very Tight" => 11.0 / FONT_SIZE,
                                _ => 1.0,
                            });
                    settings.header.margin = points(&node, "HeaderMargin");
                    settings.footer.margin = points(&node, "FooterMargin");
                }
                "HeaderAndFooter" => {
                    for (node, body) in elements(body) {
                        let zone = match node.name().as_ref() {
                            "Header" => &mut settings.header,
                            "Footer" => &mut settings.footer,
                            _ => continue,
                        };
                        read_running_text(zone, body);
                    }
                }
                _ => {}
            }
        }
        settings
    }
}

fn read_running_text(metrics: &mut RunningTextMetrics, body: &str) {
    let Some((paragraph, body)) =
        elements(body).find(|(node, _)| node.name().as_ref() == "Paragraph")
    else {
        return;
    };
    metrics.left = inches(&paragraph, "LeftIndent");
    metrics.right = inches(&paragraph, "RightIndent");
    if let Some((_, tabs)) = elements(body).find(|(node, _)| node.name().as_ref() == "Tabstops") {
        for (node, _) in elements(tabs).filter(|(node, _)| node.name().as_ref() == "Tabstop") {
            match attribute(&node, "Type").as_deref() {
                Some("Center") => metrics.center_tab = inches(&node, "Position"),
                Some("Right") => metrics.right_tab = inches(&node, "Position"),
                _ => {}
            }
        }
    }
}

fn attribute<'a>(node: &'a BytesStart<'_>, key: &str) -> Option<std::borrow::Cow<'a, str>> {
    node.attributes()
        .flatten()
        .find(|attr| attr.key.as_ref() == key)?
        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
        .ok()
}

fn points(node: &BytesStart<'_>, key: &str) -> Option<f32> {
    attribute(node, key)?
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

fn inches(node: &BytesStart<'_>, key: &str) -> Option<f32> {
    attribute(node, key)?
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && value.abs() <= 48.0)
        .map(|value| value * 72.0)
}

fn elements(xml: &str) -> impl Iterator<Item = (BytesStart<'_>, &str)> {
    let mut reader = Reader::from_str(xml);
    std::iter::from_fn(move || {
        loop {
            match reader.read_event().ok()? {
                Event::Start(node) => {
                    let inner = reader.read_to_end(node.name()).ok()?;
                    return Some((node, xml.get(inner.start as usize..inner.end as usize)?));
                }
                Event::Empty(node) => return Some((node, "")),
                Event::Eof => return None,
                _ => {}
            }
        }
    })
}
