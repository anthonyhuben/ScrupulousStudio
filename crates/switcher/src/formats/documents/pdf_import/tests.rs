use super::*;

#[test]
fn centered_cover_credits_ignore_staff_columns_and_legal_notices() {
    let placed = |x, y, text: &str| LineFragment {
        min_x: x,
        y,
        text: text.into(),
        style: TextStyle::default(),
        style_ranges: Vec::new(),
    };
    let lines = vec![
        placed(73.0, 70.0, "Executive Producers:"),
        placed(73.0, 85.0, "A Producer 04/03/01 BLUE"),
        placed(460.0, 95.0, "REVISED:"),
        placed(267.0, 220.0, "SAMPLE SERIES"),
        placed(260.0, 250.0, "\"A Pilot\""),
        placed(296.0, 360.0, "Story by"),
        placed(275.0, 390.0, "First Writer"),
        placed(285.0, 470.0, "Teleplay by"),
        placed(275.0, 500.0, "Second Writer"),
        placed(72.0, 627.0, "Production Company: FINAL SHOOTING SCRIPT"),
        placed(72.0, 641.0, "Company MARCH 5, 2002"),
        placed(72.0, 680.0, "Copyright. All rights reserved."),
    ];
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.title, "SAMPLE SERIES\n\"A Pilot\"");
    assert_eq!(doc.title_page.credit, "Teleplay by");
    assert_eq!(doc.title_page.author, "Second Writer");
    assert_eq!(doc.title_page.source, "Story by\nFirst Writer");
    assert_eq!(doc.title_page.draft_date, "March 5, 2002");
    assert!(doc.title_page.contact.is_empty());
}

#[test]
fn cover_credit_and_day_first_dates_are_recognized() {
    let lines = [
        ("SAMPLE SERIES", 200.0),
        ("Created & Written by", 250.0),
        ("A Writer", 275.0),
        ("22nd August 2022", 320.0),
    ]
    .map(|(text, y)| LineFragment {
        min_x: 250.0,
        y,
        text: text.into(),
        style: TextStyle::default(),
        style_ranges: Vec::new(),
    });
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.credit, "Created & Written by");
    assert_eq!(doc.title_page.author, "A Writer");
    assert_eq!(doc.title_page.draft_date, "22nd August 2022");
}

#[test]
fn cover_ownership_notice_keeps_nearby_contact_separate() {
    let lines = [
        (260.0, 220.0, "SAMPLE SCRIPT"),
        (
            84.0,
            630.0,
            "This material is the property of Example Company.",
        ),
        (82.0, 645.0, "Authorized distribution in writing only."),
        (90.0, 660.0, "Retain this notice with every reproduction."),
        (255.0, 674.0, "Restricted."),
        (129.0, 690.0, "© Example Company. All rights reserved."),
        (84.0, 712.0, "writer@example.test"),
    ]
    .map(|(min_x, y, text)| LineFragment {
        min_x,
        y,
        text: text.into(),
        style: Default::default(),
        style_ranges: Vec::new(),
    });
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.contact, "writer@example.test");
}

#[test]
fn shooting_cover_preserves_the_current_date_and_primary_writing_credit() {
    let lines = [
        (260.0, 210.0, "NORTH POINT"),
        (280.0, 260.0, "Story by"),
        (270.0, 280.0, "First Writer"),
        (265.0, 300.0, "Story revisions by"),
        (270.0, 320.0, "Revision Writer"),
        (275.0, 365.0, "Teleplay by"),
        (265.0, 385.0, "Second Writer"),
        (235.0, 420.0, "BLUE SHOOTING SCRIPT"),
        (235.0, 435.0, "17th Decemeber 2022"),
        (375.0, 545.0, "Full Pink 21/11/22"),
        (375.0, 560.0, "Blue Pgs: 1,3,4-5 12/12/22"),
    ]
    .map(|(min_x, y, text)| LineFragment {
        min_x,
        y,
        text: text.into(),
        style: Default::default(),
        style_ranges: Vec::new(),
    });
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.title, "NORTH POINT");
    assert_eq!(doc.title_page.author, "Second Writer");
    assert_eq!(doc.title_page.source, "Story by\nFirst Writer");
    assert_eq!(doc.title_page.draft_date, "17th December 2022");
    assert_eq!(
        find_date_in_str("Full Blue Nov 22/02"),
        Some("Nov 22/02".into())
    );
}

#[test]
fn dates_at_the_right_margin_keep_positioned_digits() {
    let tokens = [
        (365.0, "BLUE DRAFT:"),
        (490.0, "17/"),
        (511.6, "12"),
        (526.0, "/"),
        (533.2, "22"),
        (575.0, "*"),
    ]
    .map(|(x, text)| TextToken {
        x,
        y: 520.0,
        char_width: 7.2,
        text: text.into(),
        geometry: None,
        style: Default::default(),
        underlines: Vec::new(),
    })
    .to_vec();
    let text = group_tokens_into_lines(tokens, 792.0)
        .into_iter()
        .map(|line| line.text)
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(find_date_in_str(&text), Some("17/12/22".into()));
    assert!(!text.contains('*'));
}

#[test]
fn treatment_pdf_keeps_the_first_page_prose_and_reassembles_printed_wraps() {
    let opening: &[(f32, f32, &str)] = &[
        (245.0, 45.0, "NORTH POINT 1."),
        (245.0, 90.0, "\"The Island\""),
        (250.0, 110.0, "Story Outline"),
        (260.0, 123.0, "By A. Writer"),
        (250.0, 136.0, "Nov 22/02"),
        (
            90.0,
            170.0,
            "A lighthouse keeper returns after a year at sea",
        ),
        (
            90.0,
            194.0,
            "and finds a box on the bridge beside the blinking light.",
        ),
        (
            126.0,
            218.0,
            "Inside the box, a notebook describes the island.",
        ),
        (90.0, 242.0, "The handwriting looks like her own."),
        (90.0, 285.0, "TEASER:"),
        (
            90.0,
            310.0,
            "1. INT. LIGHTHOUSE - DAY . She studies the notebook",
        ),
        (
            126.0,
            334.0,
            "and photographs the markings to send by radio.",
        ),
        (
            90.0,
            710.0,
            "She follows the path across the empty harbor to",
        ),
    ];
    let second: &[(f32, f32, &str)] = &[
        (245.0, 45.0, "NORTH POINT 2."),
        (90.0, 94.0, "find the signal lamp still burning."),
        (
            90.0,
            140.0,
            "2. A voice calls out from behind the lighthouse.",
        ),
        (
            108.0,
            164.0,
            "She turns and shines the lamp toward the sound.",
        ),
    ];
    let third: &[(f32, f32, &str)] = &[
        (245.0, 45.0, "NORTH POINT 3."),
        (90.0, 94.0, "The lamp flickers and the voice goes quiet."),
    ];
    let pdf = positioned_pdf(&[opening, second, third]);
    let mut continued = false;
    let (doc, page_count) = read_with_updates(&pdf, |event| {
        if let PdfImportEvent::ScreenplayPage {
            index: 1, elements, ..
        } = event
        {
            continued = elements
                .iter()
                .any(|element| element.continued_from_previous_page);
        }
        true
    })
    .unwrap();
    assert_eq!(page_count, Some(3));
    assert!(continued);
    assert_eq!(doc.title_page.title, "NORTH POINT\n\"The Island\"");
    assert_eq!(doc.title_page.author, "A. Writer");
    assert_eq!(doc.title_page.draft_date, "Nov 22/02");
    let paragraphs = doc
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        paragraphs,
        [
            (
                Element::Action,
                "A lighthouse keeper returns after a year at sea and finds a box on the bridge beside the blinking light."
            ),
            (
                Element::Action,
                "Inside the box, a notebook describes the island. The handwriting looks like her own."
            ),
            (Element::Centered, "TEASER:"),
            (Element::SceneHeading, "INT. LIGHTHOUSE - DAY"),
            (
                Element::Action,
                "She studies the notebook and photographs the markings to send by radio."
            ),
            (
                Element::Action,
                "She follows the path across the empty harbor to find the signal lamp still burning."
            ),
            (
                Element::Action,
                "2. A voice calls out from behind the lighthouse. She turns and shines the lamp toward the sound."
            ),
            (
                Element::Action,
                "The lamp flickers and the voice goes quiet."
            ),
        ]
    );
    assert_eq!(doc.paragraphs[3].scene_number.as_deref(), Some("1"));
}

#[test]
fn production_pdf_removes_changing_headers_and_keeps_numbered_camera_setups() {
    let cover = &[
        (245.0, 250.0, "HARBOR WATCH"),
        (264.0, 285.0, "Written by"),
        (272.0, 309.0, "A. Writer"),
    ];
    let opening = &[
        (116.0, 34.0, "HARBOR WATCH - TEASER - 4/2/05 - BLUE 1."),
        (266.0, 91.0, "TEASER"),
        (54.0, 140.0, "6A"),
        (95.0, 140.0, "EXT. HARBOR - NIGHT"),
        (554.0, 140.0, "6A"),
        (
            95.0,
            710.0,
            "Mara follows the trail past the rocks and toward",
        ),
    ];
    let revised = &[
        (95.0, 34.0, "HARBOR WATCH - ACT ONE - 4/11/05 - PINK-2 2A."),
        (54.0, 64.0, "6A CONTINUED: (2) 6A"),
        (95.0, 91.0, "the buoy that marks the harbor entrance."),
        (54.0, 128.0, "7A"),
        (95.0, 128.0, "THE BELL IN THE TOWER"),
        (554.0, 128.0, "7A"),
        (95.0, 155.0, "Ringing in the dark."),
        (54.0, 183.0, "7T2"),
        (95.0, 183.0, "RESUME TOWER"),
        (54.0, 210.0, "8"),
        (95.0, 210.0, "SCENE DELETED."),
    ];
    let ending = &[
        (173.0, 34.0, "HARBOR WATCH - ACT TWO - 4/15/05 - GREEN 3."),
        (95.0, 95.0, "Mara shuts the door."),
    ];
    let pdf = positioned_pdf(&[cover, opening, revised, ending]);
    let mut wrapped = None;
    let (doc, _) = read_with_updates(&pdf, |event| {
        if let PdfImportEvent::ScreenplayPage {
            index: 2, elements, ..
        } = event
        {
            wrapped = elements
                .iter()
                .find(|element| element.continued_from_previous_page)
                .map(|element| element.text.clone());
        }
        true
    })
    .unwrap();
    assert_eq!(
        wrapped.as_deref(),
        Some(
            "Mara follows the trail past the rocks and toward the buoy that marks the harbor entrance."
        )
    );
    let headings = doc
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::SceneHeading)
        .map(|p| {
            (
                p.scene_number.as_deref().unwrap_or(""),
                p.text.as_str(),
                p.omitted,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        headings,
        [
            ("6A", "EXT. HARBOR - NIGHT", false),
            ("7A", "THE BELL IN THE TOWER", false),
            ("7T2", "RESUME TOWER", false),
            ("8", "OMITTED", true),
        ]
    );
    assert!(
        doc.paragraphs
            .iter()
            .all(|p| !p.text.contains("HARBOR WATCH") && !p.text.contains("CONTINUED"))
    );
}

fn positioned_pdf(pages: &[&[(f32, f32, &str)]]) -> Vec<u8> {
    use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};

    let mut pdf = Pdf::new();
    let root = Ref::new(1);
    let tree = Ref::new(2);
    let font = Ref::new(3);
    let page_ids = (4..4 + 2 * pages.len() as i32).step_by(2);
    pdf.catalog(root).pages(tree);
    pdf.pages(tree)
        .kids(page_ids.clone().map(Ref::new))
        .count(pages.len() as i32);
    pdf.type1_font(font).base_font(Name(b"Courier"));
    for (id, &lines) in page_ids.zip(pages) {
        let stream = Ref::new(id + 1);
        let mut page = pdf.page(Ref::new(id));
        page.parent(tree)
            .media_box(Rect::new(0.0, 0.0, 612.0, 792.0))
            .contents(stream);
        page.resources().fonts().pair(Name(b"F1"), font);
        page.finish();
        let mut content = Content::new();
        for &(x, y, text) in lines {
            content
                .begin_text()
                .set_font(Name(b"F1"), 12.0)
                .set_text_matrix([1.0, 0.0, 0.0, 1.0, x, 792.0 - y])
                .show(Str(text.as_bytes()))
                .end_text();
        }
        pdf.stream(stream, &content.finish());
    }
    pdf.finish()
}

#[test]
fn visual_openings_and_camera_treatments_are_structural() {
    let (number, heading, _) = parse_scene_heading("1 BLACK. VOICEMAIL.").unwrap();
    assert_eq!(number.as_deref(), Some("1"));
    assert_eq!(heading, "BLACK. VOICEMAIL.");
    assert!(is_shot("PERSON - SLOW MOTION"));
    assert!(is_shot("SUBLIMINAL FLASH - LOOKING UP"));
    assert!(!is_shot("He walks in slow motion."));
    assert!(!is_scene_heading("The room goes black."));
}

#[test]
fn page_margins_preserve_dialogue_with_dates_and_numbers() {
    for text in [
        "I saw her in March.",
        "We leave at 3",
        "The draft is on my desk.",
        "He revised the plan yesterday.",
    ] {
        assert!(!is_page_header_or_noise(text, 180.0), "{text}");
    }
    for text in ["BLUE REVISED 12.", "PAGE 12", "03/05/02", "MARCH 5, 2002"] {
        assert!(is_page_header_or_noise(text, 180.0), "{text}");
    }
}

#[test]
fn markdown_links_are_clickable_in_exported_pdf() {
    let doc = crate::markdown::read("Open [the guide](https://example.test/guide).").unwrap();
    let pdf = crate::pdf::write(&doc).unwrap();
    let objects = pdf_structure::index_objects(&pdf);
    assert!(objects.values().any(|object| {
        find_subsequence(object, b"/Subtype/Link").is_some()
            && find_subsequence(object, b"https://example.test/guide").is_some()
    }));
}

#[test]
fn credited_author_near_the_cover_footer_is_not_contact_information() {
    let line = |y, text: &str| LineFragment {
        style_ranges: Vec::new(),
        y,
        min_x: 72.0,
        text: text.into(),
        style: Default::default(),
    };
    let mut doc = Document::default();
    extract_title_page(
        &[
            line(340.0, "MY MASTER, THE AUTHOR"),
            line(380.0, "PROD. # 4258"),
            line(714.0, "REVISED FINAL DRAFT"),
            line(740.0, "Written by:"),
            line(751.0, "Sidney Sheldon"),
        ],
        &mut doc,
    );
    assert_eq!(doc.title_page.title, "MY MASTER, THE AUTHOR");
    assert_eq!(doc.title_page.author, "Sidney Sheldon");
    assert_eq!(doc.title_page.credit, "Written by:");
    assert!(doc.title_page.contact.is_empty());
}

#[test]
fn macroman_octals_decode_correctly() {
    let raw = b"don\\325t \\320 \\322quote\\323";
    let s = decode_pdf_literal(raw, None, None);
    assert_eq!(s, "don’t – “quote”");
}

#[test]
fn invalid_pdf_header_is_rejected() {
    assert!(read(b"not a pdf").is_err());
}

#[test]
fn native_pdf_live_progress_retains_page_order_text_and_legacy_progress() {
    use crate::pdf_import::{PdfImportEvent, PdfImportStage};
    let mut source = Document::default();
    source.paragraphs = vec![scrupulous_studio_doc::Paragraph::new(
        1,
        Element::Action,
        "The door opens.",
    )];
    let bytes = crate::pdf::write(&source).unwrap();
    let mut starts = 0;
    let mut completions = 0;
    let mut saw_text = false;
    let mut saw_assembly = false;
    let (document, _) = read_with_updates(&bytes, |event| {
        match event {
            PdfImportEvent::PageStarted { index, .. } => {
                assert_eq!(index, starts);
                starts += 1;
            }
            PdfImportEvent::Text {
                lines,
                final_text: true,
                ..
            } => {
                assert!(starts > completions);
                saw_text |= lines.iter().any(|line| line.text.contains("door opens"));
            }
            PdfImportEvent::PageFinished => {
                completions += 1;
            }
            PdfImportEvent::Stage(PdfImportStage::AssemblingScreenplay) => {
                saw_assembly = true;
            }
            _ => {}
        }
        true
    })
    .unwrap();
    assert!(saw_text && saw_assembly);
    assert_eq!(starts, completions);
    assert!(
        document
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.text.contains("door opens"))
    );
    let mut legacy = Vec::new();
    read_with_progress(&bytes, |done, total| legacy.push((done, total))).unwrap();
    assert_eq!(legacy, [(0, 1), (1, 1)]);
}

#[test]
fn sitcom_scene_labels_and_production_headers_are_structural() {
    for (label, number) in [("A(1)", "A(1)"), ("c(14A)", "C(14A)"), ("(2)", "2")] {
        let (scene_number, heading, _) =
            parse_scene_heading(&format!("{label} INT. KITCHEN - DAY")).unwrap();
        assert_eq!(scene_number.as_deref(), Some(number));
        assert_eq!(heading, "INT. KITCHEN - DAY");
    }
    assert!(!is_scene_number_token("GUEST (V.O.)"));
    assert!(is_page_header_or_noise("#1004 39a.", 72.0));
    assert!(is_page_header_or_noise("(H)", 490.0));
    assert!(!is_page_header_or_noise("(H)", 140.0));
}

#[test]
fn cmap_entries_are_parsed_without_line_breaks() {
    let cmap = parse_single_cmap(
        b"1 beginbfchar <0001> <0041> <0002> <0042> endbfchar \
          2 beginbfrange <0003> <0005> <0061> <0010> <0012> [<0044> <0045> <0046>] endbfrange",
    );

    assert_eq!(cmap.get(&1).as_deref(), Some("A"));
    assert_eq!(cmap.get(&2).as_deref(), Some("B"));
    assert_eq!(cmap.get(&3).as_deref(), Some("a"));
    assert_eq!(cmap.get(&5).as_deref(), Some("c"));
    assert_eq!(cmap.get(&16).as_deref(), Some("D"));
    assert_eq!(cmap.get(&18).as_deref(), Some("F"));
}

#[test]
fn full_range_unicode_maps_keep_high_codes_in_searchable_covers() {
    let objects = BTreeMap::from([(
        1,
        b"<< /BaseFont /GlyphLessFont /Encoding /Identity-H /Subtype /Type0 /ToUnicode 2 0 R /Type /Font >>".to_vec(),
    )]);
    let fonts = BTreeMap::from([(
        "F1".into(),
        build_font_object_info_map(&objects).remove(&1).unwrap(),
    )]);
    let cmaps = BTreeMap::from([(
        2,
        parse_single_cmap(
            b"1 begincodespacerange <0000> <FFFF> endcodespacerange
            1 beginbfrange <0000> <FFFF> <0000> endbfrange",
        ),
    )]);
    let tokens = parse_content_stream(
        b"BT /F1 92 Tf 3 Tr 1 0 0 1 100 400 Tm <00416F22> Tj ET",
        &fonts,
        &cmaps,
        792.0,
    );
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].text, "A漢");
}

#[test]
fn one_byte_cmap_decodes_unicode_sequences() {
    let cmap = parse_single_cmap(
        b"1 begincodespacerange <00><FF> endcodespacerange \
          2 beginbfchar <21><0009 000d 0020 00a0> <41><0041> endbfchar",
    );

    assert_eq!(decode_pdf_literal(b"A!A", None, Some(&cmap)), "A A");
}

#[test]
fn cmap_distinguishes_code_widths_and_expands_multicharacter_ranges() {
    let cmap = parse_single_cmap(
        b"2 begincodespacerange <01> <7F> <0000> <00FF> endcodespacerange
          3 beginbfchar <01> <0041> <0001> <0042> <07> <D83DDE00> endbfchar
          1 beginbfrange <05> <06> <006600660069> endbfrange",
    );
    assert_eq!(
        decode_pdf_hex(b"010001050607", None, Some(&cmap)),
        "ABffiffj😀"
    );
    assert_eq!(decode_pdf_hex(b"412", None, None), "A ");
    assert_eq!(decode_pdf_hex(b"FEFFD83DDE00", None, None), "😀");
    assert_eq!(
        decode_pdf_literal(b"north\\\r\npoint", None, None),
        "northpoint"
    );
}

#[test]
fn simple_font_differences_supply_unmapped_glyphs_and_encoded_widths() {
    let objects = BTreeMap::from([(
        1,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Example
            /FirstChar 1 /LastChar 3 /Widths [250 500 400]
            /Encoding << /Differences [1 /i/Aacute/uni0153] >>
            /ToUnicode 2 0 R >>"
            .to_vec(),
    )]);
    let fonts = BTreeMap::from([(
        "F1".into(),
        build_font_object_info_map(&objects).remove(&1).unwrap(),
    )]);
    let cmaps = BTreeMap::from([(
        2,
        parse_single_cmap(
            b"1 begincodespacerange <01> <03> endcodespacerange
            1 beginbfchar <01> <0069> endbfchar",
        ),
    )]);
    let stream = b"BT /F1 12 Tf 1 0 0 1 72 700 Tm <01> Tj <02> Tj <03> Tj ET";
    let tokens = parse_content_stream(stream, &fonts, &cmaps, 792.0);
    assert_eq!(
        tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>(),
        ["i", "Á", "œ"]
    );
    assert!((tokens[1].x - 75.0).abs() < 0.01);
    assert!((tokens[2].x - 81.0).abs() < 0.01);
    assert_eq!(group_tokens_into_lines(tokens, 792.0)[0].text, "iÁœ");
}

#[test]
fn cid_glyph_geometry_preserves_spacing_and_underline_for_a_ligature() {
    let objects = BTreeMap::from([
        (
            1,
            b"<< /Subtype /Type0 /Encoding /Identity-H
            /DescendantFonts [2 0 R] /ToUnicode 3 0 R /Type /Font >>"
                .to_vec(),
        ),
        (
            2,
            b"<< /Type /Font /Subtype /CIDFontType2
            /DW 1000 /W [65 [500] 66 67 750] >>"
                .to_vec(),
        ),
    ]);
    let fonts = BTreeMap::from([(
        "F1".into(),
        build_font_object_info_map(&objects).remove(&1).unwrap(),
    )]);
    let cmaps = BTreeMap::from([(
        3,
        parse_single_cmap(
            b"1 begincodespacerange <0041> <0044> endcodespacerange
            3 beginbfchar <0041> <FB03> <0042> <00E9> <0044> <003F> endbfchar",
        ),
    )]);
    let stream = b"72 699 m 76.8 699 l S
        BT /F1 12 Tf 1 Tc 80 Tz 1 0 0 1 72 700 Tm <0041> Tj <0042> Tj <0044> Tj ET";
    let tokens = parse_content_stream(stream, &fonts, &cmaps, 792.0);
    assert!((tokens[1].x - 77.6).abs() < 0.01);
    assert!((tokens[2].x - 85.6).abs() < 0.01);
    assert!((tokens[2].end_x() - 95.2).abs() < 0.01);
    let lines = group_tokens_into_lines(tokens, 792.0);
    assert_eq!(lines[0].text, "ffié?");
    assert_eq!(lines[0].style_ranges.len(), 1);
    let range = lines[0].style_ranges[0];
    assert_eq!(
        (range.start, range.end, range.style.underline),
        (0, 3, true)
    );
}

#[test]
fn standard_font_spacing_survives_a_font_change() {
    let objects = BTreeMap::from([
        (
            1,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Italic /Encoding /MacRomanEncoding >>".to_vec(),
        ),
        (2, b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Bold >>".to_vec()),
    ]);
    let mut by_object = build_font_object_info_map(&objects);
    let fonts = BTreeMap::from([
        ("F1".into(), by_object.remove(&1).unwrap()),
        ("F2".into(), by_object.remove(&2).unwrap()),
    ]);
    let stream = b"BT /F1 12 Tf 1 0 0 1 72 700 Tm (little?) Tj
        /F2 12 Tf 1 0 0 1 104 700 Tm (Continue.) Tj ET";
    let tokens = parse_content_stream(stream, &fonts, &BTreeMap::new(), 792.0);
    let lines = group_tokens_into_lines(tokens, 792.0);
    assert_eq!(lines[0].text, "little? Continue.");
    assert!(
        lines[0]
            .style_ranges
            .iter()
            .any(|range| range.start == 8 && range.style.bold)
    );
    assert!(
        lines[0]
            .style_ranges
            .iter()
            .any(|range| range.end == 7 && range.style.italic)
    );
}

#[test]
fn title_page_secondary_credits_do_not_become_authors() {
    let lines = [
        LineFragment {
            style_ranges: Vec::new(),
            y: 100.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "The Birthday".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 200.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Written by".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 220.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Donald Todd".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 250.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Directed by".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 270.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Dennie Gordon".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 300.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "FINAL SCRIPT".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 310.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "EP: Carina MacKenzie".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 315.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "NW/EP: Emily Lockhart".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 320.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "//".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 330.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "5/30/08".into(),
        },
    ];
    let mut document = Document::default();

    extract_title_page(&lines, &mut document);

    assert_eq!(document.title_page.author, "Donald Todd");
    assert_eq!(document.title_page.draft_date, "5/30/08");
    assert!(!document.title_page.author.contains("Dennie Gordon"));
    assert!(!document.title_page.author.contains("Carina MacKenzie"));
    assert!(!document.title_page.author.contains("Emily Lockhart"));
    assert!(!document.title_page.contact.contains("//"));
}

#[test]
fn title_page_ignores_episode_ids_and_revision_page_legends() {
    let lines = [
        LineFragment {
            style_ranges: Vec::new(),
            y: 333.0,
            min_x: 266.0,
            style: TextStyle::default(),
            text: "Episode 101".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 377.0,
            min_x: 259.0,
            style: TextStyle::default(),
            text: "“Chapter One".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 574.0,
            min_x: 331.0,
            style: TextStyle::default(),
            text: "Yellow Pages: 13 October 2020".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 600.0,
            min_x: 309.0,
            style: TextStyle::default(),
            text: "Goldenrod Pages: 06 January 2021".into(),
        },
    ];
    let mut document = Document::default();

    extract_title_page(&lines, &mut document);

    assert_eq!(document.title_page.title, "“Chapter One”");
    assert!(!document.title_page.contact.contains("Pages"));
}

#[test]
fn title_page_repairs_joined_credit_and_source_words() {
    let lines = [
        LineFragment {
            style_ranges: Vec::new(),
            y: 286.0,
            min_x: 265.0,
            style: TextStyle::default(),
            text: "THE UMBRELLA ACADEMY".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 370.0,
            min_x: 148.0,
            style: TextStyle::default(),
            text: "Episode One: We Only See Each Other at Weddings and Funerals".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 406.0,
            min_x: 277.0,
            style: TextStyle::default(),
            text: "WrittenBy:".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 420.0,
            min_x: 273.0,
            style: TextStyle::default(),
            text: "Jeremy Slater".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 471.0,
            min_x: 224.0,
            style: TextStyle::default(),
            text: "Based onThe Umbrella Academy".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 485.0,
            min_x: 234.0,
            style: TextStyle::default(),
            text: "by Gerard Way & Gabriel Ba".into(),
        },
    ];
    let mut document = Document::default();

    extract_title_page(&lines, &mut document);

    assert_eq!(
        document.title_page.title,
        "THE UMBRELLA ACADEMY\nEpisode One: We Only See Each Other at Weddings and Funerals"
    );
    assert_eq!(document.title_page.credit, "Written By:");
    assert_eq!(document.title_page.author, "Jeremy Slater");
    assert_eq!(
        document.title_page.source,
        "Based on The Umbrella Academy\nby Gerard Way & Gabriel Ba"
    );
}

#[test]
fn title_page_extracts_created_by_credit_and_source_before_writer_credit() {
    let lines = [
        LineFragment {
            style_ranges: Vec::new(),
            y: 100.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "SEX EDUCATION".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 130.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Episode One".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 160.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Written and created by".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 180.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Laurie Nunn".into(),
        },
    ];
    let mut document = Document::default();

    extract_title_page(&lines, &mut document);

    assert_eq!(document.title_page.title, "SEX EDUCATION\nEpisode One");
    assert_eq!(document.title_page.credit, "Written and created by");
    assert_eq!(document.title_page.author, "Laurie Nunn");
}

#[test]
fn title_page_extracts_source_lines_before_the_writer_credit() {
    let lines = [
        LineFragment {
            style_ranges: Vec::new(),
            y: 100.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "AN UNBELIEVABLE STORY OF RAPE".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 140.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Based on the article \"An Unbelievable Story of Rape\" by".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 160.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "T. Christian Miller and Ken Armstrong".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 200.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Teleplay by".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 220.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Michael Chabon and Ayelet Waldman".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 240.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Current revisions by".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 260.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: "Susannah Grant".into(),
        },
    ];
    let mut document = Document::default();

    extract_title_page(&lines, &mut document);

    assert_eq!(document.title_page.title, "AN UNBELIEVABLE STORY OF RAPE");
    assert_eq!(document.title_page.credit, "Teleplay by");
    assert_eq!(
        document.title_page.author,
        "Michael Chabon and Ayelet Waldman"
    );
    assert_eq!(
        document.title_page.source,
        "Based on the article \"An Unbelievable Story of Rape\" by\nT. Christian Miller and Ken Armstrong"
    );
    assert!(!document.title_page.author.contains("Susannah Grant"));
}

#[test]
fn metadata_titles_drop_filename_noise_and_date_suffixes() {
    assert_eq!(
        clean_pdf_info_title("NIGHTFLYERS (4-28-17).fdx").as_deref(),
        Some("NIGHTFLYERS")
    );
    assert_eq!(clean_pdf_info_title("merged-2.pdf"), None);
    assert_eq!(clean_pdf_info_title("Print"), None);
    assert!(has_readable_title_text("J.A.G."));
    assert!(!has_readable_title_text("NIGHTF/<ERS"));
}

#[test]
fn cleaned_pdf_metadata_repairs_corrupt_title_page_text() {
    let bytes = b"trailer << /Info 1 0 R >>";
    let objects = BTreeMap::from([(1, b"<< /Title (NIGHTFLYERS (4-28-17).fdx) >>".to_vec())]);
    let mut document = Document::default();
    document.title_page.title = "NIGHTF/<ERS".into();

    extract_info_metadata(bytes, &objects, &mut document);

    assert_eq!(document.title_page.title, "NIGHTFLYERS");
}

#[test]
fn positioned_word_gap_uses_embedded_glyph_advance() {
    let tokens = vec![
        TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: 204.769,
            y: 239.0,
            char_width: 12.48,
            style: TextStyle::default(),
            text: "s".into(),
        },
        TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: 221.0703,
            y: 239.0,
            char_width: 12.48,
            style: TextStyle::default(),
            text: "E".into(),
        },
    ];

    assert_eq!(group_tokens_into_lines(tokens, 792.0)[0].text, "s E");

    let within_word = vec![
        TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: 291.0,
            y: 267.0,
            char_width: 6.24,
            style: TextStyle::default(),
            text: "P".into(),
        },
        TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: 299.3906,
            y: 267.0,
            char_width: 6.24,
            style: TextStyle::default(),
            text: "i".into(),
        },
    ];

    assert_eq!(group_tokens_into_lines(within_word, 792.0)[0].text, "Pi");
}

#[test]
fn encrypted_pdf_reports_unsupported_security_mode() {
    let bytes = b"%PDF-1.7\n1 0 obj << /Filter/Standard /V 5 /R 6 /CF << /StdCF << /CFM/AESV3 >> >> >> endobj\ntrailer << /Encrypt 1 0 R >>\n%%EOF";

    let error = read(bytes).unwrap_err().to_string();
    let (_, diagnostics) = extraction_diagnostics(bytes).unwrap();

    assert!(error.contains("AES-256 PDF encryption (revision 6)"));
    assert_eq!(diagnostics.status(None), "encrypted_pdf_unsupported");
    assert_eq!(
        diagnostics.encryption.as_deref(),
        Some("AES-256 PDF encryption (revision 6)")
    );
}

#[test]
fn title_page_short_numeric_dates_are_recognized() {
    assert_eq!(find_date_in_str("5/30/08"), Some("5/30/08".into()));
    assert_eq!(find_date_in_str("10/31/2024"), Some("10/31/2024".into()));
    assert_eq!(find_date_in_str("May 19"), None);
    assert_eq!(
        find_date_in_str("October 24, 2014"),
        Some("October 24, 2014".into())
    );
}

#[test]
fn unreadable_pdf_title_metadata_is_rejected() {
    assert!(!has_readable_title_text(
        "ï*½”|½Ö×ø¶mâ++Å[PrÛö»…ÂÁ= ^Gú¦ë+97!& #¡\"!\"ãU”…"
    ));
    assert!(has_readable_title_text("BoJack Horseman: Higher Love"));
    assert!(!has_readable_title_text(
        "Dear Reader, Watson explores rare and outlandish cases on the vanguard of medicine, but every detail is scientifically accurate. Enjoy the story and keep your eyes peeled for Moriarty everywhere."
    ));
}

#[test]
fn pdf_info_network_suffix_is_not_a_draft_date() {
    let bytes = b"trailer << /Info 1 0 R >>";
    let objects = BTreeMap::from([(1, b"<< /Title (Watson - CBS) >>".to_vec())]);
    let mut document = Document::default();

    extract_info_metadata(bytes, &objects, &mut document);

    assert_eq!(document.title_page.title, "Watson - CBS");
    assert!(document.title_page.draft_date.is_empty());
}

#[test]
fn pdf_info_yearless_draft_date_requires_a_matching_cover_title() {
    let bytes = b"trailer << /Info 1 0 R >>";
    let objects = BTreeMap::from([(1, b"<< /Title (SAMPLE SCREENPLAY March 9th) >>".to_vec())]);
    let mut document = Document::default();
    document.title_page.title = "Sample Screenplay".into();

    extract_info_metadata(bytes, &objects, &mut document);

    assert_eq!(document.title_page.title, "Sample Screenplay");
    assert_eq!(document.title_page.draft_date, "March 9th");

    let mut document = Document::default();
    extract_info_metadata(bytes, &objects, &mut document);

    assert_eq!(document.title_page.title, "SAMPLE SCREENPLAY March 9th");
    assert!(document.title_page.draft_date.is_empty());
}

#[test]
fn graphics_transforms_preserve_text_run_positions() {
    let tokens = parse_content_stream(
        b"q 1 0 0 1 72 700 cm BT 11 0 0 11 0 0 Tm /F1 1 Tf (HELLO) Tj ET Q",
        &BTreeMap::new(),
        &BTreeMap::new(),
        792.0,
    );

    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].text, "HELLO");
    assert!((tokens[0].x - 72.0).abs() < 0.01);
    assert!((tokens[0].y - 92.0).abs() < 0.01);
}

#[test]
fn pdf_title_metadata_replaces_unreadable_title_page_text() {
    let bytes = b"trailer << /Info 1 0 R >>";
    let objects = BTreeMap::from([(1, b"<< /Title (Readable Script Title) >>".to_vec())]);
    let mut document = Document::default();
    document.title_page.title = "!\n!!!!!\n)(\n5U\n__________!".to_string();

    extract_info_metadata(bytes, &objects, &mut document);

    assert_eq!(document.title_page.title, "Readable Script Title");
}

#[test]
fn recognized_container_exposes_complete_pdf_payload() {
    let wrapped = b"rtfd\0wrapper%PDF-1.7\ntrailer\n%%EOFtrailing data";
    assert_eq!(pdf_payload(wrapped), Some(&b"%PDF-1.7\ntrailer\n%%EOF"[..]));
    assert!(pdf_payload(b"wrapper%PDF-1.7\n%%EOF").is_none());
}

#[test]
fn page_contents_can_reference_an_array_object() {
    let objects = BTreeMap::from([(9, b"[ 2 0 R 4 0 R ]".to_vec())]);
    assert_eq!(
        extract_contents_ids(b"<< /Contents 9 0 R >>", &objects),
        vec![2, 4]
    );
}

#[test]
fn page_font_resources_override_colliding_document_names() {
    let objects = BTreeMap::from([
        (1, b"<< /Type /Font /ToUnicode 11 0 R >>".to_vec()),
        (2, b"<< /Type /Font /ToUnicode 12 0 R >>".to_vec()),
        (11, b"<< >>".to_vec()),
        (12, b"<< >>".to_vec()),
    ]);
    let font_info_by_id = build_font_object_info_map(&objects);
    let fallback = BTreeMap::from([(
        "F1".to_string(),
        FontInfo {
            cmap_id: Some(12),
            ..FontInfo::default()
        },
    )]);
    let page = b"<< /Resources << /Font << /F1 1 0 R >> >> >>";

    let fonts = build_page_font_info_map(page, &objects, &font_info_by_id, &fallback);

    assert_eq!(fonts.get("F1").and_then(|font| font.cmap_id), Some(11));
}

#[test]
fn scene_heading_repairs_preserve_printed_dash_characters() {
    for dash in ['-', '–', '—'] {
        let heading = format!("INT. SCHOOL {dash} NIGHT");
        assert_eq!(parse_scene_heading(&heading).unwrap().1, heading);
        let heading = format!("ON THE ROOF {dash} NIGHT");
        assert_eq!(parse_scene_heading(&heading).unwrap().1, heading);
        let location = format!("ROOF {dash} NIGHT");
        assert!(is_numbered_location_line(&location));
        let (number, heading, omitted) = parse_scene_heading(&format!("12 {location} 12")).unwrap();
        assert_eq!(number.as_deref(), Some("12"));
        assert_eq!(heading, location);
        assert!(!omitted);
    }
    for damaged in ["INT. SCHOOL=NIGHT", "INT. SCHOOL NIGHT"] {
        assert_eq!(
            parse_scene_heading(damaged).unwrap().1,
            "INT. SCHOOL - NIGHT"
        );
    }
    let dotted = "INT. BEDROOM. SAFEHOUSE. SAME";
    assert_eq!(parse_scene_heading(dotted).unwrap().1, dotted);
}

#[test]
fn test_story_pdf_import() {
    let path = std::path::Path::new(".build/story-screenplay.pdf");
    if let Ok(bytes) = std::fs::read(path) {
        let doc = read(&bytes).unwrap();
        let scenes = doc.scenes();
        assert!(!scenes.is_empty());
        assert_eq!(scenes[0].heading, "EXT. MARSH OBSERVATORY - BLUE HOUR");
        assert!(doc.characters().contains_key("JONAH"));
        assert!(doc.characters().contains_key("MIRA"));
    }
}

#[test]
fn test_leaf_pdf_import() {
    let path = std::path::Path::new(".build/leaf-screenplay.pdf");
    if let Ok(bytes) = std::fs::read(path) {
        let doc = read(&bytes).unwrap();
        assert_eq!(doc.title_page.title, "TURNING OVER A NEW LEAF");
        assert!(doc.characters().contains_key("BRANCH"));
        assert!(doc.characters().contains_key("LEAF"));
    }
}

#[test]
fn test_scene_heading_with_leading_and_trailing_scene_numbers() {
    let (num, heading, omitted) = parse_scene_heading("12A INT. LAB - NIGHT 12A").unwrap();
    assert_eq!(num.as_deref(), Some("12A"));
    assert_eq!(heading, "INT. LAB - NIGHT");
    assert!(!omitted);

    let (num2, heading2, omitted2) = parse_scene_heading("1 INT. KITCHEN - DAY").unwrap();
    assert_eq!(num2.as_deref(), Some("1"));
    assert_eq!(heading2, "INT. KITCHEN - DAY");
    assert!(!omitted2);
}

#[test]
fn fountain_patterns_round_trip_through_the_pdf_text_layer() {
    let source = crate::fountain::read(
        "Title: Night Shift\nCredit: Written by\nAuthor: Example Writer\n\n\
         .INT. EXAM ROOM 12\n\n\
         @TECH (PRELAP)\n\
         CUT TO BLACK.\n\
         THE END.\n\n\
         @NURSE (TRANSLATING)\n\
         We have one minute.\n\
         PLEASE!\n\n\
         @CALLER (O.S., whispering) ^\n\
         I am still here.\n\n\
         >SMASH TO BLACK.\n\n\
         .SERIES OF SHOTS:\n\n\
         !TEXT ON SCREEN: Nothing lasts forever.\n\n\
         >The End.<\n",
    )
    .unwrap();
    let pdf = crate::pdf::write(&source).unwrap();
    let doc = read_text_layer(&pdf).unwrap();
    assert_eq!(doc.title_page.title, "Night Shift");
    let paragraphs = doc
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str(), p.dual))
        .collect::<Vec<_>>();
    assert_eq!(
        paragraphs,
        [
            (Element::SceneHeading, "INT. EXAM ROOM 12", false),
            (Element::Character, "TECH (PRELAP)", false),
            (Element::Dialogue, "CUT TO BLACK. THE END.", false),
            (Element::Character, "NURSE (TRANSLATING)", false),
            (Element::Dialogue, "We have one minute. PLEASE!", false),
            (Element::Character, "CALLER (O.S., WHISPERING)", true),
            (Element::Dialogue, "I am still here.", false),
            (Element::Transition, "SMASH TO BLACK.", false),
            (Element::SceneHeading, "SERIES OF SHOTS:", false),
            (
                Element::Shot,
                "TEXT ON SCREEN: Nothing lasts forever.",
                false
            ),
            (Element::Centered, "The End.", false),
        ]
    );
    assert!(doc.paragraphs.iter().all(|p| p.scene_number.is_none()));
}

#[test]
fn scene_headings_with_screenplay_scene_labels_are_recognized() {
    let (number, heading, omitted) =
        parse_scene_heading("SC 1 EXT. HORSIN' AROUND HOUSE - DAY SC 1").unwrap();
    assert_eq!(number.as_deref(), Some("1"));
    assert_eq!(heading, "EXT. HORSIN' AROUND HOUSE - DAY");
    assert!(!omitted);

    let (number, heading, omitted) =
        parse_scene_heading("SC 2 INT. HORSIN' AROUND KITCHEN - DAYSC 2 SC 2").unwrap();
    assert_eq!(number.as_deref(), Some("2"));
    assert_eq!(heading, "INT. HORSIN' AROUND KITCHEN - DAY");
    assert!(!omitted);

    let (number, heading, omitted) =
        parse_scene_heading("EXT. JUERGENS HOUSE - ESTABLISHING - DAY #9#").unwrap();
    assert_eq!(number.as_deref(), Some("9"));
    assert_eq!(heading, "EXT. JUERGENS HOUSE - ESTABLISHING - DAY");
    assert!(!omitted);
}

#[test]
fn outside_dialogue_is_not_a_scene_heading() {
    assert!(!is_scene_heading("OUTSIDE OF MARRIAGE, YEAH, IT IS"));
    assert!(is_scene_heading("OUTSIDE OF THE HOSPITAL - NIGHT"));
}

#[test]
fn test_omitted_scene_heading() {
    let (num, heading, omitted) = parse_scene_heading("14 OMITTED 14").unwrap();
    assert_eq!(num.as_deref(), Some("14"));
    assert_eq!(heading, "OMITTED");
    assert!(omitted);
}

#[test]
fn omitted_scene_preserves_relocation_annotation() {
    let (number, heading, omitted) = parse_scene_heading("16 OMITTED (CHANGED TO 18A) 16").unwrap();
    assert_eq!(number.as_deref(), Some("16"));
    assert_eq!(heading, "OMITTED (CHANGED TO 18A)");
    assert!(omitted);
}

#[test]
fn test_shots_detection() {
    assert!(is_shot("OVER BLACK -"));
    assert!(is_shot("OVER BLACK:"));
    assert!(is_shot("OVER BLACK"));
    assert!(is_shot("ON BLACK"));
    assert!(!is_scene_heading("OVER BLACK -"));
    assert!(!is_scene_heading("OVER BLACK"));
    assert!(is_shot("CLOSE ON THE SUBJECT'S FACE"));
    assert!(is_shot("ANGLE ON"));
    assert!(is_shot("WIDE SHOT"));
    assert!(is_shot("POV - JANE"));
    assert!(is_shot("SUPER: “LOS ANGELES, 1966”"));
    assert!(is_shot("TITLE CARD: “THE JOURNEY”"));
    assert!(!is_shot("She walks quickly across the room."));

    assert!(is_transition("INTERCUT WITH:", 100.0));
    assert!(is_transition("INTERCUT ALL THESE TWEETS WITH:", 100.0));
    assert!(is_transition("INTERCUT:", 100.0));
    assert!(is_transition("CUT TO:", 100.0));
}

#[test]
fn test_act_breaks_and_the_end_are_centered() {
    assert!(is_centered_or_act_break("ACT ONE", 250.0));
    assert!(is_centered_or_act_break("END OF ACT ONE", 250.0));
    assert!(is_centered_or_act_break("ACT TWO", 250.0));
    assert!(is_centered_or_act_break("END OF EPISODE ONE", 250.0));
    assert!(is_centered_or_act_break("END OF TEASER", 250.0));
    assert!(is_centered_or_act_break("THE END", 250.0));
    assert!(is_centered_or_act_break("COLD OPEN", 250.0));
    assert!(is_centered_or_act_break("TAG", 250.0));
    assert!(!is_centered_or_act_break("JOHN", 250.0));
}

#[test]
fn test_character_cue_with_extensions() {
    assert!(is_character_cue_line("LEAF (CONT'D)"));
    assert!(is_character_cue_line("SARAH (V.O.)"));
    assert!(is_character_cue_line("COP (O.S.)"));
    let (name, ext) = split_character_extension("LEAF (CONT'D)");
    assert_eq!(name, "LEAF");
    assert_eq!(ext.as_deref(), Some("(CONT'D)"));
}

#[test]
fn test_png_predictor_decoding() {
    // Raw row with filter byte 1 (Sub): [1, 10, 5, 2] -> [10, 15, 17]
    let data = vec![1, 10, 5, 2];
    let decoded = decode_png_predictor(&data, 3, 1, 15);
    assert_eq!(decoded, vec![10, 15, 17]);
}

#[test]
fn test_margin_noise_and_revision_asterisk_filtering() {
    assert!(is_margin_noise_token(
        &TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: 520.0,
            y: 100.0,
            char_width: 7.2,
            style: TextStyle::default(),
            text: "*".to_string(),
        },
        792.0
    ));
    assert!(is_margin_noise_token(
        &TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: 520.0,
            y: 100.0,
            char_width: 7.2,
            style: TextStyle::default(),
            text: "12 *".to_string(),
        },
        792.0
    ));
    assert!(!is_margin_noise_token(
        &TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: 250.0,
            y: 100.0,
            char_width: 7.2,
            style: TextStyle::default(),
            text: "JOSIE".to_string(),
        },
        792.0
    ));

    let (name, ext) = split_character_extension("JOSIE *");
    assert_eq!(name, "JOSIE");
    assert_eq!(ext, None);

    let (name2, ext2) = split_character_extension("TIM (CONT'D) *");
    assert_eq!(name2, "TIM");
    assert_eq!(ext2.as_deref(), Some("(CONT'D)"));

    let heading = parse_scene_heading("18A MONTAGE INT. GYM - DAY *");
    assert!(heading.is_some());
    let (num, text, _) = heading.unwrap();
    assert_eq!(num.as_deref(), Some("18A"));
    assert_eq!(text, "MONTAGE INT. GYM - DAY");
}

#[test]
fn test_character_cue_initials_and_scene_heading_prefixes() {
    assert!(is_character_cue_line("MR. G."));
    assert!(is_character_cue_line("J.R."));
    assert!(!is_character_cue_line("HE WALKS TO THE DOOR."));
    assert!(!is_character_cue_line("*"));
    assert!(!is_character_cue_line("11 *"));
    assert!(!is_character_cue_line("12 EXT. BLEACHERS - LATER"));

    let supercut = parse_scene_heading("SUPERCUT - TIKTOK VIDEOS - VARIOUS");
    assert!(supercut.is_some());
    let (_, text, _) = supercut.unwrap();
    assert_eq!(text, "SUPERCUT - TIKTOK VIDEOS - VARIOUS");
}

#[test]
fn array_text_uses_graphics_transform_and_filters_diagonal_watermarks() {
    let stream =
        b"q 0.24 0 0 0.24 272 415 cm BT 58 0 0 58 0 0 Tm /F1 1 Tf [(Written) -250 (by)] TJ ET Q \
        q 0.73 0.68 0.68 -0.73 110 307 cm BT 72 0 0 -72 5 69 Tm /F1 1 Tf [(WATERMARK)] TJ ET Q";
    let tokens = parse_content_stream(stream, &BTreeMap::new(), &BTreeMap::new(), 792.0);
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].text, "Written by");
    assert!((tokens[0].x - 272.0).abs() < 0.01);
    assert!((tokens[0].y - 377.0).abs() < 0.01);
    assert!((tokens[0].char_width - 58.0 * 0.24 * 0.52).abs() < 0.01);
}

#[test]
fn font_base_encoding_distinguishes_accents_from_winansi_punctuation() {
    let objects = BTreeMap::from([
        (1, b"<< /Type /Font /Encoding /MacRomanEncoding >>".to_vec()),
        (2, b"<< /Type /Font /Encoding 3 0 R >>".to_vec()),
        (
            3,
            b"<< /BaseEncoding /WinAnsiEncoding /Differences [169 /copyright] >>".to_vec(),
        ),
    ]);
    let fonts = build_font_object_info_map(&objects);
    let mac = fonts.get(&1);
    let win = fonts.get(&2);
    assert_eq!(decode_pdf_literal(b"Mich\\231d", mac, None), "Michôd");
    assert_eq!(decode_pdf_hex(b"809199", mac, None), "Äëô");
    assert_eq!(decode_pdf_hex(b"809199A9", win, None), "€‘™©");
}

#[test]
fn a4_footer_filter_keeps_body_lines_below_letter_page_footer() {
    let token = |x, y, text: &str| TextToken {
        geometry: None,
        underlines: Vec::new(),
        x,
        y,
        text: text.into(),
        char_width: 7.2,
        style: TextStyle::default(),
    };
    let tokens = vec![
        token(108.0, 744.0, "A student (16, hard as nails) enters."),
        token(108.0, 756.0, "A privacy hedge; small cherry-trees in pots."),
        token(470.0, 780.0, "8."),
    ];
    let lines = group_tokens_into_lines(tokens, 842.0);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].text.contains("hard as nails"));
    assert!(lines[1].text.contains("cherry-trees"));
    assert!(!is_page_header_or_noise(
        "We see the hurt finally seep into her eyes.",
        116.0
    ));
    assert!(is_page_header_or_noise("BLUE REVISED 12.", 108.0));
}

#[test]
fn title_page_splits_inline_writers_and_preserves_separate_story_credit() {
    let texts = [
        "SAMPLE SCRIPT",
        "Story by",
        "First Writer & Second Writer",
        "Teleplay by Third Writer",
        "Pilot",
        "Studio Draft 11-30-2017",
    ];
    let lines = texts
        .iter()
        .enumerate()
        .map(|(i, text)| LineFragment {
            style_ranges: Vec::new(),
            y: 100.0 + i as f32 * 30.0,
            min_x: 200.0,
            style: TextStyle::default(),
            text: (*text).into(),
        })
        .collect::<Vec<_>>();
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.title, "SAMPLE SCRIPT\nPilot");
    assert_eq!(doc.title_page.credit, "Teleplay by");
    assert_eq!(doc.title_page.author, "Third Writer");
    assert_eq!(
        doc.title_page.source,
        "Story by\nFirst Writer & Second Writer"
    );
    assert_eq!(doc.title_page.draft_date, "11-30-2017");
    assert_eq!(find_date_in_str("01.12.18"), Some("01.12.18".into()));
    assert_eq!(find_date_in_str("99.12.18"), None);
}

#[test]
fn proportional_font_widths_keep_spaces_between_positioned_credit_words() {
    let widths = (32u8..=127)
        .map(|code| match code {
            b'W' => "1000",
            b'r' | b't' => "300",
            b'i' => "200",
            b'e' => "400",
            b'n' => "500",
            _ => "600",
        })
        .collect::<Vec<_>>()
        .join(" ");
    let font_dict = "<< /Type /Font /BaseFont /Example /Encoding /WinAnsiEncoding /FirstChar 32 /Widths 2 0 R >>";
    let objects = BTreeMap::from([
        (1, font_dict.as_bytes().to_vec()),
        (2, format!("[{widths}]").into_bytes()),
    ]);
    let font = build_font_object_info_map(&objects).remove(&1).unwrap();
    let fonts = BTreeMap::from([("F1".into(), font)]);
    let stream = b"BT /F1 12 Tf 1 0 0 1 272 415 Tm [(Written)] TJ 1 0 0 1 311.5 415 Tm (b) Tj 1 0 0 1 318.7 415 Tm (y) Tj ET";
    let tokens = parse_content_stream(stream, &fonts, &BTreeMap::new(), 792.0);
    assert_eq!(group_tokens_into_lines(tokens, 792.0)[0].text, "Written by");
}

#[test]
fn title_revision_history_preserves_writers_and_uses_latest_dated_revision() {
    let lines = [
        (215.0, "EXAMPLE SERIES"),
        (240.0, "Episode #304"),
        (265.0, "by"),
        (290.0, "First Writer"),
        (302.0, "&"),
        (314.0, "Second Writer"),
        (350.0, "1/04/10"),
        (430.0, "10/29/10 Double Buff"),
        (455.0, "10/14/10 Double Salmon"),
        (470.0, "9/27/10 Double Goldenrod"),
        (485.0, "9/22/10 Double Green Revisions"),
        (510.0, "2/06/10 Buff Pages"),
        (530.0, "1/04/10 White Script"),
        (540.0, "Example Productions"),
        (564.0, "Example Network"),
        (600.0, "Example Studio"),
    ]
    .into_iter()
    .map(|(y, text)| LineFragment {
        style_ranges: Vec::new(),
        y,
        min_x: 200.0,
        text: text.into(),
        style: TextStyle::default(),
    })
    .collect::<Vec<_>>();
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.title, "EXAMPLE SERIES");
    assert_eq!(doc.title_page.author, "First Writer & Second Writer");
    assert_eq!(doc.title_page.draft_date, "10/29/10");
    assert!(doc.title_page.contact.contains("Example Network"));
    assert!(!doc.title_page.contact.contains("White Script"));
}

#[test]
fn spaced_cover_dates_and_revision_order_are_recognized() {
    assert_eq!(
        find_date_in_str("4/ 6/12 Blue Draft"),
        Some("4/6/12".into())
    );
    assert_eq!(find_date_in_str("2 / 7 /12"), Some("2/7/12".into()));
    let lines = [
        "EXAMPLE SERIES",
        "by",
        "A Writer",
        "4/ 3/12 White Draft",
        "4/ 6/12 Blue Draft",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, text)| LineFragment {
        style_ranges: Vec::new(),
        y: 100.0 + i as f32 * 25.0,
        min_x: 200.0,
        text: text.into(),
        style: TextStyle::default(),
    })
    .collect::<Vec<_>>();
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.draft_date, "4/6/12");
    assert_eq!(doc.title_page.author, "A Writer");
}

#[test]
fn decoding_diagnostics_distinguish_filtered_headers_from_undecodable_text() {
    let pdf = |content: &str| {
        format!(
            "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >> endobj\n4 0 obj << /Length {} >> stream\n{content}\nendstream endobj\ntrailer << /Root 1 0 R >>\n%%EOF",
            content.len()
        )
    };
    let header_only = pdf("BT /F1 12 Tf 1 0 0 1 400 752 Tm (BLUE DRAFT 18.) Tj ET");
    let (pages, diagnostic) = extraction_diagnostics(header_only.as_bytes()).unwrap();
    assert_eq!(pages, Some(1));
    assert_eq!(diagnostic.pages_with_decoded_text, 1);
    assert_eq!(diagnostic.status(pages), "text_extracted");
    assert!(read(header_only.as_bytes()).is_err());
    let empty = pdf("BT /F1 12 Tf ET");
    let (pages, diagnostic) = extraction_diagnostics(empty.as_bytes()).unwrap();
    assert_eq!(diagnostic.pages_with_decoded_text, 0);
    assert_eq!(
        diagnostic.status(pages),
        "text_operators_without_decodable_text"
    );
}

#[test]
fn revision_captions_ignore_unrelated_cover_debris() {
    let lines = [
        "PAGE NOISE",
        "LOGO MARK",
        "EXAMPLE SERIES",
        "Written by",
        "A Writer",
        "BLUE SCRIPT - 1/19/94",
        "Pink Page Rev. - 1/24/94",
        "Green Page. Rev. - -2/22/94",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, text)| LineFragment {
        style_ranges: Vec::new(),
        y: 200.0 + i as f32 * 20.0,
        min_x: 200.0,
        text: text.into(),
        style: TextStyle::default(),
    })
    .collect::<Vec<_>>();
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.title, "EXAMPLE SERIES");
    assert_eq!(doc.title_page.author, "A Writer");
    assert_eq!(doc.title_page.draft_date, "2/22/94");
    assert!(doc.title_page.contact.is_empty());
}

#[test]
fn cover_artifact_labels_do_not_remove_title_words_or_the_only_title() {
    for (titles, expected) in [
        (
            vec![
                "SCAN ARTIFACT",
                "LOGO PLACEHOLDER",
                "WHITE NOISE",
                "A LOGO MARK",
            ],
            "WHITE NOISE\nA LOGO MARK",
        ),
        (vec!["LOGO MARK"], "LOGO MARK"),
    ] {
        let lines = titles
            .into_iter()
            .chain(["Written by", "A Writer"])
            .enumerate()
            .map(|(i, text)| LineFragment {
                style_ranges: Vec::new(),
                y: 200.0 + i as f32 * 20.0,
                min_x: 200.0,
                text: text.into(),
                style: Default::default(),
            })
            .collect::<Vec<_>>();
        let mut doc = Document::default();
        extract_title_page(&lines, &mut doc);
        assert_eq!(doc.title_page.title, expected);
        assert_eq!(doc.title_page.author, "A Writer");
    }
}

#[test]
fn pdf_file_timestamps_are_diagnostics_without_inventing_a_cover_draft_date() {
    let bytes = b"trailer << /Info 1 0 R >>";
    let objects = BTreeMap::from([(
        1,
        b"<< /Title (Example) /CreationDate (D:20251117190141Z) /ModDate (D:20260301120000Z) >>"
            .to_vec(),
    )]);
    let mut doc = Document::default();
    extract_info_metadata(bytes, &objects, &mut doc);
    assert_eq!(doc.title_page.title, "Example");
    assert!(doc.title_page.draft_date.is_empty());
    let info = read_pdf_document_info(bytes, &objects).unwrap();
    assert_eq!(info.creation_date_normalized.as_deref(), Some("11/17/2025"));
    assert_eq!(
        info.modification_date_normalized.as_deref(),
        Some("03/01/2026")
    );
}

#[test]
fn previous_episode_identifiers_do_not_become_title_or_author_text() {
    let lines = [
        "EXAMPLE SERIES",
        "\"Formerly Yours\"",
        "Written by",
        "A Writer",
        "Episode #43210",
        "(Formerly #43209)",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, text)| LineFragment {
        style_ranges: Vec::new(),
        y: 200.0 + i as f32 * 20.0,
        min_x: 200.0,
        text: text.into(),
        style: TextStyle::default(),
    })
    .collect::<Vec<_>>();
    let mut doc = Document::default();
    extract_title_page(&lines, &mut doc);
    assert_eq!(doc.title_page.title, "EXAMPLE SERIES\n\"Formerly Yours\"");
    assert_eq!(doc.title_page.author, "A Writer");
}

#[test]
fn scan_bullet_does_not_turn_an_act_break_into_action() {
    match classify_screenplay_line("• ACT 1", 280.0) {
        ClassifiedLine::Centered(text) => assert_eq!(text, "ACT 1"),
        other => assert!(false, "Expected centered act break, got {other:?}"),
    }
}

#[test]
fn graphics_paths_apply_underline_to_only_the_text_they_cover() {
    let stream = br"
        q 1 0 0 1 90 700 cm
        BT /F1 12 Tf 1 0 0 1 0 0 Tm (plain ) Tj
        /F2 12 Tf [(both) -600 (end)] TJ ET
        0.5 w 43.2 -1.2 m 72 -1.2 l S
        79.2 -1.4 m 100.8 -1.4 l 100.8 -0.9 l 79.2 -0.9 l h f
        0 1 43.2 0.5 re f
        0 -2 43.2 0.5 re W n
        Q";
    let fonts = BTreeMap::from([
        (
            "F1".into(),
            FontInfo {
                average_char_width_em: 0.6,
                ..FontInfo::default()
            },
        ),
        (
            "F2".into(),
            FontInfo {
                average_char_width_em: 0.6,
                is_bold: true,
                is_italic: true,
                ..FontInfo::default()
            },
        ),
    ]);
    let tokens = parse_content_stream(stream, &fonts, &BTreeMap::new(), 792.0);
    let lines = group_tokens_into_lines(tokens, 792.0);
    let line = &lines[0];
    assert_eq!(line.text, "plain both end");
    let styles: Vec<_> = line
        .text
        .chars()
        .enumerate()
        .map(|(index, _)| {
            scrupulous_studio_doc::TextStyleRange::at(&line.style_ranges, index)
                .unwrap_or(line.style)
        })
        .collect();
    let bold_italic = TextStyle {
        bold: true,
        italic: true,
        ..TextStyle::default()
    };
    let combined = TextStyle {
        underline: true,
        ..bold_italic
    };
    assert_eq!(styles[..6], [TextStyle::default(); 6]);
    assert_eq!(styles[6..10], [combined; 4]);
    assert_eq!(styles[10], bold_italic);
    assert_eq!(styles[11..], [combined; 3]);
}
