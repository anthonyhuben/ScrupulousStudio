use super::*;
use image::Luma;

fn word(text: &str, x: f32, y: f32) -> Word {
    Word {
        text: text.into(),
        rect: [x, y - 8.0, x + text.len() as f32 * 7.2, y],
        baseline: y,
        confidence: None,
    }
}

#[test]
fn mirrored_scene_numbers_on_the_following_row_belong_to_the_heading() {
    let lines = words_to_lines(
        vec![
            word("INT, OFFICE - DAY", 115.0, 100.0),
            word("1", 65.0, 124.0),
            word("FADE IN:", 115.0, 124.0),
            word("1", 535.0, 124.0),
            word("ANTIQUE SHOW - MEDIUM SHOT - DAY", 115.0, 200.0),
            word("H", 65.0, 224.0),
            word("MORGAN AND JULES.", 115.0, 224.0),
            word("4", 535.0, 224.0),
            word("2", 115.0, 260.0),
            word("tickets, please.", 130.0, 260.0),
        ],
        792.0,
    );
    assert_eq!(lines[0].text, "1 INT. OFFICE - DAY");
    assert_eq!(lines[1].text, "FADE IN:");
    assert_eq!(lines[2].text, "4 ANTIQUE SHOW - MEDIUM SHOT - DAY");
    assert_eq!(lines[3].text, "MORGAN AND JULES.");
    assert_eq!(lines[4].text, "2 tickets, please.");
    assert!(crate::pdf_import::screenplay::parse_scene_heading(&lines[2].text).is_some());
    assert!(!crate::pdf_import::screenplay::is_scene_heading(
        "ANTIQUE SHOW - MEDIUM SHOT - DAY"
    ));
}

#[test]
fn row_crops_ignore_upper_carbon_traces_and_keep_printed_punctuation() {
    // One point per pixel is sufficient here; these are recognition regions, not OCR input.
    for (text, trace) in [
        ("trace", true),
        ("lower trace", true),
        ("ellipsis", false),
        ("dash", false),
        ("quote", false),
    ] {
        let mut image = GrayImage::from_pixel(612, 792, Luma([255]));
        for y in 100..110 {
            for x in 300..330 {
                image.put_pixel(x, y, Luma([0]));
            }
        }
        let (left, right, top, bottom) = match text {
            "trace" => (210, 275, 101, 102),
            "lower trace" => (210, 275, 112, 113),
            "ellipsis" => (265, 285, 108, 110),
            "dash" => (265, 285, 105, 107),
            _ => (291, 294, 100, 104),
        };
        for y in top..bottom {
            for x in left..right {
                image.put_pixel(x, y, Luma([0]));
            }
        }
        if text == "lower trace" {
            // A small fleck above the trace must not make its bounding box look like a letter.
            image.put_pixel(211, 100, Luma([0]));
            image.put_pixel(211, 101, Luma([0]));
        }
        let rows = text_rows(&image, 792.0);
        let row = rows.iter().find(|r| r[0] <= 300 && r[2] >= 330).unwrap();
        assert_eq!(row[0] >= 299, trace, "{text}: {rows:?}");
    }
    let mut image = GrayImage::from_pixel(612, 792, Luma([255]));
    for y in 100..103 {
        for x in 200..220 {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    assert!(
        !text_rows(&image, 792.0).is_empty(),
        "punctuation-only rows stay available to OCR"
    );
}

#[test]
fn right_aligned_effects_extend_beyond_the_revision_mark_boundary() {
    let mut image = GrayImage::from_pixel(612, 792, Luma([255]));
    for y in 100..110 {
        for x in 490..580 {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    let rows = text_rows(&image, 792.0);
    assert!(rows.iter().any(|row| row[2] >= 580), "{rows:?}");
}

#[test]
fn isolated_margin_labels_keep_a_numeric_reading_over_dictionary_letters() {
    let selected = select_rows(
        vec![word("4", 65.0, 100.0), word("4", 565.0, 100.0)],
        vec![word("h", 65.0, 100.0), word("u", 565.0, 100.0)],
        &[[64, 88, 78, 100], [564, 88, 578, 100]],
        1.0,
        1.0,
    );
    assert_eq!(
        selected.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        ["4", "4"]
    );
    let selected = select_rows(
        vec![word("2", 65.0, 100.0)],
        vec![word("1", 65.0, 100.0)],
        &[[64, 88, 78, 100]],
        1.0,
        1.0,
    );
    assert_eq!(
        selected[0].text, "1",
        "competing numeric readings still use normal row selection"
    );
}

#[test]
fn image_only_carbon_copy_scan_keeps_speaker_cues_at_the_printed_margin() {
    use scrupulous_studio_doc::Element;
    let mut image = GrayImage::from_pixel(1224, 1584, Luma([255]));
    for (text, x, y) in [
        ("INT. OFFICE - DAY", 115.0, 100.0),
        ("A visitor enters the office.", 115.0, 124.0),
        ("ALICE", 300.0, 160.0),
        ("Are you ready to begin?", 190.0, 172.0),
        ("BOB", 300.0, 196.0),
        ("I have been waiting all morning.", 190.0, 208.0),
        ("ALICE", 300.0, 232.0),
        ("Then we can begin now.", 190.0, 244.0),
    ] {
        draw_text(&mut image, text, x, y, 12.0);
    }
    for y in [153, 189, 225] {
        for x in 410..550 {
            if x % 19 < 12 {
                image.put_pixel(x, y * 2, Luma([80]));
                image.put_pixel(x, y * 2 + 1, Luma([80]));
            }
        }
    }
    let doc = crate::pdf_import::read(&image_pdf(&image, true)).unwrap();
    let cues = doc
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::Character)
        .map(|p| p.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(cues, ["ALICE", "BOB", "ALICE"]);
    assert_eq!(
        doc.paragraphs
            .iter()
            .filter(|p| p.kind == Element::Dialogue)
            .count(),
        3
    );
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.kind == Element::Action && p.text == "A visitor enters the office.")
    );
}

#[test]
fn word_geometry_preserves_dual_dialogue_and_explicit_spaces() {
    let words = vec![
        word("ALICE", 180.0, 100.0),
        word("BOB", 360.0, 101.0),
        word("Come", 110.0, 114.0),
        word("here.", 147.0, 114.0),
        word("All", 310.0, 114.0),
        word("right.", 336.0, 114.0),
    ];
    let lines = words_to_lines(words, 792.0);
    assert_eq!(
        lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        ["ALICE", "BOB", "Come here.", "All right."]
    );
    assert!(lines[0].min_x < 280.0 && lines[1].min_x > 280.0);
}

#[test]
fn detached_scan_specks_do_not_change_the_cue_margin() {
    let lines = words_to_lines(
        vec![word("?", 55.0, 100.0), word("GRAHAM", 300.0, 100.0)],
        792.0,
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "GRAHAM");
    assert_eq!(lines[0].min_x, 300.0);
    let lines = words_to_lines(
        vec![word("?", 55.0, 100.0), word("(quietly)", 246.0, 100.0)],
        792.0,
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "(quietly)");
    assert_eq!(lines[0].min_x, 246.0);
    let lines = words_to_lines(
        vec![word("?", 55.0, 100.0), word("A girl smiles.", 205.0, 100.0)],
        792.0,
    );
    assert_eq!(lines[0].text, "A girl smiles.");
    assert_eq!(lines[0].min_x, 205.0);
    let lines = words_to_lines(
        vec![
            word("ALICE", 180.0, 100.0),
            word("BOB", 360.0, 100.0),
            word("?", 108.0, 112.0),
            word("MATT", 360.0, 112.0),
        ],
        792.0,
    );
    assert!(lines.iter().any(|l| l.text == "?"));
}

#[test]
fn left_revision_stars_do_not_define_the_speech_column() {
    let lines = words_to_lines(
        vec![
            word("HOST", 226.0, 100.0),
            word("*", 112.0, 124.0),
            word("We are ready.", 140.0, 124.0),
            word("*", 113.0, 148.0),
            word("You can begin.", 140.0, 148.0),
            word("*", 112.0, 172.0),
            word("A * B", 140.0, 196.0),
            word("*", 140.0, 220.0),
            word("*", 100.0, 244.0),
            word("Printed footnote.", 110.0, 244.0),
            word("*", 112.0, 268.0),
            word("Another", 122.0, 268.0),
            word("footnote.", 180.0, 268.0),
            word("*", 113.0, 292.0),
            word("Final", 123.0, 292.0),
            word("footnote.", 166.0, 292.0),
        ],
        792.0,
    );
    assert_eq!(lines[1].text, "We are ready.");
    assert_eq!(lines[1].min_x, 140.0);
    assert_eq!(lines[2].text, "You can begin.");
    assert_eq!(lines[3].text, "A * B");
    assert!(lines.iter().any(|line| line.text.starts_with("* Another")));
    assert!(lines.iter().any(|line| line.text.starts_with("* Final")));
    assert!(
        lines
            .iter()
            .any(|line| line.text == "*" && line.min_x == 140.0)
    );
    assert!(
        lines
            .iter()
            .any(|line| line.text == "*Printed footnote." || line.text == "* Printed footnote.")
    );
}

#[test]
fn punch_hole_digits_do_not_move_speech_into_action_but_scene_numbers_survive() {
    let lines = words_to_lines(
        vec![
            word("9", 58.0, 100.0),
            word("She just wants you to be happy.", 231.0, 100.0),
        ],
        792.0,
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].min_x, 231.0);
    assert_eq!(lines[0].text, "She just wants you to be happy.");
    let lines = words_to_lines(
        vec![
            word("9", 58.0, 100.0),
            word("INT. HALL - DAY", 180.0, 100.0),
        ],
        792.0,
    );
    assert!(lines[0].text.starts_with("9 INT."));
    let lines = words_to_lines(
        vec![word("9", 180.0, 100.0), word("times.", 194.0, 100.0)],
        792.0,
    );
    assert_eq!(lines[0].text, "9 times.");
}

#[test]
fn orientation_quality_prefers_readable_text_over_long_gibberish() {
    let good = "The door opens and a woman walks into the room. She looks at the window.";
    let bad = "umjq epnp zxvq tjnb qzpf xxjn vqzp jtqn pxvb qnzz jjvv xznp vnbq zxpn";
    let as_words = |text: &str| {
        text.split_whitespace()
            .map(|s| word(s, 72.0, 100.0))
            .collect::<Vec<_>>()
    };
    assert!(quality(&as_words(good)).score() > quality(&as_words(bad)).score() * 2);
}

#[test]
fn scan_cleanup_handles_faded_negative_and_blank_pages() {
    let mut faded = GrayImage::from_fn(100, 100, |x, _| Luma([if x < 20 { 170 } else { 230 }]));
    improve_contrast(&mut faded);
    assert_eq!(faded.get_pixel(0, 0)[0], 0);
    assert_eq!(faded.get_pixel(99, 0)[0], 255);
    let mut negative = GrayImage::from_fn(faded.width(), faded.height(), |x, y| {
        Luma([255 - faded.get_pixel(x, y)[0]])
    });
    improve_contrast(&mut negative);
    assert_eq!(negative, faded);
    assert_eq!(
        skew_angle(&GrayImage::from_pixel(100, 100, Luma([255]))),
        0.0
    );
}

#[test]
fn dust_cleanup_preserves_punctuation_and_low_resolution_ink() {
    let mut image = GrayImage::from_pixel(400, 800, Luma([255]));
    for (left, top, size) in [(20, 20, 2), (80, 80, 6)] {
        for y in top..top + size {
            for x in left..left + size {
                image.put_pixel(x, y, Luma([0]));
            }
        }
    }
    let original = image.clone();
    remove_specks(&mut image, 200.0);
    assert_eq!(image.get_pixel(20, 20)[0], 255);
    assert_eq!(image.get_pixel(80, 80)[0], 0);
    let mut low_resolution = original.clone();
    remove_specks(&mut low_resolution, 800.0);
    assert_eq!(low_resolution, original);
}

#[test]
fn printed_rows_stay_separate_when_scan_specks_bridge_the_gap() {
    let image = GrayImage::from_fn(1_000, 1_000, |x, y| {
        let text = (180..600).contains(&x) && ((200..217).contains(&y) || (220..237).contains(&y));
        let speck = (200..206).contains(&x) && (217..220).contains(&y);
        let revision_column = (930..937).contains(&x) && (195..245).contains(&y);
        Luma([if text || speck || revision_column {
            0
        } else {
            255
        }])
    });
    let rows = text_rows(&image, 500.0);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[0][3] < rows[1][3]);
}

#[test]
fn ocr_punctuation_does_not_break_cues_or_parentheticals() {
    let mut lines = vec![
        LineFragment {
            style_ranges: Vec::new(),
            y: 100.0,
            min_x: 300.0,
            style: Default::default(),
            text: "?CAMILLE".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 120.0,
            min_x: 300.0,
            style: Default::default(),
            text: "PATTY .".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 132.0,
            min_x: 245.0,
            style: Default::default(),
            text: "\"(beat)".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 150.0,
            min_x: 300.0,
            style: Default::default(),
            text: ". MORGAN (0.S.) #".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 730.0,
            min_x: 450.0,
            style: Default::default(),
            text: "(CONT?NUED)".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 180.0,
            min_x: 245.0,
            style: Default::default(),
            text: "“ (beat)".into(),
        },
        LineFragment {
            style_ranges: Vec::new(),
            y: 192.0,
            min_x: 245.0,
            style: Default::default(),
            text: "{noticing the clock)".into(),
        },
    ];
    lines.push(LineFragment {
        style_ranges: Vec::new(),
        y: 220.0,
        min_x: 300.0,
        style: Default::default(),
        text: "JORDAN (V.0O.)".into(),
    });
    clean_ocr_lines(&mut lines, 792.0);
    assert_eq!(
        lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        [
            "CAMILLE",
            "PATTY",
            "(beat)",
            "MORGAN (O.S.)",
            "(beat)",
            "(noticing the clock)",
            "JORDAN (V.O.)"
        ]
    );
}

#[test]
fn row_selection_keeps_columns_and_rejects_missing_or_less_readable_text() {
    let rows = [
        [100, 80, 250, 100],
        [400, 80, 550, 100],
        [100, 180, 300, 200],
    ];
    let original = vec![
        word("smiing", 50.0, 25.0),
        word("RIVER", 200.0, 25.0),
        word("Keep every word", 50.0, 50.0),
    ];
    let alternative = vec![
        word("smiling", 50.0, 25.0),
        word("Ri?ER", 200.0, 25.0),
        word("Keep", 50.0, 50.0),
    ];
    let selected = select_rows(original, alternative, &rows, 0.5, 0.25);
    assert_eq!(
        selected
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>(),
        ["smiling", "RIVER", "Keep every word"]
    );
}

#[test]
fn row_selection_recovers_quoted_titles_without_accepting_truncated_rows() {
    let rows = [[100, 80, 300, 100]];
    let original = word("nGatheringn", 100.0, 100.0);
    let mut candidate = word("\"Gathering\"", 100.0, 100.0);
    candidate.rect = original.rect;
    let selected = select_rows(
        vec![original.clone()],
        vec![candidate.clone()],
        &rows,
        1.0,
        1.0,
    );
    assert_eq!(selected[0].text, "\"Gathering\"");
    // A shorter dictionary word does not prove that the rest of the line was noise.
    candidate.rect[2] = 125.0;
    let selected = select_rows(vec![original], vec![candidate], &rows, 1.0, 1.0);
    assert_eq!(selected[0].text, "nGatheringn");

    let mut original = vec![
        word("Everyone", 100.0, 100.0),
        word("is", 165.0, 100.0),
        word("already", 190.0, 100.0),
        word("outside", 245.0, 100.0),
        word("chren", 305.0, 100.0),
    ];
    let alternative = original[..4].to_vec();
    let mut selected = select_rows(
        original.clone(),
        alternative,
        &[[100, 80, 400, 100]],
        1.0,
        1.0,
    );
    assert_eq!(
        selected.pop().map(|w| w.text),
        original.pop().map(|w| w.text)
    );
    let original = vec![
        word("Everyone", 100.0, 100.0),
        word("outside", 320.0, 100.0),
        word("I", 379.0, 100.0),
    ];
    let selected = select_rows(
        original.clone(),
        original[..2].to_vec(),
        &[[100, 80, 400, 100]],
        1.0,
        1.0,
    );
    assert_eq!(
        selected.len(),
        3,
        "even a single-letter word at the end must remain"
    );
}

#[test]
fn ocr_cue_debris_and_damaged_right_scene_labels_keep_their_roles() {
    let lines = words_to_lines(
        vec![
            word("A47 INT. BEDROOM - LATER", 72.0, 100.0),
            word("Zi", 570.0, 100.0),
            word("‘RICKIE (O.S.)", 300.0, 200.0),
            word("MORGAN —", 300.0, 230.0),
            word("DANIELLE {0.S.)", 300.0, 260.0),
            word("'. RAYANNE (O.S.)", 272.0, 300.0),
        ],
        792.0,
    );
    assert_eq!(
        lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        [
            "A47 INT. BEDROOM - LATER",
            "RICKIE (O.S.)",
            "MORGAN",
            "DANIELLE (O.S.)",
            "RAYANNE (O.S.)"
        ]
    );
    assert!(is_scene_heading(&lines[0].text));
}

// Contributor-original scan fixtures are rasterised at runtime from the bundled OFL font.
// No system fonts, external renderer, downloaded documents or network are needed.
#[derive(Default)]
struct Outline {
    contours: Vec<Vec<(f32, f32)>>,
    current: Vec<(f32, f32)>,
}

impl Outline {
    fn finish(&mut self) {
        if !self.current.is_empty() {
            self.contours.push(std::mem::take(&mut self.current));
        }
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish();
        self.current.push((x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.current.push((x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x0, y0) = *self.current.last().unwrap();
        for step in 1..=12 {
            let t = step as f32 / 12.0;
            let u = 1.0 - t;
            self.current.push((
                u * u * x0 + 2.0 * u * t * x1 + t * t * x,
                u * u * y0 + 2.0 * u * t * y1 + t * t * y,
            ));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x0, y0) = *self.current.last().unwrap();
        for step in 1..=16 {
            let t = step as f32 / 16.0;
            let u = 1.0 - t;
            self.current.push((
                u * u * u * x0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x,
                u * u * u * y0 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y,
            ));
        }
    }
    fn close(&mut self) {
        self.finish();
    }
}

fn draw_text(image: &mut GrayImage, text: &str, x: f32, baseline: f32, size: f32) {
    let font = scrupulous_studio_fonts::REGULAR;
    let face = ttf_parser::Face::parse(font.bytes, font.index).unwrap();
    let scale = size * 2.0 / face.units_per_em() as f32;
    let mut cursor = x * 2.0;
    for ch in text.chars() {
        let glyph = face.glyph_index(ch).unwrap();
        let mut outline = Outline::default();
        if let Some(bounds) = face.outline_glyph(glyph, &mut outline) {
            outline.finish();
            let contours = outline
                .contours
                .iter()
                .map(|contour| {
                    contour
                        .iter()
                        .map(|&(x, y)| (cursor + x * scale, baseline * 2.0 - y * scale))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            let top = (baseline * 2.0 - bounds.y_max as f32 * scale)
                .floor()
                .max(0.0) as u32;
            let bottom = (baseline * 2.0 - bounds.y_min as f32 * scale)
                .ceil()
                .min(image.height() as f32) as u32;
            for y in top..bottom {
                let scan_y = y as f32 + 0.5;
                let mut hits = Vec::new();
                for contour in &contours {
                    for (&(ax, ay), &(bx, by)) in contour
                        .iter()
                        .zip(contour.iter().cycle().skip(1))
                        .take(contour.len())
                    {
                        if (ay <= scan_y && by > scan_y) || (by <= scan_y && ay > scan_y) {
                            hits.push(ax + (scan_y - ay) * (bx - ax) / (by - ay));
                        }
                    }
                }
                hits.sort_by(f32::total_cmp);
                for pair in hits.as_chunks::<2>().0 {
                    for x in pair[0].ceil().max(0.0) as u32
                        ..pair[1].ceil().min(image.width() as f32) as u32
                    {
                        image.put_pixel(x, y, Luma([0]));
                    }
                }
            }
        }
        cursor += face.glyph_hor_advance(glyph).unwrap() as f32 * scale;
    }
}

fn screenplay_scan() -> GrayImage {
    let mut image = GrayImage::from_pixel(1_224, 1_584, Luma([255]));
    for (text, x, y) in [
        ("INT. CONTROL ROOM - NIGHT", 72.0, 100.0),
        ("The door opens. A woman walks into the room.", 72.0, 130.0),
        ("ALICE", 252.0, 166.0),
        ("(quietly)", 216.0, 180.0),
        ("We have to leave before the sun comes up.", 180.0, 196.0),
        ("She looks at the window and turns away.", 72.0, 230.0),
        ("BOB", 252.0, 266.0),
        ("The car is waiting outside the door.", 180.0, 280.0),
    ] {
        draw_text(&mut image, text, x, y, 12.0);
    }
    image
}

fn assert_screenplay_lines(page: &ScannedPage) {
    let text = page
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("INT.") && text.contains("ROOM"), "{text}");
    assert!(text.contains("ALICE"), "{text}");
    assert!(
        text.to_ascii_lowercase()
            .contains("the car is waiting outside the door"),
        "{text}"
    );
    let heading = page
        .lines
        .iter()
        .find(|l| l.text.starts_with("INT."))
        .unwrap();
    let cue = page.lines.iter().find(|l| l.text == "ALICE").unwrap();
    let dialogue = page
        .lines
        .iter()
        .find(|l| l.text.starts_with("We have"))
        .unwrap();
    assert!(heading.y < cue.y && cue.y < dialogue.y, "{text}");
    assert!((cue.min_x - 252.0).abs() < 16.0, "{}", cue.min_x);
    assert!((dialogue.min_x - 180.0).abs() < 16.0, "{}", dialogue.min_x);
}

#[test]
fn ocr_recovers_screenplay_layout_in_all_quarter_turns() {
    let image = screenplay_scan();
    for rotation in [0, 90, 180, 270] {
        let scan = match rotation {
            90 => image::imageops::rotate90(&image),
            180 => image::imageops::rotate180(&image),
            270 => image::imageops::rotate270(&image),
            _ => image.clone(),
        };
        let points = if matches!(rotation, 90 | 270) {
            (792.0, 612.0)
        } else {
            (612.0, 792.0)
        };
        let page = recognize_pixels(scan.as_raw(), scan.dimensions(), points.0, points.1).unwrap();
        assert_eq!(page.rotation, (360 - rotation) % 360);
        assert_screenplay_lines(&page);
    }
}

#[test]
fn ocr_deskews_faded_screenplay_scan() {
    let image = rotate_gray(&screenplay_scan(), 3.0);
    assert!((skew_angle(&image) - 3.0).abs() < 0.5);
    let image = GrayImage::from_fn(image.width(), image.height(), |x, y| {
        Luma([170 + (u16::from(image.get_pixel(x, y)[0]) * 60 / 255) as u8])
    });
    let page = recognize_pixels(image.as_raw(), image.dimensions(), 612.0, 792.0).unwrap();
    assert_screenplay_lines(&page);
}

fn image_pdf(image: &GrayImage, compressed: bool) -> Vec<u8> {
    image_pdf_with_rotation(image, compressed, 0)
}

fn image_pdf_with_rotation(image: &GrayImage, compressed: bool, rotation: i32) -> Vec<u8> {
    use std::io::Write;
    let samples = if compressed {
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(image.as_raw()).unwrap();
        encoder.finish().unwrap()
    } else {
        image.as_raw().clone()
    };
    let width = image.width() / 2;
    let height = image.height() / 2;
    let content = format!("q {width} 0 0 {height} 0 0 cm /Scan Do Q\n");
    let mut pdf = format!("%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Rotate {rotation} /Resources << /XObject << /Scan 5 0 R >> >> /Contents 4 0 R >> endobj\n4 0 obj << /Length {} >> stream\n{content}endstream endobj\n", content.len()).into_bytes();
    let filter = if compressed {
        "/Filter /FlateDecode"
    } else {
        ""
    };
    pdf.extend(format!("5 0 obj << /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 {filter} /Length {} >> stream\n", image.width(), image.height(), samples.len()).as_bytes());
    pdf.extend(samples);
    pdf.extend(b"\nendstream endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    pdf
}

#[test]
fn rotated_pdf_scan_preserves_reading_order_with_or_without_rotation_metadata() {
    let image = screenplay_scan();
    for (rotation, declared) in [(90, 0), (90, 270), (180, 180), (270, 90)] {
        let scan = match rotation {
            90 => image::imageops::rotate90(&image),
            180 => image::imageops::rotate180(&image),
            _ => image::imageops::rotate270(&image),
        };
        let doc = crate::pdf_import::read(&image_pdf_with_rotation(&scan, true, declared)).unwrap();
        let heading = doc
            .paragraphs
            .iter()
            .position(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading)
            .unwrap();
        let cue = doc
            .paragraphs
            .iter()
            .position(|p| p.text == "ALICE" && p.kind == scrupulous_studio_doc::Element::Character)
            .unwrap();
        let dialogue = doc
            .paragraphs
            .iter()
            .position(|p| {
                p.text.contains("We have to leave")
                    && p.kind == scrupulous_studio_doc::Element::Dialogue
            })
            .unwrap();
        assert!(
            heading < cue && cue < dialogue,
            "rotation {rotation}, declared {declared}"
        );
    }
}

#[test]
fn image_only_pdf_imports_as_editable_screenplay_for_raw_and_flate_scans() {
    for compressed in [false, true] {
        let pdf = image_pdf(&screenplay_scan(), compressed);
        let (doc, count) = crate::pdf_import::read_with_page_count(&pdf).unwrap();
        assert_eq!(count, Some(1));
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading),
            "{:?}",
            doc.paragraphs
                .iter()
                .map(|p| (p.kind, &p.text))
                .collect::<Vec<_>>()
        );
        assert!(
            doc.paragraphs.iter().any(|p| p.text == "ALICE"
                && matches!(p.kind, scrupulous_studio_doc::Element::Character))
        );
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.text.contains("We have to leave")
                    && matches!(p.kind, scrupulous_studio_doc::Element::Dialogue))
        );
    }
}

#[test]
fn live_pdf_preview_streams_real_images_and_rows_without_changing_the_import() {
    use crate::pdf_import::{PdfImportEvent, PdfImportStage};
    let pdf = image_pdf(&screenplay_scan(), true);
    let expected = crate::pdf_import::read(&pdf).unwrap();
    let mut image_seen = false;
    let mut partial_rows = Vec::new();
    let mut finished = false;
    let mut assembled = false;
    let (actual, pages) = crate::pdf_import::read_with_updates(&pdf, |event| {
        match event {
            PdfImportEvent::PageStarted { index, total, .. } => assert_eq!((index, total), (0, 1)),
            PdfImportEvent::PageImage {
                pixels,
                width,
                height,
                ..
            } => {
                assert_eq!(pixels.len(), width as usize * height as usize);
                assert!(pixels.iter().any(|&pixel| pixel < 100));
                assert!(!finished);
                image_seen = true;
            }
            PdfImportEvent::Text {
                lines,
                completed,
                total,
                final_text,
                ..
            } => {
                if total > 0 && !final_text {
                    assert!(image_seen);
                    assert!(!lines.is_empty());
                    partial_rows.push((completed, total));
                }
            }
            PdfImportEvent::PageFinished => {
                finished = true;
            }
            PdfImportEvent::Stage(PdfImportStage::AssemblingScreenplay) => {
                assert!(finished);
                assembled = true;
            }
            _ => {}
        }
        true
    })
    .unwrap();
    assert_eq!(pages, Some(1));
    assert!(image_seen && finished && assembled);
    assert!(partial_rows.len() >= 2, "{partial_rows:?}");
    assert!(partial_rows.iter().any(|(done, total)| done < total));
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
}

#[test]
fn live_pdf_cancellation_stops_at_the_scan_before_recognition_or_fallback() {
    use crate::pdf_import::{PdfImportEvent, PdfImportStage};
    let pdf = image_pdf(&screenplay_scan(), true);
    let mut image_seen = false;
    let result = crate::decode_pdf_with_updates(&pdf, |event| {
        assert!(!image_seen, "cancelled import continued or restarted");
        assert!(!matches!(
            event,
            PdfImportEvent::Stage(PdfImportStage::RecognizingText)
        ));
        if matches!(event, PdfImportEvent::PageImage { .. }) {
            image_seen = true;
            return false;
        }
        true
    });
    assert!(image_seen);
    assert!(result.unwrap_err().to_string().contains("cancelled"));
}

#[test]
#[ignore = "requires SCRIPTCRAFT_OCR_SAMPLE and SCRIPTCRAFT_OCR_OUTPUT for local ink inspection"]
fn inspect_local_scan_ink() {
    use crate::pdf_import::{PdfImportEvent, pdf_structure::*, progress::ImportProgress};
    let bytes = std::fs::read(std::env::var("SCRIPTCRAFT_OCR_SAMPLE").unwrap()).unwrap();
    let output = std::path::PathBuf::from(std::env::var("SCRIPTCRAFT_OCR_OUTPUT").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    let index = std::env::var("SCRIPTCRAFT_OCR_PAGE")
        .unwrap_or_else(|_| "4".into())
        .parse::<usize>()
        .unwrap()
        - 1;
    let objects = index_objects(&bytes);
    let pages = collect_pages(&objects);
    let page = &objects[&pages[index]];
    let (width, height) = extract_page_media_box_dimensions(page, &objects).unwrap();
    let mut raster = None;
    let mut points = (width, height);
    let mut observer = |event: PdfImportEvent<'_>| {
        if let PdfImportEvent::PageImage {
            pixels,
            width,
            height,
            page_width,
            page_height,
        } = event
        {
            raster = GrayImage::from_raw(width, height, pixels.to_vec());
            points = (page_width, page_height);
        }
        true
    };
    super::super::recognize_scanned_images_with_progress(
        &page_scanned_images(page, &objects),
        width,
        height,
        extract_page_rotation(page, &objects),
        &mut ImportProgress {
            pages: None,
            observer: Some(&mut observer),
        },
    )
    .unwrap();
    let raster = raster.unwrap();
    raster.save(output.join("page.png")).unwrap();
    let rows = text_rows(&raster, points.1);
    let primary = recognize_rows(&raster, points, &rows, &mut ImportProgress::default()).unwrap();
    #[cfg(not(target_arch = "wasm32"))]
    let alternative = tesseract::recognize_rows(&raster, points, &rows).unwrap_or_default();
    #[cfg(target_arch = "wasm32")]
    let alternative: Vec<Word> = Vec::new();
    let words = |items: &[Word]| {
        items.iter().map(|word| serde_json::json!({"text":word.text,"rect":word.rect,"baseline":word.baseline})).collect::<Vec<_>>()
    };
    let selected = select_rows(
        primary.clone(),
        alternative.clone(),
        &rows,
        points.0 / raster.width() as f32,
        points.1 / raster.height() as f32,
    );
    let mut cleaned = selected.clone();
    marks::clean_scan_marks(&mut cleaned, &raster, points);
    std::fs::write(output.join("ink.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "width":points.0,"height":points.1,"rows":rows,"primary":words(&primary),"alternative":words(&alternative),
        "selected":words(&selected),"cleaned":words(&cleaned)
    })).unwrap()).unwrap();
}

#[test]
fn image_only_multi_cam_sitcom_keeps_cues_speech_and_uppercase_action_separate() {
    use scrupulous_studio_doc::Element;
    let mut image = GrayImage::from_pixel(1_224, 1_584, Luma([255]));
    for (text, x, y) in [
        ("A(1) INT. KITCHEN - DAY", 82.0, 100.0),
        ("A GUEST OPENS THE REFRIGERATOR.", 82.0, 124.0),
        ("THE HOST CLOSES THE DOOR.", 82.0, 136.0),
        ("ALICE", 226.0, 160.0),
        ("We have everything you need.", 140.0, 184.0),
        ("Please make yourself at home.", 140.0, 208.0),
        ("BOB", 226.0, 232.0),
        ("I think the kitchen is empty.", 140.0, 256.0),
        ("I will try the shop next door.", 140.0, 280.0),
        ("THE GUEST LEAVES THE KITCHEN.", 82.0, 304.0),
    ] {
        draw_text(&mut image, text, x, y, 12.0);
    }
    let doc = crate::pdf_import::read(&image_pdf(&image, true)).unwrap();
    assert_eq!(
        doc.paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>(),
        [
            Element::SceneHeading,
            Element::Action,
            Element::Character,
            Element::Dialogue,
            Element::Character,
            Element::Dialogue,
            Element::Action
        ]
    );
    assert!(doc.paragraphs[1].text.contains("THE HOST CLOSES THE DOOR."));
    assert_eq!(doc.paragraphs[2].text, "ALICE");
    assert_eq!(
        doc.paragraphs[3].text,
        "We have everything you need. Please make yourself at home."
    );
    assert_eq!(doc.paragraphs[4].text, "BOB");
}

#[test]
fn quartz_indexed_scan_imports_through_indirect_icc_palette_as_screenplay() {
    use std::io::Write;
    let image = screenplay_scan();
    let stride = image.width().div_ceil(8) as usize;
    let mut packed = vec![0; stride * image.height() as usize];
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[0] < 128 {
            packed[y as usize * stride + x as usize / 8] |= 1 << (7 - x % 8);
        }
    }
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&packed).unwrap();
    let samples = encoder.finish().unwrap();
    let content = b"q 612 0 0 792 0 0 cm /Scan Do Q\n";
    let mut pdf = format!("%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Scan 5 0 R >> >> /Contents 4 0 R >> endobj\n4 0 obj << /Length {} >> stream\n", content.len()).into_bytes();
    pdf.extend(content);
    pdf.extend(format!("endstream endobj\n5 0 obj << /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace 8 0 R /BitsPerComponent 1 /Filter /FlateDecode /Length {} >> stream\n", image.width(), image.height(), samples.len()).as_bytes());
    pdf.extend(samples);
    pdf.extend(b"\nendstream endobj\n8 0 obj [/Indexed 9 0 R 1 <ff00>] endobj\n9 0 obj [/ICCBased 10 0 R] endobj\n10 0 obj << /N 1 /Length 0 >> stream\n\nendstream endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    let (doc, pages) = crate::pdf_import::read_with_page_count(&pdf).unwrap();
    assert_eq!(pages, Some(1));
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.kind == scrupulous_studio_doc::Element::SceneHeading
                && p.text.contains("CONTROL ROOM"))
    );
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.kind == scrupulous_studio_doc::Element::Character && p.text == "ALICE")
    );
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.kind == scrupulous_studio_doc::Element::Dialogue
                && p.text.contains("We have to leave"))
    );
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.kind == scrupulous_studio_doc::Element::Parenthetical
                && p.text == "(quietly)")
    );
}

#[test]
fn dense_scan_retains_repeated_lines_across_tile_boundaries() {
    let mut image = GrayImage::from_pixel(1_224, 1_584, Luma([255]));
    for row in 0..44 {
        draw_text(
            &mut image,
            "The quiet room is empty and the door is open.",
            72.0,
            100.0 + row as f32 * 12.0,
            12.0,
        );
    }
    let words = recognize_region(&image, (612.0, 792.0), (0, 0)).unwrap();
    assert!(needs_detail_pass(&image, &words, 792.0));
    let page = recognize_pixels(image.as_raw(), image.dimensions(), 612.0, 792.0).unwrap();
    assert_eq!(page.rotation, 0);
    assert_eq!(page.lines.len(), 44, "{:?}", page.lines);
    for line in page.lines {
        assert!(
            line.text.contains("room") && line.text.contains("door"),
            "{}",
            line.text
        );
        assert!(line.min_x < 90.0);
    }
}

#[test]
fn scanned_dual_dialogue_imports_as_two_speakers() {
    let mut image = screenplay_scan();
    for (text, x, y) in [
        ("ALICE", 180.0, 330.0),
        ("BOB", 360.0, 330.0),
        ("Come with me.", 108.0, 346.0),
        ("I am ready.", 310.0, 346.0),
        ("Stay close.", 108.0, 360.0),
        ("All right.", 310.0, 360.0),
    ] {
        draw_text(&mut image, text, x, y, 12.0);
    }
    let doc = crate::pdf_import::read(&image_pdf(&image, true)).unwrap();
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.kind == scrupulous_studio_doc::Element::Character && p.dual),
        "{:?}",
        doc.paragraphs
            .iter()
            .map(|p| (p.kind, &p.text, p.dual))
            .collect::<Vec<_>>()
    );
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.text.contains("Come with me"))
    );
    assert!(doc.paragraphs.iter().any(|p| p.text.contains("am ready")));
}

#[test]
fn malformed_and_oversized_scans_are_bounded() {
    assert!(
        recognize_pixels(&[], (0, 0), 612.0, 792.0)
            .unwrap()
            .lines
            .is_empty()
    );
    assert!(
        recognize_pixels(&[], (7_000, 7_000), 612.0, 792.0)
            .unwrap()
            .lines
            .is_empty()
    );
    assert!(recognize_pixels(&[0], (100, 100), 612.0, 792.0).is_err());
    for points in [(612.0, 792.0), (2_000.0, 2_000.0), (f32::MAX, 1.0)] {
        let (w, h) = super::super::page_raster_dimensions(points.0, points.1, 10.0);
        assert!(u64::from(w) * u64::from(h) <= MAX_OCR_PIXELS);
    }
}

#[test]
fn compact_indirect_fax_pdf_imports_with_declared_half_turn_rotation() {
    use std::io::Write;
    let image = image::imageops::rotate180(&screenplay_scan());
    let mut encoder = fax::encoder::Encoder::new(fax::VecWriter::new());
    for row in image.rows() {
        encoder
            .encode_line(
                row.map(|p| {
                    if p[0] < 128 {
                        fax::Color::Black
                    } else {
                        fax::Color::White
                    }
                }),
                image.width(),
            )
            .unwrap();
    }
    let fax = encoder.finish().unwrap().finish();
    let content = b"q 612 0 0 792 0 0 cm /Scan Do Q\r\n";
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(content).unwrap();
    let compressed = encoder.finish().unwrap();
    let mut pdf = b"%PDF-1.5\r\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\r\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\r\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Rotate 180/Resources<</XObject<</Scan 5 0 R>>>>/Contents 4 0 R>>endobj\r\n4 0 obj<</Length 7 0 R/Filter/FlateDecode>>stream\r\n".to_vec();
    pdf.extend(&compressed);
    pdf.extend(format!("\r\nendstream\r\nendobj\r\n5 0 obj<</Length 8 0 R/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns {}/Rows {}/BlackIs1 true>>/Width {}/Height {}/BitsPerComponent 1/ColorSpace/DeviceGray/Decode[1 0]/Type/XObject/Subtype/Image>>stream\r\n", image.width(), image.height(), image.width(), image.height()).as_bytes());
    pdf.extend(&fax);
    pdf.extend(format!("\r\nendstream\r\nendobj\r\n7 0 obj {} endobj\r\n8 0 obj {} endobj\r\ntrailer<</Root 1 0 R>>\r\n%%EOF\r\n", compressed.len(), fax.len()).as_bytes());
    let (doc, pages) = crate::pdf_import::read_with_page_count(&pdf).unwrap();
    assert_eq!(pages, Some(1));
    for (kind, text) in [
        (
            scrupulous_studio_doc::Element::SceneHeading,
            "INT. CONTROL ROOM - NIGHT",
        ),
        (scrupulous_studio_doc::Element::Character, "ALICE"),
        (scrupulous_studio_doc::Element::Parenthetical, "(quietly)"),
    ] {
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == kind && p.text == text),
            "missing {kind:?}: {text}"
        );
    }
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.kind == scrupulous_studio_doc::Element::Dialogue
                && p.text.contains("We have to leave"))
    );
}
