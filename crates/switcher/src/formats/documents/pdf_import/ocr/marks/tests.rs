use super::*;
use image::Luma;

#[test]
fn isolated_flat_letters_are_scan_debris_but_full_height_short_words_remain() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "Speaker",
            [300.0, 90.0, 349.0, 100.0],
            [300.0, 90.0, 349.0, 99.0],
        ),
        printed(
            &mut image,
            "CC",
            [230.0, 110.0, 245.0, 124.0],
            [230.0, 116.0, 245.0, 117.0],
        ),
        printed(
            &mut image,
            "I",
            [190.0, 130.0, 196.0, 140.0],
            [190.0, 130.0, 196.0, 139.0],
        ),
        printed(
            &mut image,
            "2",
            [210.0, 130.0, 216.0, 140.0],
            [210.0, 130.0, 216.0, 139.0],
        ),
        printed(
            &mut image,
            "CC",
            [250.0, 130.0, 265.0, 140.0],
            [250.0, 130.0, 265.0, 139.0],
        ),
    ];
    words[1].baseline = 124.0;
    words[2].baseline = 140.0;
    words[3].baseline = 140.0;
    words[4].baseline = 140.0;
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        ["Speaker", "I", "2", "CC"]
    );
}

fn printed(image: &mut GrayImage, text: &str, rect: [f32; 4], ink: [f32; 4]) -> Word {
    for y in (ink[1] * 4.0) as u32..(ink[3] * 4.0) as u32 {
        for x in (ink[0] * 4.0) as u32..(ink[2] * 4.0) as u32 {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    Word {
        text: text.into(),
        rect,
        baseline: 100.0,
        confidence: None,
    }
}

#[test]
fn removes_tiny_marks_and_hallucinated_letters_from_real_ink() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "?",
            [95.0, 90.0, 98.0, 100.0],
            [96.0, 93.0, 96.75, 93.75],
        ),
        printed(
            &mut image,
            "Wait",
            [100.0, 90.0, 128.0, 100.0],
            [100.0, 90.0, 128.0, 99.0],
        ),
        printed(
            &mut image,
            "|",
            [145.0, 98.0, 146.0, 100.0],
            [145.0, 98.0, 146.0, 99.0],
        ),
        printed(
            &mut image,
            "here",
            [170.0, 90.0, 198.0, 100.0],
            [170.0, 90.0, 198.0, 99.0],
        ),
        printed(
            &mut image,
            "T",
            [230.0, 90.0, 236.0, 100.0],
            [230.0, 90.0, 233.0, 91.0],
        ),
    ];
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        ["Wait", "here"]
    );
}

#[test]
fn preserves_printed_questions_interruptions_and_numeric_approximation() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "Wait",
            [100.0, 90.0, 128.0, 100.0],
            [100.0, 90.0, 128.0, 99.0],
        ),
        printed(
            &mut image,
            "?",
            [130.0, 90.0, 135.0, 100.0],
            [130.0, 90.0, 135.0, 99.0],
        ),
        printed(
            &mut image,
            "--",
            [140.0, 94.0, 151.0, 96.0],
            [140.0, 94.0, 151.0, 96.0],
        ),
        printed(
            &mut image,
            "~",
            [170.0, 94.0, 175.0, 96.0],
            [170.0, 94.0, 175.0, 96.0],
        ),
        printed(
            &mut image,
            "10",
            [180.0, 90.0, 194.0, 100.0],
            [180.0, 90.0, 194.0, 99.0],
        ),
        printed(
            &mut image,
            "I",
            [230.0, 90.0, 236.0, 100.0],
            [230.0, 90.0, 236.0, 99.0],
        ),
    ];
    let expected = words.iter().map(|w| w.text.clone()).collect::<Vec<_>>();
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(
        words.iter().map(|w| w.text.clone()).collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn rejoins_a_printed_stop_but_removes_detached_dots() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            ".",
            [90.0, 98.0, 91.0, 99.0],
            [90.0, 98.0, 91.0, 99.0],
        ),
        printed(
            &mut image,
            "Stop",
            [100.0, 90.0, 128.0, 100.0],
            [100.0, 90.0, 128.0, 99.0],
        ),
        printed(
            &mut image,
            ".",
            [130.0, 98.0, 132.0, 100.0],
            [130.0, 98.0, 132.0, 100.0],
        ),
        printed(
            &mut image,
            ".",
            [170.0, 95.0, 171.0, 96.0],
            [170.0, 95.0, 171.0, 96.0],
        ),
    ];
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        ["Stop."]
    );
}

#[test]
fn punctuation_only_dialogue_and_separate_ellipsis_dots_are_preserved() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![printed(
        &mut image,
        "?",
        [100.0, 90.0, 105.0, 100.0],
        [100.0, 90.0, 105.0, 99.0],
    )];
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[0].text, "?");
    words.clear();
    for (text, x) in [("Wait", 100.0), (".", 130.0), (".", 133.0), (".", 136.0)] {
        let rect = if text == "Wait" {
            [x, 90.0, x + 28.0, 100.0]
        } else {
            [x, 98.0, x + 2.0, 100.0]
        };
        words.push(printed(&mut image, text, rect, rect));
    }
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words.len(), 4);
}

#[test]
fn normalizes_a_scan_damaged_scene_separator_without_dropping_it() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "INT.",
            [40.0, 90.0, 68.0, 100.0],
            [40.0, 90.0, 68.0, 99.0],
        ),
        printed(
            &mut image,
            "HALLWAY",
            [75.0, 90.0, 124.0, 100.0],
            [75.0, 90.0, 124.0, 99.0],
        ),
        printed(
            &mut image,
            "~-",
            [132.0, 94.0, 136.0, 96.0],
            [132.0, 94.0, 136.0, 96.0],
        ),
        printed(
            &mut image,
            "NIGHT",
            [145.0, 90.0, 180.0, 100.0],
            [145.0, 90.0, 180.0, 99.0],
        ),
    ];
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[2].text, "-");
    words[2].text = "~".into();
    for y in 94 * 4..96 * 4 {
        for x in 132 * 4..136 * 4 {
            image.put_pixel(x, y, Luma([255]));
        }
    }
    for x in 132 * 4..136 * 4 {
        image.put_pixel(x, 94 * 4, Luma([0]));
    }
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[2].text, "-");
    words[2].text = "~".into();
    words[2].rect = [132.0, 92.0, 138.0, 98.0];
    for y in 92 * 4..98 * 4 {
        for x in 132 * 4..138 * 4 {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[2].text, "~", "a printed tilde is not a flat dash");
}

#[test]
fn restores_a_flat_interruption_prefix_and_preserves_a_wavy_tilde() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![printed(
        &mut image,
        "~-Go",
        [100.0, 90.0, 128.0, 100.0],
        [114.0, 90.0, 128.0, 99.0],
    )];
    for y in 94 * 4..95 * 4 {
        for x in (100 * 4..104 * 4).chain(108 * 4..112 * 4) {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[0].text, "--Go");
    words[0].text = "~-Go".into();
    for y in 91 * 4..96 * 4 {
        for x in 100 * 4..104 * 4 {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[0].text, "~-Go");
}

#[test]
fn repairs_short_dot_ink_read_as_a_question_in_an_ellipsis() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "?.",
            [100.0, 90.0, 112.0, 100.0],
            [101.0, 97.0, 111.0, 98.0],
        ),
        printed(
            &mut image,
            ".it's",
            [118.0, 90.0, 148.0, 100.0],
            [118.0, 90.0, 148.0, 99.0],
        ),
    ];
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].text, "...it's");
    assert_eq!(words[0].rect[0], 100.0);
}

fn cover_scan() -> (GrayImage, Vec<Word>) {
    let mut image = GrayImage::from_pixel(1600, 1200, Luma([255]));
    let mut row = |text: &str, x: f32, y: f32, width: f32, ink: [f32; 4]| {
        let mut w = printed(&mut image, text, [x, y - 10.0, x + width, y], ink);
        w.baseline = y;
        w
    };
    let words = vec![
        row("\"Evening", 80.0, 60.0, 56.0, [80.0, 50.0, 136.0, 59.0]),
        row("Star*", 143.0, 60.0, 35.0, [143.0, 50.0, 171.0, 59.0]),
        row("Written", 100.0, 120.0, 49.0, [100.0, 110.0, 149.0, 119.0]),
        row("by", 156.0, 120.0, 14.0, [156.0, 110.0, 170.0, 119.0]),
        row("First", 100.0, 145.0, 35.0, [100.0, 135.0, 135.0, 144.0]),
        row("Writer", 142.0, 145.0, 28.0, [142.0, 135.0, 170.0, 144.0]),
        row("4", 130.0, 167.0, 7.0, [130.0, 157.0, 137.0, 166.0]),
        row("Other", 100.0, 189.0, 35.0, [100.0, 179.0, 135.0, 188.0]),
        row("Writer", 142.0, 189.0, 28.0, [142.0, 179.0, 170.0, 188.0]),
    ];
    for y in 50 * 4..54 * 4 {
        for x in 171 * 4..178 * 4 {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    (image, words)
}

#[test]
fn restores_high_closing_quotes_and_a_separator_between_two_writers() {
    let (image, mut words) = cover_scan();
    clean_scan_marks(&mut words, &image, (400.0, 300.0));
    assert_eq!(words[1].text, "Star\"");
    assert_eq!(words[6].text, "&");
}

#[test]
fn preserves_a_real_title_star_and_numeric_writer_name() {
    let (mut image, mut words) = cover_scan();
    for y in 50 * 4..60 * 4 {
        for x in 171 * 4..178 * 4 {
            image.put_pixel(x, y, Luma([255]));
        }
    }
    for y in 54 * 4..59 * 4 {
        for x in 171 * 4..178 * 4 {
            image.put_pixel(x, y, Luma([0]));
        }
    }
    words.retain(|w| !matches!(w.text.as_str(), "First" | "Other" | "Writer"));
    clean_scan_marks(&mut words, &image, (400.0, 300.0));
    assert_eq!(words[1].text, "Star*");
    assert_eq!(words.last().map(|w| w.text.as_str()), Some("4"));
}

#[test]
fn preserves_quotes_and_decimal_points_but_removes_a_tiny_detached_quote() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "'",
            [80.0, 90.0, 81.0, 91.0],
            [80.0, 90.0, 81.0, 91.0],
        ),
        printed(
            &mut image,
            "\"",
            [98.0, 90.0, 100.0, 93.0],
            [98.0, 90.0, 100.0, 93.0],
        ),
        printed(
            &mut image,
            "Price",
            [102.0, 90.0, 137.0, 100.0],
            [102.0, 90.0, 137.0, 99.0],
        ),
        printed(
            &mut image,
            "12",
            [145.0, 90.0, 159.0, 100.0],
            [145.0, 90.0, 159.0, 99.0],
        ),
        printed(
            &mut image,
            ".",
            [166.0, 98.0, 167.0, 99.0],
            [166.0, 98.0, 167.0, 99.0],
        ),
        printed(
            &mut image,
            "34",
            [174.0, 90.0, 188.0, 100.0],
            [174.0, 90.0, 188.0, 99.0],
        ),
    ];
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        ["\"", "Price", "12.", "34"]
    );
}

#[test]
fn ink_sampling_is_bounded_and_invalid_geometry_is_left_alone() {
    let image = GrayImage::new(100, 100);
    let mut budget = 4;
    assert!(
        ink_bounds(
            &image,
            [0.0, 0.0, 100.0, 100.0],
            (100.0, 100.0),
            &mut budget
        )
        .is_none()
    );
    assert_eq!(budget, 4);
    assert!(
        ink_bounds(
            &image,
            [f32::NAN, 0.0, 10.0, 10.0],
            (100.0, 100.0),
            &mut budget
        )
        .is_none()
    );
    let mut words = vec![Word {
        text: "Keep".into(),
        rect: [0.0, 0.0, 10.0, 10.0],
        baseline: 10.0,
        confidence: None,
    }];
    clean_scan_marks(&mut words, &image, (0.0, 100.0));
    assert_eq!(words[0].text, "Keep");
    words[0].baseline = f32::NAN;
    clean_scan_marks(&mut words, &image, (100.0, 100.0));
    assert_eq!(words[0].text, "Keep");
}

#[test]
fn removes_tiny_colons_copyright_and_underscores_but_keeps_printed_symbols() {
    for (text, tiny) in [
        (":", [150.0, 92.0, 150.75, 92.75]),
        (";", [150.0, 92.0, 150.75, 92.75]),
        ("©", [150.0, 92.0, 150.75, 92.75]),
        ("_", [150.0, 98.0, 152.75, 100.0]),
    ] {
        let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
        let mut words = vec![
            printed(
                &mut image,
                "Wait",
                [100.0, 90.0, 128.0, 100.0],
                [100.0, 90.0, 128.0, 99.0],
            ),
            printed(&mut image, text, [150.0, 90.0, 157.0, 100.0], tiny),
        ];
        clean_scan_marks(&mut words, &image, (400.0, 200.0));
        assert_eq!(words.len(), 1, "remove tiny {text}");
        words.push(printed(
            &mut image,
            text,
            [170.0, 90.0, 177.0, 100.0],
            [170.0, 90.0, 177.0, 99.0],
        ));
        clean_scan_marks(&mut words, &image, (400.0, 200.0));
        assert_eq!(words[1].text, text, "keep printed {text}");
    }
}

#[test]
fn removes_adjacent_row_fragments_from_word_edges_but_keeps_real_symbols() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "Wait",
            [40.0, 90.0, 68.0, 100.0],
            [40.0, 90.0, 68.0, 99.0],
        ),
        printed(
            &mut image,
            "~So",
            [100.0, 90.0, 121.0, 100.0],
            [107.0, 90.0, 121.0, 99.0],
        ),
        printed(
            &mut image,
            "the_",
            [150.0, 90.0, 178.0, 105.0],
            [150.0, 90.0, 170.0, 99.0],
        ),
    ];
    printed(&mut image, "", [0.0; 4], [100.0, 90.0, 104.0, 91.5]);
    printed(&mut image, "", [0.0; 4], [174.0, 102.0, 176.5, 104.0]);
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
        ["Wait", "So", "the"]
    );
    words[1].text = "~So".into();
    words[2].text = "the_".into();
    printed(&mut image, "", [0.0; 4], [100.0, 94.0, 105.0, 97.0]);
    printed(&mut image, "", [0.0; 4], [171.0, 102.0, 178.0, 104.0]);
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[1].text, "~So");
    assert_eq!(words[2].text, "the_");
}

#[test]
fn removes_short_row_bleed_before_a_direction_but_keeps_opening_quotes() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            "“",
            [180.0, 90.0, 201.0, 93.0],
            [180.0, 90.0, 201.0, 92.0],
        ),
        printed(
            &mut image,
            "~",
            [215.0, 90.0, 220.0, 93.0],
            [215.0, 90.0, 220.0, 92.0],
        ),
        printed(
            &mut image,
            "(beat)",
            [240.0, 90.0, 282.0, 100.0],
            [240.0, 90.0, 282.0, 99.0],
        ),
    ];
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words.len(), 1);
    words.insert(
        0,
        printed(
            &mut image,
            "“",
            [230.0, 90.0, 233.0, 94.0],
            [230.0, 90.0, 233.0, 94.0],
        ),
    );
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words.len(), 2);
}

#[test]
fn removes_hairline_quotes_before_dialogue_but_keeps_printed_quotes() {
    for (width, height, removed) in [(0.75, 3.0, true), (1.0, 0.75, true), (2.0, 3.0, false)] {
        let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
        let mut words = vec![
            printed(
                &mut image,
                "'",
                [180.0, 90.0, 180.0 + width, 90.0 + height],
                [180.0, 90.0, 180.0 + width, 90.0 + height],
            ),
            printed(
                &mut image,
                "there",
                [194.0, 90.0, 229.0, 100.0],
                [194.0, 90.0, 229.0, 99.0],
            ),
        ];
        clean_scan_marks(&mut words, &image, (400.0, 200.0));
        assert_eq!(words.len(), if removed { 1 } else { 2 });
    }
}

#[test]
fn repairs_false_leading_dots_and_indentation_but_keeps_stops_and_ellipses() {
    let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
    let mut words = vec![
        printed(
            &mut image,
            ".you",
            [80.0, 90.0, 121.0, 100.0],
            [100.0, 90.0, 121.0, 99.0],
        ),
        printed(
            &mut image,
            "know",
            [128.0, 90.0, 156.0, 100.0],
            [128.0, 90.0, 156.0, 99.0],
        ),
    ];
    printed(&mut image, "", [0.0; 4], [80.0, 98.0, 80.75, 98.75]);
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[0].text, "you");
    assert_eq!(words[0].rect[0], 100.0);
    // The first ink is a letter, not a dot, in a narrow box abutting the prior word.
    words.push(printed(
        &mut image,
        ".go/I",
        [159.0, 90.0, 191.0, 100.0],
        [159.0, 90.0, 162.5, 99.0],
    ));
    clean_scan_marks(&mut words, &image, (400.0, 200.0));
    assert_eq!(words[2].text, "go/I");
    for (previous, text, expected) in [
        ("Wait..", ".you", ".you"),
        ("Wait", ".5", ".5"),
        ("Wait", ".NET", ".NET"),
    ] {
        let mut image = GrayImage::from_pixel(1600, 800, Luma([255]));
        let mut words = vec![
            printed(
                &mut image,
                previous,
                [40.0, 90.0, 82.0, 100.0],
                [40.0, 90.0, 82.0, 99.0],
            ),
            printed(
                &mut image,
                text,
                [100.0, 90.0, 128.0, 100.0],
                [107.0, 90.0, 128.0, 99.0],
            ),
        ];
        let width = if previous == "Wait.." { 0.75 } else { 2.0 };
        printed(
            &mut image,
            "",
            [0.0; 4],
            [100.0, 98.0, 100.0 + width, 100.0],
        );
        clean_scan_marks(&mut words, &image, (400.0, 200.0));
        assert_eq!(words[1].text, expected);
    }
}
