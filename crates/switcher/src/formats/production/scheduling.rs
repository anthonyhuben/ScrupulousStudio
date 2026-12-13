//! Open Scheduling Format XML export and import adapter.
use crate::{Result, xml_escape};
use scrupulous_studio_doc::{Document, Element, Paragraph};

pub fn write(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<SCHEDULE version=\"1.0\" xmlns=\"http://openschedulingformat.org/schema\">\n");
    out.push_str(&format!(
        "  <PROJECT_NAME>{}</PROJECT_NAME>\n",
        xml_escape(if doc.title_page.title.trim().is_empty() {
            "Screenplay"
        } else {
            &doc.title_page.title
        })
    ));
    out.push_str("  <SCENES>\n");

    // Scheduling interchange is scene-oriented, so body paragraphs are summarized into
    // heading components, scene numbers, synopsis cards, and character lists.
    let scenes = doc.scenes();
    let card_map: std::collections::HashMap<_, _> = doc
        .index_cards()
        .into_iter()
        .map(|c| (c.id, c.synopsis))
        .collect();

    for scene in scenes {
        let (int_ext, set, day_night) = parse_heading(&scene.heading);
        let num = if scene.number.is_empty() {
            format!("{}", scene.id)
        } else {
            scene.number.clone()
        };
        let synopsis = card_map.get(&scene.id).cloned().unwrap_or_default();

        out.push_str("    <SCENE>\n");
        out.push_str(&format!(
            "      <SCENE_NUMBER>{}</SCENE_NUMBER>\n",
            xml_escape(&num)
        ));
        out.push_str(&format!(
            "      <INT_EXT>{}</INT_EXT>\n",
            xml_escape(&int_ext)
        ));
        out.push_str(&format!("      <SET>{}</SET>\n", xml_escape(&set)));
        out.push_str(&format!(
            "      <DAY_NIGHT>{}</DAY_NIGHT>\n",
            xml_escape(&day_night)
        ));
        out.push_str(&format!(
            "      <HEADING>{}</HEADING>\n",
            xml_escape(&scene.heading)
        ));
        out.push_str(&format!(
            "      <SYNOPSIS>{}</SYNOPSIS>\n",
            xml_escape(&synopsis)
        ));
        out.push_str("      <CHARACTERS>\n");
        for ch in &scene.characters {
            out.push_str(&format!(
                "        <CHARACTER>{}</CHARACTER>\n",
                xml_escape(ch)
            ));
        }
        out.push_str("      </CHARACTERS>\n");
        out.push_str("    </SCENE>\n");
    }

    out.push_str("  </SCENES>\n");
    out.push_str("</SCHEDULE>\n");
    out
}

pub fn read(xml: &str) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();

    // Parse scenes from schedule XML
    let mut cursor = 0;
    while let Some(scene_start) = xml[cursor..].find("<SCENE>") {
        let start = cursor + scene_start + 7;
        let scene_end = xml[start..]
            .find("</SCENE>")
            .map(|p| start + p)
            .unwrap_or(xml.len());
        let scene_xml = &xml[start..scene_end];
        cursor = (scene_end + "</SCENE>".len()).min(xml.len());

        // Prefer the original heading when supplied; older schedule files may only have
        // separate interior/exterior, set, and day/night fields from which to rebuild it.
        let heading = extract_tag(scene_xml, "HEADING")
            .or_else(|| {
                let ie = extract_tag(scene_xml, "INT_EXT").unwrap_or_default();
                let set = extract_tag(scene_xml, "SET").unwrap_or_default();
                let dn = extract_tag(scene_xml, "DAY_NIGHT").unwrap_or_default();
                if !ie.is_empty() && !set.is_empty() {
                    Some(format!("{ie}. {set} - {dn}"))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "INT. SCENE - DAY".to_string());

        let num = extract_tag(scene_xml, "SCENE_NUMBER");
        let synopsis = extract_tag(scene_xml, "SYNOPSIS");

        let mut p = Paragraph::new(
            doc.allocate_id()?,
            Element::SceneHeading,
            heading.to_uppercase(),
        );
        p.scene_number = num;
        p.style.bold = true;
        doc.paragraphs.push(p);

        if let Some(syn) = synopsis
            && !syn.trim().is_empty()
        {
            let id = doc.allocate_id()?;
            doc.paragraphs
                .push(Paragraph::new(id, Element::Action, syn));
        }
    }

    if doc.paragraphs.is_empty() {
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }

    Ok(doc)
}

fn parse_heading(heading: &str) -> (String, String, String) {
    let upper = heading.to_uppercase();
    let int_ext = if upper.starts_with("INT/EXT") || upper.starts_with("I/E") {
        "INT/EXT".to_string()
    } else if upper.starts_with("EXT") {
        "EXT".to_string()
    } else {
        "INT".to_string()
    };

    let trimmed = upper
        .trim_start_matches("INT.")
        .trim_start_matches("EXT.")
        .trim_start_matches("INT/EXT.")
        .trim_start_matches("I/E.")
        .trim_start_matches("INT ")
        .trim_start_matches("EXT ")
        .trim();

    if let Some((loc, time)) = trimmed.split_once(" - ") {
        (int_ext, loc.trim().to_string(), time.trim().to_string())
    } else {
        (int_ext, trimmed.to_string(), "DAY".to_string())
    }
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(
        crate::html::decode_html_entities(&xml[start..end])
            .trim()
            .to_string(),
    )
}
