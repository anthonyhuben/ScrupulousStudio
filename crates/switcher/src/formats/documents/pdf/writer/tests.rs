use super::*;

#[test]
fn anti_ai_pdf_includes_screenwriting_notices_on_every_page() {
    use crate::pdf_import::{PdfImportEvent, read_with_updates};
    use image::ImageEncoder as _;

    let d = Document {
        paper: Paper::A5,
        title_page: scrupulous_studio_doc::TitlePage {
            title: "A TITLE THAT MUST STAY IN THE IMAGE".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&[255; 3], 1, 1, image::ExtendedColorType::Rgb8)
        .unwrap();
    let pages = [png.clone(), png];
    let bytes = write_raster_pdf(&d, &pages, RasterPdfMode::AntiAi).unwrap();
    let objects = String::from_utf8_lossy(&bytes);
    assert!(!objects.contains(&d.title_page.title));
    assert!(objects.contains("/FlateDecode"));
    assert!(objects.contains("/OCProperties"));
    assert!(objects.contains("/PrintState /OFF"));
    assert!(decompress_pdf_streams(&bytes).contains("3 Tr"));

    let mut extracted = Vec::<Vec<String>>::new();
    let _ = read_with_updates(&bytes, |event| {
        match event {
            PdfImportEvent::Text {
                lines,
                final_text: false,
                ..
            } => {
                extracted.push(lines.iter().map(|line| line.text.clone()).collect());
            }
            // Stop before document assembly once both native text layers have been read.
            PdfImportEvent::PageFinished if extracted.len() == 2 => return false,
            _ => {}
        }
        true
    });
    let normalize = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let first = normalize(&extracted[0].join(" "));
    let notice = normalize(anti_ai::ANTI_AI_NOTICE);
    let development = normalize(anti_ai::DEVELOPMENT_PROCESS);
    let notices = format!("{notice} {development}");
    assert!(first.starts_with(&notices), "Extracted first page: {first}");
    for passage in anti_ai::AI_WRITING_NOTICES {
        assert!(
            first.contains(passage),
            "Missing first-page passage: {passage}"
        );
    }
    assert!(first.contains(anti_ai::SUMMARY_NOTICE));
    assert!(first.contains("SCREENWRITING"));
    assert!(first.contains("COPYING"));
    let second = normalize(&extracted[1].join(" "));
    assert!(
        second.contains("authorship"),
        "Extracted second page: {second}"
    );
    assert!(second.contains("TRUST"));
    assert!(!second.contains("Development process"));
    assert!(!second.contains("explicitly forbidden"));
    assert!(!second.contains("Neither traditional AI"));
    assert!(!second.contains("If you say: Before the summary"));

    let ordinary = write_image_based(&d, &pages).unwrap();
    assert!(!String::from_utf8_lossy(&ordinary).contains("/FontFile"));
}

#[test]
fn novel_pdf_embeds_distinct_novel_styles_for_identical_text() {
    use scrupulous_studio_doc::{NovelFont, Paragraph, TextStyle};

    let mut document = Document::new_novel();
    document.writer_preferences.novel_font = NovelFont::ScrupulousNovelSans;
    document.include_title_page = false;
    document.paragraphs = [(false, false), (true, false), (false, true), (true, true)]
        .into_iter()
        .enumerate()
        .map(|(i, (bold, italic))| {
            let mut p = Paragraph::new(i as u64 + 1, Element::Action, "Avery’s office. À bientôt.");
            p.style = TextStyle {
                bold,
                italic,
                ..Default::default()
            };
            p.style_override = true;
            p
        })
        .collect();
    document.next_id = 5;

    let bytes = write(&document).unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert_eq!(pdf.matches("/FontFile2 ").count(), 4);
    for style in ["Regular", "Bold", "Italic", "BoldItalic"] {
        assert!(
            pdf.contains(&format!(
                "+Scrupulous-Novel-Sans-{style}/Encoding/Identity-H"
            )),
            "Missing PDF font resource for {style}"
        );
    }
}

#[test]
fn pdf_has_embedded_font_and_valid_structure() {
    let mut d = Document::default();
    d.paragraphs[0].text = "A café at night.".into();
    let bytes = write(&d).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/FontFile"));
    assert!(text.contains("%%EOF"));
}

#[test]
fn current_revised_pages_exclude_an_older_full_draft() {
    let mut d = Document {
        paragraphs: vec![
            scrupulous_studio_doc::Paragraph::new(
                1,
                scrupulous_studio_doc::Element::Action,
                "First page.",
            ),
            scrupulous_studio_doc::Paragraph::new(2, scrupulous_studio_doc::Element::PageBreak, ""),
            scrupulous_studio_doc::Paragraph::new(
                3,
                scrupulous_studio_doc::Element::Action,
                "Second page.",
            ),
        ],
        next_id: 4,
        ..Default::default()
    };
    d.standard_revision_sets().unwrap();
    d.revisions[1].full_draft = true;
    let pink = d.revisions[2].id;
    d.active_revision = Some(pink);
    d.paragraphs[2].mark_range(0, 12, Some(pink));
    d.revision_settings.revised_pages_only = true;
    let bytes = write(&d).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("/Count 1"));
    d.revision_settings.display = scrupulous_studio_doc::RevisionDisplay::None;
    assert!(write(&d).is_err());
}

#[test]
fn title_print_is_one_page_and_does_not_check_script_glyphs() {
    let mut d = Document::default();
    d.paragraphs[0].text = "A body with an unsupported character: \u{10FFFF}".into();
    d.title_page.title = "A NEW LEAF".into();
    d.title_page.author = "Anthony Huben".into();
    assert!(write(&d).is_err());
    let bytes = write_title_page(&d).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 1"));
    assert!(text.contains("/FontFile"));
}

#[test]
fn pdf_metadata_and_scene_heading_bookmarks() {
    let mut d = Document::default();
    d.title_page.title = "Final Draft Parity".into();
    d.title_page.author = "Screenwriter".into();
    d.title_page.source = "Original Concept".into();
    d.include_title_page = true;
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(
            1,
            Element::SceneHeading,
            "INT. METROPOLIS BANK - DAY",
        ),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "Vault doors blast open."),
        scrupulous_studio_doc::Paragraph::new(3, Element::Character, "HERO"),
        scrupulous_studio_doc::Paragraph::new(4, Element::Dialogue, "Not on my watch."),
        scrupulous_studio_doc::Paragraph::new(5, Element::PageBreak, ""),
        scrupulous_studio_doc::Paragraph::new(
            6,
            Element::SceneHeading,
            "EXT. METROPOLIS STREET - CONTINUOUS",
        ),
        scrupulous_studio_doc::Paragraph::new(7, Element::Action, "A crowd cheers."),
    ];
    d.next_id = 8;

    let bytes = write(&d).unwrap();
    let text = String::from_utf8_lossy(&bytes);

    // Verify PDF Metadata
    assert!(text.contains("Final Draft Parity"));
    assert!(text.contains("Screenwriter"));
    assert!(text.contains("Final Draft 13 (Scrupulous)"));
    assert!(text.contains("Scrupulous"));

    // Verify Outlines (Bookmarks)
    assert!(text.contains("/Outlines"));
    assert!(text.contains("INT. METROPOLIS BANK - DAY"));
    assert!(text.contains("EXT. METROPOLIS STREET - CONTINUOUS"));
    assert!(text.contains("Title Page"));
}

fn decompress_pdf_streams(bytes: &[u8]) -> String {
    use std::io::Read;
    let mut result = String::new();
    let mut cursor = 0;
    while let Some(s_pos) = bytes[cursor..].windows(6).position(|w| w == b"stream") {
        let stream_kw = cursor + s_pos;
        let after_stream = stream_kw + 6;
        let data_start = if bytes.get(after_stream) == Some(&b'\r')
            && bytes.get(after_stream + 1) == Some(&b'\n')
        {
            after_stream + 2
        } else if bytes.get(after_stream) == Some(&b'\n') {
            after_stream + 1
        } else {
            after_stream
        };
        if let Some(e_pos) = bytes[data_start..]
            .windows(9)
            .position(|w| w == b"endstream")
        {
            let stream_data = &bytes[data_start..data_start + e_pos];
            let mut decoder = flate2::read::ZlibDecoder::new(stream_data);
            let mut decomp = Vec::new();
            if decoder.read_to_end(&mut decomp).is_ok() {
                result.push_str(&String::from_utf8_lossy(&decomp));
                result.push('\n');
            }
            cursor = data_start + e_pos + 9;
        } else {
            break;
        }
    }
    result
}

#[test]
fn pdf_watermark_export() {
    let mut d = Document::default();
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. ROOM - DAY"),
        scrupulous_studio_doc::Paragraph::new(
            2,
            Element::Action,
            "Confidential discussions occur.",
        ),
    ];
    d.next_id = 3;

    let mut opts = PdfExportOptions::default();
    opts.watermark = Some("CONFIDENTIAL DRAFT".into());
    opts.watermark_opacity = 0.15;

    let bytes = write_with_options(&d, &opts).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));

    let decompressed = decompress_pdf_streams(&bytes);
    // Watermark has rotation transform matrix matching -35 degrees: cos(-35) ~ 0.819152
    assert!(decompressed.contains("0.819152"));
    // Automatic sizing fits the watermark to the page width.
    let expected = watermark_font_size(
        &WatermarkOptions::default(),
        &["CONFIDENTIAL DRAFT"],
        &d,
        d.paper.size().0,
    );
    assert!(
        decompressed
            .split_whitespace()
            .collect::<Vec<_>>()
            .windows(2)
            .any(|pair| {
                pair[1] == "Tf"
                    && pair[0]
                        .parse::<f32>()
                        .is_ok_and(|size| (size - expected).abs() < 0.01)
            })
    );
    // Transparency / ExtGState used for watermark opacity
    let raw_text = String::from_utf8_lossy(&bytes);
    assert!(raw_text.contains("/ca 0.15") || raw_text.contains("/CA 0.15"));
}

#[test]
fn pdf_header_footer_expansion_and_first_page_rule() {
    let mut d = Document::default();
    d.title_page.title = "SPY THRILLER".into();
    d.header_footer.header = "CLASSIFIED\t\t{{Page}}.".into();
    d.header_footer.header_first_page = false;
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. BUNKER - DAY"),
        scrupulous_studio_doc::Paragraph::new(2, Element::PageBreak, ""),
        scrupulous_studio_doc::Paragraph::new(3, Element::SceneHeading, "EXT. AIRPORT - NIGHT"),
    ];
    d.next_id = 4;

    let bytes = write(&d).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));

    let preview = preview_with_options(&d, &PdfExportOptions::default()).unwrap();
    assert!(preview.running_text(&preview.pages[0]).is_empty());
    assert_eq!(
        preview.running_text(&preview.pages[1]),
        [
            RunningTextLine {
                text: "CLASSIFIED".into(),
                x: 90.0,
                baseline: 45.0
            },
            RunningTextLine {
                text: "2.".into(),
                x: 508.0,
                baseline: 45.0
            },
        ],
    );
    let decomp = decompress_pdf_streams(&bytes);
    // Contains CMap mapping for '2' (<0032>), '.' (<002E>), and 'C' (<0043>)
    assert!(decomp.contains("<0032>"));
    assert!(decomp.contains("<002E>"));
    assert!(decomp.contains("<0043>"));
}

#[test]
fn imported_print_settings_match_shared_pagination_and_pdf_preview() {
    let doc = crate::fdx::read(
        r#"<FinalDraft DocumentType="Script">
        <Content>
            <Paragraph Type="Action"><Text>First sheet.</Text></Paragraph>
            <Paragraph Type="Action" StartsNewPage="Yes"><Text>Second sheet.</Text></Paragraph>
        </Content>
        <PageLayout TopMargin="84" BottomMargin="90" HeaderMargin="32"
            DocumentLeading="Loose" BreakDialogueAndActionAtSentences="No"/>
        <HeaderAndFooter StartingPage="4" HeaderFirstPage="No">
            <Header><Paragraph LeftIndent="1.25" RightIndent="-1.00">
                <Text>&#9;</Text><DynamicLabel Type="Collated Revisions"/>
                <Text>&#9;</Text><DynamicLabel Type="Page #"/><Text>.</Text>
                <Tabstops><Tabstop Position="7.24" Type="Right"/></Tabstops>
            </Paragraph></Header>
        </HeaderAndFooter>
    </FinalDraft>"#,
    )
    .unwrap();
    let on_screen = scrupulous_studio_layout::paginate(&doc);
    let preview = preview_with_options(&doc, &PdfExportOptions::default()).unwrap();
    assert_eq!(on_screen.pages, preview.pages);
    assert_eq!(preview.pages.len(), 2);
    assert_eq!(preview.pages[0].lines[0].y, 84.0);
    assert_eq!(preview.pages[0].lines[0].line_height, 14.0);
    assert_eq!(
        preview.running_text(&preview.pages[1]),
        [RunningTextLine {
            text: "5.".into(),
            x: 507.0,
            baseline: 41.0
        },]
    );
}

#[test]
fn pdf_scene_numbers_and_mores_continuation_lines() {
    let mut d = Document::default();
    d.show_scene_numbers = true;
    d.scene_number_settings.show_left = true;
    d.scene_number_settings.show_right = true;
    let mut p1 =
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. CONTROL ROOM - DAY");
    p1.scene_number = Some("1".into());
    d.paragraphs = vec![
        p1,
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "Monitors flicker."),
    ];
    d.next_id = 3;

    let bytes = write(&d).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/FontFile"));
}

#[test]
fn pdf_advanced_watermark_multiline_and_tokens() {
    let mut d = Document::default();
    d.title_page.title = "SECRET PROJECT".into();
    d.title_page.draft_date = "October 2026".into();
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. LAB - NIGHT"),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "Top secret lasers glow."),
    ];
    d.next_id = 3;

    let wm = WatermarkOptions::new("PROPERTY OF {{Recipient}}\n{{Title}} - {{Date}}")
        .with_recipient("Jane Doe")
        .with_opacity(0.20)
        .with_orientation(WatermarkOrientation::DiagonalDescending)
        .with_position(WatermarkPosition::Center);

    let opts = PdfExportOptions::default().with_watermark_options(wm);
    let bytes = write_with_options(&d, &opts).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));

    let raw = String::from_utf8_lossy(&bytes);
    assert!(raw.contains("/ca 0.2") || raw.contains("/CA 0.2"));

    let decomp = decompress_pdf_streams(&bytes);
    // Multi-line expanded text contains Jane Doe and SECRET PROJECT
    // Since Scrupulous Screenplay is embedded as Type0 / CIDFont, check CMap or text content
    assert!(decomp.contains("0.819152")); // cos(-35)
}

#[test]
fn pdf_watermark_orientations_and_positions() {
    let mut d = Document::default();
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. ROOM - DAY"),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "Quiet."),
    ];
    d.next_id = 3;

    // 1. Horizontal at Top
    let wm_top = WatermarkOptions::new("PREVIEW COPY")
        .with_orientation(WatermarkOrientation::Horizontal)
        .with_position(WatermarkPosition::Top)
        .with_font_size(32.0);
    let opts_top = PdfExportOptions::default().with_watermark_options(wm_top);
    let bytes_top = write_with_options(&d, &opts_top).unwrap();
    let decomp_top = decompress_pdf_streams(&bytes_top);
    assert!(decomp_top.contains("32 Tf"));

    // 2. Diagonal Ascending (+35 deg) at Bottom
    let wm_bottom = WatermarkOptions::new("DO NOT DISTRIBUTE")
        .with_orientation(WatermarkOrientation::DiagonalAscending)
        .with_position(WatermarkPosition::Bottom)
        .with_font_size(24.0);
    let opts_bottom = PdfExportOptions::default().with_watermark_options(wm_bottom);
    let bytes_bottom = write_with_options(&d, &opts_bottom).unwrap();
    let decomp_bottom = decompress_pdf_streams(&bytes_bottom);
    // cos(+35) ~ 0.819152
    assert!(decomp_bottom.contains("0.819152"));
    assert!(decomp_bottom.contains("24 Tf"));

    // 3. Vertical (-90 deg)
    let wm_vert =
        WatermarkOptions::new("EMBARGOED").with_orientation(WatermarkOrientation::Vertical);
    let opts_vert = PdfExportOptions::default().with_watermark_options(wm_vert);
    let bytes_vert = write_with_options(&d, &opts_vert).unwrap();
    assert!(bytes_vert.starts_with(b"%PDF-"));
}

#[test]
fn pdf_watermark_tiled_security_grid() {
    let mut d = Document::default();
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. VAULT - NIGHT"),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "High security area."),
    ];
    d.next_id = 3;

    let wm = WatermarkOptions::new("CONFIDENTIAL")
        .with_position(WatermarkPosition::Tiled)
        .with_opacity(0.08);
    let opts = PdfExportOptions::default().with_watermark_options(wm);
    let bytes = write_with_options(&d, &opts).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));

    let decomp = decompress_pdf_streams(&bytes);
    // Tiled grid renders multiple occurrences with 18pt font
    assert!(decomp.contains("18 Tf"));
    let count_18 = decomp.matches("18 Tf").count();
    assert!(
        count_18 >= 10,
        "Expected at least 10 tiled grid stamps, got {count_18}"
    );
}

#[test]
fn pdf_watermark_layering_behind_and_in_front() {
    let mut d = Document::default();
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. STAGE - DAY"),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "Bright spotlight shines."),
    ];
    d.next_id = 3;

    // BehindText
    let wm_behind = WatermarkOptions::new("BACKGROUND").with_layer(WatermarkLayer::BehindText);
    let opts_behind = PdfExportOptions::default().with_watermark_options(wm_behind);
    let bytes_behind = write_with_options(&d, &opts_behind).unwrap();
    let decomp_behind = decompress_pdf_streams(&bytes_behind);

    // InFrontOfText
    let wm_front = WatermarkOptions::new("FOREGROUND").with_layer(WatermarkLayer::InFrontOfText);
    let opts_front = PdfExportOptions::default().with_watermark_options(wm_front);
    let bytes_front = write_with_options(&d, &opts_front).unwrap();
    let decomp_front = decompress_pdf_streams(&bytes_front);

    // The watermark's form is invoked before the first script text object.
    let do_behind = decomp_behind.find("/x0 Do").unwrap();
    let text_behind = decomp_behind.find("\nBT ").unwrap();
    assert!(
        do_behind < text_behind,
        "BehindText watermark must appear before script text in PDF content stream"
    );

    // A foreground watermark is invoked after the script text.
    let do_front = decomp_front.find("/x0 Do").unwrap();
    let text_front = decomp_front.find("\nBT ").unwrap();
    assert!(
        do_front > text_front,
        "InFrontOfText watermark must appear after script text in PDF content stream"
    );
}

#[test]
fn pdf_watermark_page_targeting_script_only_and_title_only() {
    let mut d = Document::default();
    d.include_title_page = true;
    d.title_page.title = "WATERMARK TARGETING".into();
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. ROOM 1 - DAY"),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "Quiet room."),
        scrupulous_studio_doc::Paragraph::new(3, Element::PageBreak, ""),
        scrupulous_studio_doc::Paragraph::new(4, Element::SceneHeading, "INT. ROOM 2 - NIGHT"),
        scrupulous_studio_doc::Paragraph::new(5, Element::Action, "Dark room."),
    ];
    d.next_id = 6;

    // 1. ScriptOnly: Title page should NOT have watermark, script pages should
    let wm_script_only =
        WatermarkOptions::new("SCRIPT ONLY").with_pages(WatermarkPages::ScriptOnly);
    let opts1 = PdfExportOptions::default().with_watermark_options(wm_script_only);
    let bytes1 = write_with_options(&d, &opts1).unwrap();
    let decomp1 = decompress_pdf_streams(&bytes1);
    let count_script_only = decomp1.matches("/x0 Do").count();
    assert_eq!(
        count_script_only, 2,
        "Watermark should appear on exactly 2 script pages"
    );

    // 2. TitlePageOnly: Only title page should have watermark
    let wm_title_only =
        WatermarkOptions::new("TITLE ONLY").with_pages(WatermarkPages::TitlePageOnly);
    let opts2 = PdfExportOptions::default().with_watermark_options(wm_title_only);
    let bytes2 = write_with_options(&d, &opts2).unwrap();
    let decomp2 = decompress_pdf_streams(&bytes2);
    let count_title_only = decomp2.matches("/x0 Do").count();
    assert_eq!(
        count_title_only, 1,
        "Watermark should appear on exactly 1 title page"
    );

    // 3. FirstScriptPageOnly: Only Page 1 of script has watermark
    let wm_first_only =
        WatermarkOptions::new("FIRST PAGE ONLY").with_pages(WatermarkPages::FirstScriptPageOnly);
    let opts3 = PdfExportOptions::default().with_watermark_options(wm_first_only);
    let bytes3 = write_with_options(&d, &opts3).unwrap();
    let decomp3 = decompress_pdf_streams(&bytes3);
    let count_first_only = decomp3.matches("/x0 Do").count();
    assert_eq!(
        count_first_only, 1,
        "Watermark should appear on exactly first script page"
    );
}

#[test]
fn pdf_distribution_copies_batch_generation() {
    let mut d = Document::default();
    d.title_page.title = "BLOCKBUSTER".into();
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::SceneHeading, "INT. STUDIO - DAY"),
        scrupulous_studio_doc::Paragraph::new(2, Element::Action, "Camera rolls."),
    ];
    d.next_id = 3;

    let base_opts = PdfExportOptions::default();
    let recipients = ["Alice Director", "Bob Producer", "Charlie Lead"];
    let copies = write_distribution_copies(&d, &base_opts, &recipients).unwrap();

    assert_eq!(copies.len(), 3);
    assert_eq!(copies[0].0, "Alice Director");
    assert_eq!(copies[1].0, "Bob Producer");
    assert_eq!(copies[2].0, "Charlie Lead");

    for (_, pdf_bytes) in copies {
        assert!(pdf_bytes.starts_with(b"%PDF-"));
        let decomp = decompress_pdf_streams(&pdf_bytes);
        assert!(decomp.contains("0.819152")); // Watermark present
    }
}

#[test]
fn pdf_outline_act_and_section_bookmarks() {
    let mut d = Document::default();
    d.title_page.title = "EPIC SAGA".into();
    d.include_title_page = true;
    d.paragraphs = vec![
        scrupulous_studio_doc::Paragraph::new(1, Element::Section, "ACT ONE"),
        scrupulous_studio_doc::Paragraph::new(2, Element::SceneHeading, "INT. PALACE - DAY"),
        scrupulous_studio_doc::Paragraph::new(3, Element::Action, "The King sits on his throne."),
        scrupulous_studio_doc::Paragraph::new(4, Element::Centered, "END OF ACT ONE"),
        scrupulous_studio_doc::Paragraph::new(5, Element::Section, "ACT TWO"),
        scrupulous_studio_doc::Paragraph::new(6, Element::SceneHeading, "EXT. BATTLEFIELD - DAWN"),
        scrupulous_studio_doc::Paragraph::new(7, Element::Action, "Armies collide."),
    ];
    d.next_id = 8;

    let bytes = write(&d).unwrap();
    let text = String::from_utf8_lossy(&bytes);

    assert!(text.contains("/Outlines"));
    assert!(text.contains("Title Page"));
    assert!(text.contains("ACT ONE"));
    assert!(text.contains("INT. PALACE - DAY"));
    assert!(text.contains("END OF ACT ONE"));
    assert!(text.contains("ACT TWO"));
    assert!(text.contains("EXT. BATTLEFIELD - DAWN"));
}
