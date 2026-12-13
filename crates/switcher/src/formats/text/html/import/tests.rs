use super::*;
use crate::html::write;

#[test]
fn mixed_html_emphasis_survives_css_scopes_line_breaks_and_round_trip() {
    let source = r#"<html><head><style>
        .strong { font-weight: 700 } .normal { font-weight: normal }
      </style></head><body>
        <p data-element="Action">Élise <span class="strong">steps <i>inside</i></span> and <u>pauses</u>.</p>
        <p data-element="Action" class="strong">Still <span class="normal">here</span> <span>now</span>.</p>
        <p data-element="Dialogue"><b>Wait.</b><br>Then <del>stop</del>.</p>
      </body></html>"#;
    let imported = crate::decode_format(crate::ImportFormat::Html, source.as_bytes()).unwrap();
    let reopened =
        crate::decode_format(crate::ImportFormat::Html, write(&imported).as_bytes()).unwrap();
    for document in [&imported, &reopened] {
        let text: Vec<_> = document
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(
            text,
            [
                "Élise **steps *inside*** and _pauses_.",
                "**Still** here **now.**",
                "**Wait.**\nThen ~~stop~~."
            ]
        );
    }
}

#[test]
fn preformatted_html_retains_emphasis_across_wrapped_action_lines() {
    let source = "<pre>INT. ROOM - DAY\n\n    A <b>door</b> opens.\n    <em>Quiet.</em>\n</pre>";
    let document = crate::decode_format(crate::ImportFormat::Html, source.as_bytes()).unwrap();
    assert_eq!(document.paragraphs[1].kind, Element::Action);
    assert_eq!(document.paragraphs[1].text, "A **door** opens. *Quiet.*");
}

#[test]
fn unicode_html_titles_do_not_panic_and_known_site_suffixes_are_removed() {
    let html =
        "<html><head><title>Élise’s Story</title></head><body><p>INT. ROOM - DAY</p></body></html>";
    let document = read(html).unwrap();
    assert_eq!(document.title_page.title, "Élise’s Story");
    assert_eq!(clean_html_title("Élise - IMSDb"), "Élise");
}

#[test]
fn exported_scene_navigation_is_not_imported_as_screenplay_text() {
    let mut document = Document::default();
    document.paragraphs = vec![
        Paragraph::new(1, Element::SceneHeading, "INT. ROOM - DAY"),
        Paragraph::new(2, Element::Action, "The room is empty."),
    ];
    document.next_id = 3;

    let reopened = read(&write(&document)).unwrap();
    assert_eq!(reopened.paragraphs.len(), document.paragraphs.len());
    assert_eq!(reopened.paragraphs[0].text, "INT. ROOM - DAY");
    assert_eq!(reopened.paragraphs[1].text, "The room is empty.");
}

#[test]
fn preformatted_html_supports_tabs_bold_cues_and_shots() {
    let html = r#"
    <html><head><title>Night Shift - IMSDb</title></head><body>
    <pre>
                        NIGHT SHIFT
                        Written by
                        Jane Doe
                        October 15, 2026

    FADE IN:

    12   <b>INT. CONTROL ROOM - NIGHT</b>   12

    Monitors flicker in the dark.

    ANGLE: THE MAIN SCREEN

    <b>                         MARCUS (V.O.)</b>
                    (whispering)
            Do you see the signal
            coming through the static?

                                                    CUT TO:
    </pre></body></html>
    "#;
    let doc = read(html).unwrap();
    assert_eq!(doc.title_page.title, "NIGHT SHIFT");
    assert_eq!(doc.title_page.author, "Jane Doe");
    assert_eq!(doc.paragraphs[0].kind, Element::Shot);
    assert_eq!(doc.paragraphs[1].kind, Element::SceneHeading);
    assert_eq!(doc.paragraphs[1].scene_number.as_deref(), Some("12"));
    assert_eq!(doc.paragraphs[1].text, "INT. CONTROL ROOM - NIGHT");
    assert_eq!(doc.paragraphs[3].kind, Element::Shot);
    assert_eq!(doc.paragraphs[3].text, "ANGLE: THE MAIN SCREEN");
    assert_eq!(doc.paragraphs[4].kind, Element::Character);
    assert_eq!(doc.paragraphs[4].text, "MARCUS (V.O.)");
    assert_eq!(doc.paragraphs[5].kind, Element::Parenthetical);
    assert_eq!(doc.paragraphs[6].kind, Element::Dialogue);
    assert_eq!(
        doc.paragraphs[6].text,
        "Do you see the signal coming through the static?"
    );
    assert_eq!(doc.paragraphs[7].kind, Element::Transition);
}

#[test]
fn css_stylesheet_and_inline_margin_html_imports() {
    let html = r#"
    <!DOCTYPE html>
    <html><head><style>
    p.s1 { margin-left: 0in; font-weight: bold; }
    p.s2 { margin-left: 0in; }
    p.s3 { margin-left: 2.2in; }
    p.s4 { margin-left: 1.5in; }
    p.s5 { margin-left: 1.0in; }
    p.s6 { text-align: right; }
    </style></head><body>
    <p class="s1">EXT. ROOFTOP - NIGHT</p>
    <p class="s2">Rain hammers the gravel.</p>
    <p class="s3">ELENA</p>
    <p class="s4">(shivering)</p>
    <p class="s5">We can't stay out here.</p>
    <p class="s6">SMASH CUT TO:</p>
    </body></html>
    "#;
    let doc = read(html).unwrap();
    let kinds: Vec<Element> = doc.paragraphs.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        vec![
            Element::SceneHeading,
            Element::Action,
            Element::Character,
            Element::Parenthetical,
            Element::Dialogue,
            Element::Transition,
        ]
    );
}

#[test]
fn transcript_colon_table_and_dl_formats_import() {
    let html = r#"
    <html><body>
    <p>[Scene: Central Perk - Day]</p>
    <p><b>MONICA:</b> (excited) Guess who just called?</p>
    <table>
      <tr><td>99</td><td>INT. HALLWAY - CONTINUOUS</td><td>99</td></tr>
      <tr><td>CHANDLER</td><td>Could this hallway be any narrower?</td></tr>
    </table>
    <dl>
      <dt>JOEY</dt>
      <dd>(grinning)</dd>
      <dd>How you doin'?</dd>
    </dl>
    </body></html>
    "#;
    let doc = read(html).unwrap();
    assert_eq!(doc.paragraphs[0].kind, Element::SceneHeading);
    assert_eq!(doc.paragraphs[1].kind, Element::Character);
    assert_eq!(doc.paragraphs[1].text, "MONICA");
    assert_eq!(doc.paragraphs[2].kind, Element::Parenthetical);
    assert_eq!(doc.paragraphs[3].kind, Element::Dialogue);
    assert_eq!(doc.paragraphs[4].kind, Element::SceneHeading);
    assert_eq!(doc.paragraphs[4].scene_number.as_deref(), Some("99"));
    assert_eq!(doc.paragraphs[5].kind, Element::Character);
    assert_eq!(doc.paragraphs[5].text, "CHANDLER");
    assert_eq!(doc.paragraphs[6].kind, Element::Dialogue);
    assert_eq!(doc.paragraphs[7].kind, Element::Character);
    assert_eq!(doc.paragraphs[7].text, "JOEY");
    assert_eq!(doc.paragraphs[8].kind, Element::Parenthetical);
    assert_eq!(doc.paragraphs[9].kind, Element::Dialogue);
}

#[test]
fn nbsp_indented_and_dual_dialogue_html_imports() {
    let html = r#"
    <html><body>
    <p>INT. STUDIO - DAY</p>
    <p>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;HOST<br>
    &nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;Welcome back to the show!</p>
    <div class="dual-dialogue">
      <div class="dual-left">
        <p class="character">ALICE</p>
        <p class="dialogue">Mine!</p>
      </div>
      <div class="dual-right">
        <p class="character">BOB</p>
        <p class="dialogue">No, mine!</p>
      </div>
    </div>
    </body></html>
    "#;
    let doc = read(html).unwrap();
    assert_eq!(doc.paragraphs[0].kind, Element::SceneHeading);
    assert_eq!(doc.paragraphs[1].kind, Element::Character);
    assert_eq!(doc.paragraphs[1].text, "HOST");
    assert_eq!(doc.paragraphs[2].kind, Element::Dialogue);
    assert_eq!(doc.paragraphs[3].kind, Element::Character);
    assert!(!doc.paragraphs[3].dual);
    assert_eq!(doc.paragraphs[5].kind, Element::Character);
    assert_eq!(doc.paragraphs[5].text, "BOB");
    assert!(doc.paragraphs[5].dual);
}

#[test]
fn html_source_line_wraps_collapse_without_losing_nonbreaking_indents() {
    let html = "<html><body><p>INT. HALLWAY -\n  NIGHT</p><p>A guard\n\tsteps toward the door.</p><p>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;MAYA</p></body></html>";
    let doc = read(html).unwrap();
    assert_eq!(doc.paragraphs[0].kind, Element::SceneHeading);
    assert_eq!(doc.paragraphs[0].text, "INT. HALLWAY - NIGHT");
    assert_eq!(doc.paragraphs[1].text, "A guard steps toward the door.");
    assert_eq!(doc.paragraphs[2].kind, Element::Character);
}

#[test]
fn centered_preamble_sections_do_not_hide_writer_or_date_metadata() {
    let html = r#"<html><head><title>Selected Scenes from Sample Series</title></head><body>
        <p align="center">Selected Scenes from Sample Series</p>
        <p align="center">A Familiar Face</p>
        <p align="center">(August 2, 1999)</p>
        <p align="center">Written by: Doug Petrie</p>
        <p align="center">A Familiar Face</p>
        <p>INT. CITY STREET - NIGHT</p>
    </body></html>"#;
    let doc = read(html).unwrap();
    assert_eq!(doc.title_page.title, "A Familiar Face");
    assert_eq!(doc.title_page.credit, "Written by");
    assert_eq!(doc.title_page.author, "Doug Petrie");
    assert_eq!(doc.title_page.draft_date, "August 2, 1999");
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| { p.kind == Element::Section && p.text == "A Familiar Face" })
    );
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| { p.kind == Element::SceneHeading && p.text == "INT. CITY STREET - NIGHT" })
    );
}

#[test]
fn wrapped_speech_retains_caps_inline_directions_and_lyric_lines() {
    let html = r#"<p>INT. STATION - NIGHT
        <center>HOST<br>EVERYONE INSIDE!<br>LEAVE THE DOORS OPEN<br>AND KEEP QUIET
        <p>GUEST (O.S.) I heard you.
        <p>HOST<br>(whispering (to the guard)) <em>Stay here.</em><br>I'll be back.
        <p>GUEST<br>(sings)<br>THE MOON IS HIGH<br>AND SO AM I</center>
        <p>ON THE CLOCK<p>Its hands stop.</p>"#;
    let document = crate::decode(std::path::Path::new("station.html"), html.as_bytes()).unwrap();
    let paragraphs: Vec<_> = document
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str()))
        .collect();
    assert_eq!(
        paragraphs,
        [
            (Element::SceneHeading, "INT. STATION - NIGHT"),
            (Element::Character, "HOST"),
            (
                Element::Dialogue,
                "EVERYONE INSIDE! LEAVE THE DOORS OPEN AND KEEP QUIET"
            ),
            (Element::Character, "GUEST (O.S.)"),
            (Element::Dialogue, "I heard you."),
            (Element::Character, "HOST"),
            (Element::Parenthetical, "(whispering (to the guard))"),
            (Element::Dialogue, "*Stay here.* I'll be back."),
            (Element::Character, "GUEST"),
            (Element::Parenthetical, "(sings)"),
            (Element::Lyrics, "THE MOON IS HIGH\nAND SO AM I"),
            (Element::Shot, "ON THE CLOCK"),
            (Element::Action, "Its hands stop."),
        ]
    );
}

#[test]
fn legacy_tags_and_numeric_dialogue_survive_filename_import() {
    let html = r#"<table><tr><td>
        <p title="a > b">INT. CONTROL ROOM - DAY 42
        <center><P.HOST<BR>1955.</center>
        <p>Count < 2 and score > 1.<PP>Two seconds pass.</td></tr>
        <tr><td>27</td><td>EXT. STREET - NIGHT</td><td>27</td></tr>
        <tr><td>INT. GARAGE - DAY&nbsp;&nbsp;31B</td></tr>
        </table>"#;
    let document = crate::decode(std::path::Path::new("station.htm"), html.as_bytes()).unwrap();
    let paragraphs: Vec<_> = document
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str(), p.scene_number.as_deref()))
        .collect();
    assert_eq!(
        paragraphs,
        [
            (Element::SceneHeading, "INT. CONTROL ROOM - DAY 42", None),
            (Element::Character, "HOST", None),
            (Element::Dialogue, "1955.", None),
            (Element::Action, "Count < 2 and score > 1.", None),
            (Element::Action, "Two seconds pass.", None),
            (Element::SceneHeading, "EXT. STREET - NIGHT", Some("27")),
            (Element::SceneHeading, "INT. GARAGE - DAY", Some("31B")),
        ]
    );
}

#[test]
fn explicit_action_and_mixed_case_sluglines_keep_their_text() {
    let html = r#"<p data-element="Action">INT. ROOM - DAY A door is drawn on the wall.</p>
        <p>INT. McKay's House - Night</p>
        <p>EXT. STREET - NIGHT CLOSE ON: A STREETLIGHT</p>"#;
    let document = crate::decode(std::path::Path::new("station.html"), html.as_bytes()).unwrap();
    let paragraphs: Vec<_> = document
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str()))
        .collect();
    assert_eq!(
        paragraphs,
        [
            (
                Element::Action,
                "INT. ROOM - DAY A door is drawn on the wall."
            ),
            (Element::SceneHeading, "INT. McKay's House - Night"),
            (Element::SceneHeading, "EXT. STREET - NIGHT"),
            (Element::Shot, "CLOSE ON: A STREETLIGHT"),
        ]
    );
}

#[test]
fn css_and_word_page_breaks_keep_the_content_on_the_intended_side() {
    let html = r#"<style>.new-page { break-before: page }</style>
        <p>INT. CONTROL ROOM - DAY</p>
        <p class="action" style="page-break-after: always">The monitor flickers.</p>
        <p class="action">A red light comes on.</p>
        <span><br clear=all style="mso-special-character:line-break; page-break-before:always"></span>
        <p class="scene-heading">EXT. STREET - DAY</p>
        <p class="new-page action">A car pulls over.</p>"#;
    let document = crate::decode_format(crate::ImportFormat::Html, html.as_bytes()).unwrap();
    let paragraphs: Vec<_> = document
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str()))
        .collect();
    assert_eq!(
        paragraphs,
        [
            (Element::SceneHeading, "INT. CONTROL ROOM - DAY"),
            (Element::Action, "The monitor flickers."),
            (Element::PageBreak, ""),
            (Element::Action, "A red light comes on."),
            (Element::PageBreak, ""),
            (Element::SceneHeading, "EXT. STREET - DAY"),
            (Element::PageBreak, ""),
            (Element::Action, "A car pulls over."),
        ]
    );
}

#[test]
fn legacy_dialogue_recovers_wrapped_directions_and_malformed_center_tags() {
    let html = r#"<p>INT. CONTROL ROOM - DAY</p>
        <p>HOST<br><center>(to the<br><i>night guard</i>)<br>Stay right here.</center>
        <p><CENTERGUEST (CONT'D)<BR>No problem.</center>
        <p><CENTER? HOST>BR>I'll be back soon.</center>
        <p><center>GUEST,br&gt; I'll be waiting.</center>"#;
    let document = crate::decode(std::path::Path::new("station.html"), html.as_bytes()).unwrap();
    let paragraphs: Vec<_> = document
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str()))
        .collect();
    assert_eq!(
        paragraphs,
        [
            (Element::SceneHeading, "INT. CONTROL ROOM - DAY"),
            (Element::Character, "HOST"),
            (Element::Parenthetical, "(to the *night guard*)"),
            (Element::Dialogue, "Stay right here."),
            (Element::Character, "GUEST (CONT'D)"),
            (Element::Dialogue, "No problem."),
            (Element::Character, "HOST"),
            (Element::Dialogue, "I'll be back soon."),
            (Element::Character, "GUEST"),
            (Element::Dialogue, "I'll be waiting."),
        ]
    );
}

#[test]
fn archive_layout_distinguishes_scene_sections_transitions_and_linked_prose() {
    let html = r#"<style>.scene-label { background-color: lime; text-align: center }</style>
        <table>
        <tr><td class=scene-label><strong>Meeting Again</strong></td></tr>
        <tr><td><p>INT. CONTROL ROOM - DAY</p>
        <p>The host points to:</p><p>A red door.</p>
        <p>Then CUT TO:</p><p>ITN. HALLWAY - DAY</p>
        <p>OMITTED</p><p>WHAT THE HOST SEES</p><p>A map.</p>
        <p>The host <a href="/map">reads the map</a>.</p>
        <p align=center>Continue on to <a href="/two">Part Two</a></p>
        </td></tr>
        <tr><td class=scene-label><strong>GUEST</strong><br>Someone's coming.</td></tr>
        </table>"#;
    let document = crate::decode(std::path::Path::new("station.htm"), html.as_bytes()).unwrap();
    let paragraphs: Vec<_> = document
        .paragraphs
        .iter()
        .map(|p| (p.kind, p.text.as_str()))
        .collect();
    assert_eq!(
        paragraphs,
        [
            (Element::Section, "**Meeting Again**"),
            (Element::SceneHeading, "INT. CONTROL ROOM - DAY"),
            (Element::Action, "The host points to:"),
            (Element::Action, "A red door."),
            (Element::Transition, "Then CUT TO:"),
            (Element::SceneHeading, "ITN. HALLWAY - DAY"),
            (Element::Action, "OMITTED"),
            (Element::Shot, "WHAT THE HOST SEES"),
            (Element::Action, "A map."),
            (Element::Action, "The host reads the map."),
            (Element::Character, "**GUEST**"),
            (Element::Dialogue, "Someone's coming."),
        ]
    );
}

#[test]
fn parallel_table_cells_require_two_complete_speeches() {
    let doc = read(
        r#"<p>INT. CABIN - NIGHT</p><table>
        <tr><td align=middle>ADA<br>(French)<br>Bonjour !</td>
            <td align=middle>ADA<br>(English)<br>Hello!</td></tr>
        <tr><td align=center>BOB<br>Wait!</td><td align=center>ADA<br>Stop!</td></tr>
        <tr><td>BOB</td><td>All right.</td></tr>
        </table><center>ADA<br>Good.</center>"#,
    )
    .unwrap();
    let cues: Vec<_> = doc
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::Character)
        .map(|p| (p.text.as_str(), p.dual))
        .collect();
    assert_eq!(
        cues,
        [
            ("ADA", false),
            ("ADA", true),
            ("BOB", false),
            ("ADA", true),
            ("BOB", false),
            ("ADA", false)
        ]
    );
}

#[test]
fn camera_directions_and_unusual_names_keep_speech_boundaries() {
    let doc = read(
        "<p>INT. OFFICE - DAY</p><p>HER P.O.V. – THE WINDOW</p>
        <p>Rain falls.</p><center>COLONEL McKAY<br>(quietly)<br>Wait.<p>R.J. (O.S.)<br>WHY?</center>
        <p>LOW ANGLE ON THE DOOR</p><p>It opens.</p>",
    )
    .unwrap();
    let kinds: Vec<_> = doc.paragraphs.iter().map(|p| p.kind).collect();
    use Element::*;
    assert_eq!(
        kinds,
        [
            SceneHeading,
            Shot,
            Action,
            Character,
            Parenthetical,
            Dialogue,
            Character,
            Dialogue,
            Shot,
            Action
        ]
    );
    assert_eq!(doc.paragraphs[3].text, "COLONEL McKAY");
    assert!(!is_character_cue("WAIT."));
    assert!(!is_character_cue("R.J..."));
}

#[test]
fn opening_fade_and_ellipsis_preserve_speech_and_emphasis() {
    let source = "<title>Wait&hellip;</title><p>Teaser</p><p>FADE IN:</p>
        <p>INT. OFFICE - DAY</p><p>Wait… <b>here&#8230;</b> now&hellip;</p>
        <p>FADE OUT.</p><p>FADE IN:</p>";
    let doc = crate::decode_format(crate::ImportFormat::Html, source.as_bytes()).unwrap();
    assert_eq!(doc.title_page.title, "Wait...");
    let fades: Vec<_> = doc
        .paragraphs
        .iter()
        .filter(|p| p.text == "FADE IN:")
        .map(|p| p.kind)
        .collect();
    assert_eq!(fades, [Element::Shot, Element::Transition]);
    assert!(
        doc.paragraphs
            .iter()
            .any(|p| p.text == "Wait...**here...**now...")
    );
}

#[test]
fn only_plain_cuts_immediately_before_scene_headings_are_omitted() {
    let doc = crate::decode_format(
        crate::ImportFormat::Html,
        b"<p>FADE IN:</p><p><b>CUT TO:</b></p><p>INT. LAB - DAY</p>
        <p>CUT TO:</p><p>A clock ticks.</p><p>EXT. PARK - DAY</p>
        <p>SMASH CUT TO:</p><p>INT. HALL - NIGHT</p>
        <p>CUT TO:</p><p>CUT TO:</p><p>EXT. STREET - NIGHT</p><p>CUT TO:</p>",
    )
    .unwrap();
    let text: Vec<_> = doc.paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(
        text,
        [
            "FADE IN:",
            "INT. LAB - DAY",
            "CUT TO:",
            "A clock ticks.",
            "EXT. PARK - DAY",
            "SMASH CUT TO:",
            "INT. HALL - NIGHT",
            "CUT TO:",
            "EXT. STREET - NIGHT",
            "CUT TO:"
        ]
    );
}
