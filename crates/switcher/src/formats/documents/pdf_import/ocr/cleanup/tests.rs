use super::*;

#[test]
fn repeated_production_headers_and_opening_masthead_require_a_matching_cover() {
    let cover = vec![
        line(340.0, 255.0, "MY MASTER, THE AUTHOR"),
        line(740.0, 70.0, "Written by:"),
    ];
    let header = line(60.0, 65.0, "h258 \"MY MASTER, THE AUTHOR\"");
    let body = vec![
        line(100.0, 240.0, "MY MASTER? THE AUTHOR"),
        line(120.0, 230.0, ">"),
        line(145.0, 280.0, "(PROD. # 4258)"),
        line(168.0, 115.0, "FADE IN:"),
        line(190.0, 115.0, "INT. OFFICE - DAY"),
    ];
    let dialogue = line(110.0, 195.0, "4258 is the number I remember.");
    let mut pages = vec![
        cover,
        body,
        vec![header.clone(), dialogue.clone()],
        vec![header.clone(), dialogue.clone()],
        vec![header.clone(), dialogue],
    ];
    normalize_screenplay_pages(&mut pages, &BTreeSet::from([0, 1, 2, 3]));
    assert_eq!(pages[1][0].text, "FADE IN:");
    assert_eq!(pages[2].len(), 1);
    assert_eq!(pages[3].len(), 1);
    assert_eq!(pages[4][0].text, header.text, "native text is preserved");
}

fn line(y: f32, x: f32, text: &str) -> LineFragment {
    LineFragment {
        style_ranges: Vec::new(),
        y,
        min_x: x,
        text: text.into(),
        style: Default::default(),
    }
}

#[test]
fn a_letter_fragment_between_double_spaced_speech_rows_is_not_a_cue() {
    let mut lines = vec![
        line(100.0, 140.0, "The story begins here."),
        line(105.0, 230.0, "B"),
        line(124.0, 140.0, "And continues here."),
        line(148.0, 230.0, "B"),
        line(172.0, 140.0, "A real speaker named B."),
    ];
    clean_layout(&mut lines, 792.0);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[2].text, "B");
    assert_eq!(lines[2].y, 148.0);
}

#[test]
fn repairs_production_annotations_without_discarding_dialogue() {
    let mut lines = vec![
        line(90.0, 70.0, "21 CONTENUED:"),
        line(112.0, 300.0, "PATTY"),
        line(124.0, 205.0, "Continued? What happened?"),
        line(200.0, 65.0, "44 OMIT"),
        line(250.0, 100.0, "? ACT TWO"),
        line(275.0, 100.0, "FADE IN:."),
        line(300.0, 205.0, "Omit that part."),
    ];
    clean_layout(&mut lines, 792.0);
    assert_eq!(
        lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        [
            "PATTY",
            "Continued? What happened?",
            "44 OMITTED",
            "ACT TWO",
            "FADE IN:",
            "Omit that part."
        ]
    );
}

#[test]
fn removes_scan_frame_and_detached_parenthetical_fragments() {
    let mut lines = vec![
        line(100.0, 300.0, "MORGAN"),
        line(104.0, 245.0, "2 R"),
        line(112.0, 245.0, "[denial system beginning"),
        line(124.0, 245.0, "to kick in"),
        line(136.0, 205.0, "Those things do not belong to me."),
        line(282.0, 607.0, ":"),
        line(350.0, 20.0, "P"),
        line(400.0, 282.0, "O"),
        line(760.0, 54.0, "LR"),
    ];
    clean_layout(&mut lines, 792.0);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[1].text, "(denial system beginning");
    let mut curly = vec![
        line(100.0, 300.0, "MORGAN"),
        line(104.0, 245.0, "2 R"),
        line(112.0, 245.0, "{denial system beginning"),
    ];
    clean_layout(&mut curly, 792.0);
    assert_eq!(curly.len(), 2);
    assert_eq!(curly[1].text, "(denial system beginning");
}

#[test]
fn preserves_a_real_short_dialogue_line_and_end_marker() {
    let mut lines = vec![
        line(100.0, 300.0, "MORGAN"),
        line(112.0, 205.0, "I"),
        line(124.0, 245.0, "(hesitates)"),
        line(760.0, 250.0, "THE END"),
    ];
    clean_layout(&mut lines, 792.0);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[1].text, "I");
}

#[test]
fn restores_visual_scene_labels_only_before_a_heading_in_the_margin() {
    let mut lines = vec![
        line(100.0, 70.0, "iS INT. HALLWAY - DAY"),
        line(140.0, 70.0, "S EXT. STREET - NIGHT"),
        line(180.0, 205.0, "IS INT. REALLY A WORD?"),
        line(220.0, 70.0, "IS THIS THE PLACE?"),
        line(260.0, 70.0, "‘5 INT. ENTRANCE WAY -- CONTINUOUS"),
        line(290.0, 70.0, "'6 EXT. STREET - DAY"),
        line(320.0, 205.0, "‘This is dialogue.’"),
    ];
    clean_layout(&mut lines, 792.0);
    assert_eq!(
        lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        [
            "15 INT. HALLWAY - DAY",
            "5 EXT. STREET - NIGHT",
            "IS INT. REALLY A WORD?",
            "IS THIS THE PLACE?",
            "5 INT. ENTRANCE WAY -- CONTINUOUS",
            "6 EXT. STREET - DAY",
            "‘This is dialogue.’"
        ]
    );
}

#[test]
fn removes_only_an_ocr_body_title_matching_the_credited_cover() {
    let cover = vec![
        line(200.0, 250.0, "\"Evening Star\""),
        line(300.0, 250.0, "Written by"),
    ];
    let body = vec![
        line(90.0, 250.0, "\"Evening Staar*\""),
        line(112.0, 100.0, "ACT ONE"),
        line(160.0, 72.0, "INT. ROOM - DAY"),
    ];
    let epigraph = vec![
        line(90.0, 250.0, "\"Speak softly\""),
        line(112.0, 100.0, "ACT ONE"),
        line(160.0, 72.0, "INT. ROOM - DAY"),
    ];
    let mut pages = vec![cover, body.clone(), body, epigraph];
    normalize_screenplay_pages(&mut pages, &BTreeSet::from([0, 1, 3]));
    assert_eq!(pages[1][0].text, "ACT ONE");
    assert!(pages[2][0].text.contains("Evening Staar"));
    assert!(pages[3][0].text.contains("Speak softly"));
}

#[test]
fn repairs_only_direction_delimiters_and_preserves_bracketed_dialogue() {
    let mut lines = vec![
        line(100.0, 245.0, "(beat, incredulous) .)"),
        line(120.0, 245.0, "(starts to laugh really"),
        line(132.0, 245.0, "hard})"),
        line(160.0, 205.0, "The symbol is }"),
        line(180.0, 245.0, "(beat) (then quietly)"),
        line(200.0, 245.0, "(holds {the key})"),
        line(220.0, 245.0, "(beat) ..."),
    ];
    clean_layout(&mut lines, 792.0);
    assert_eq!(
        lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        [
            "(beat, incredulous)",
            "(starts to laugh really",
            "hard)",
            "The symbol is }",
            "(beat) (then quietly)",
            "(holds {the key})",
            "(beat) ...",
        ]
    );
}

#[test]
fn recurring_cues_repair_visual_variants_without_changing_prose() {
    let mut pages = vec![
        (0..16)
            .map(|i| line(i as f32 * 24.0, 300.0, "PATTY"))
            .collect::<Vec<_>>(),
    ];
    pages[0].extend([
        line(410.0, 300.0, "PATIY"),
        line(430.0, 300.0, "PAITY (CONT'DD)"),
        line(450.0, 300.0, "PATTIY"),
        line(470.0, 205.0, "PATIY says hello."),
    ]);
    normalize_screenplay_pages(&mut pages, &BTreeSet::from([0]));
    assert_eq!(pages[0][16].text, "PATTY");
    assert_eq!(pages[0][17].text, "PATTY (CONT'D)");
    assert_eq!(pages[0][18].text, "PATTY");
    assert_eq!(pages[0][19].text, "PATIY says hello.");
}

#[test]
fn names_with_native_evidence_or_ambiguous_matches_stay_distinct() {
    let mut repeated = (0..16)
        .map(|i| line(i as f32 * 24.0, 300.0, "PATTY"))
        .collect::<Vec<_>>();
    repeated.push(line(410.0, 300.0, "PATIY"));
    let mut pages = vec![repeated, vec![line(100.0, 300.0, "PATIY")]];
    normalize_screenplay_pages(&mut pages, &BTreeSet::from([0]));
    assert_eq!(pages[0][16].text, "PATIY");
    assert_eq!(pages[1][0].text, "PATIY");
    assert!(!visual_variant("JON", "JOHN"));
    assert!(!visual_variant("AL", "ALI"));
    assert!(!visual_variant("KATE", "NATE"));
    assert!(!visual_variant("GRAAM", "GRAHAM"));
    let mut names = Vec::new();
    for name in ["MILL", "MILT"] {
        for i in 0..16 {
            names.push(line(i as f32 * 24.0, 300.0, name));
        }
    }
    names.push(line(410.0, 300.0, "MILI"));
    let mut pages = vec![names];
    normalize_screenplay_pages(&mut pages, &BTreeSet::from([0]));
    assert_eq!(pages[0].last().map(|l| l.text.as_str()), Some("MILI"));
}

#[test]
fn repairs_wrapped_directions_inside_dialogue_and_drops_closing_debris() {
    let mut lines = vec![
        line(100.0, 205.0, "It feels so..."),
        line(112.0, 245.0, "{searches for a"),
        line(124.0, 249.0, "word)"),
        line(136.0, 205.0, "...frustrating."),
        line(160.0, 245.0, "(ready),"),
        line(180.0, 245.0, "(nods)."),
        line(200.0, 245.0, "(beat), then speak"),
        line(220.0, 245.0, "[literal bracket"),
        line(232.0, 245.0, "expression)"),
    ];
    clean_layout(&mut lines, 792.0);
    assert_eq!(lines[1].text, "(searches for a");
    assert_eq!(lines[4].text, "(ready)");
    assert_eq!(lines[5].text, "(nods)");
    assert_eq!(lines[6].text, "(beat), then speak");
    assert_eq!(lines[7].text, "[literal bracket");
}

#[test]
fn repeated_cover_title_can_have_a_misread_opening_quote() {
    let mut pages = vec![
        vec![
            line(200.0, 250.0, "\"The Long Road\""),
            line(300.0, 250.0, "Written by"),
        ],
        vec![
            line(90.0, 250.0, "non The Road\""),
            line(112.0, 100.0, "ACT ONE"),
            line(160.0, 72.0, "INT. ROOM - DAY"),
        ],
    ];
    normalize_screenplay_pages(&mut pages, &BTreeSet::from([0, 1]));
    assert_eq!(pages[1][0].text, "ACT ONE");
}
