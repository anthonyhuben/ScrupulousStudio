use super::*;

fn package(body: &str, parts: &[(&str, &str)]) -> Vec<u8> {
    let document = format!(
        "<w:document xmlns:w=\"urn:word\" xmlns:r=\"urn:rels\"><w:body>{body}</w:body></w:document>"
    );
    let mut entries = vec![("word/document.xml", document.as_bytes(), true)];
    entries.extend(
        parts
            .iter()
            .map(|(name, data)| (*name, data.as_bytes(), true)),
    );
    zip::pack(&entries).unwrap()
}

fn texts(doc: &Document) -> Vec<&str> {
    doc.paragraphs.iter().map(|p| p.text.as_str()).collect()
}

#[test]
fn inherited_styles_defaults_and_partial_direct_properties() {
    let styles = r#"<w:styles xmlns:w="urn:word">
      <w:docDefaults><w:rPrDefault><w:rPr><w:i/></w:rPr></w:rPrDefault></w:docDefaults>
      <w:style w:type="paragraph" w:styleId="Cue"><w:name w:val="Character"/></w:style>
      <w:style w:type="paragraph" w:styleId="Custom"><w:name w:val="My cue"/><w:basedOn w:val="Cue"/>
        <w:pPr><w:jc w:val="center"/><w:ind w:left="2000" w:right="800"/></w:pPr>
      </w:style>
      <w:style w:type="character" w:styleId="Em"><w:name w:val="Emphasis"/><w:rPr><w:b/><w:highlight w:val="yellow"/></w:rPr></w:style>
    </w:styles>"#;
    let body = r#"<w:p><w:pPr><w:pStyle w:val="Custom"/><w:ind w:left="2200"/></w:pPr>
      <w:r><w:rPr><w:rStyle w:val="Em"/></w:rPr><w:t>ÉVA</w:t></w:r></w:p>"#;
    let bytes = package(body, &[("word/styles.xml", styles)]);
    let doc = read(&bytes).unwrap();
    let p = &doc.paragraphs[0];
    assert_eq!(p.kind, Element::Character);
    assert!(p.style.bold && p.style.italic && p.style.highlight);
    let format = p.format_override.as_ref().unwrap();
    assert_eq!(format.alignment, Some(TitleAlignment::Center));
    assert_eq!(format.left_indent_milli_inches, Some(2528));
    assert_eq!(format.right_indent_milli_inches, Some(6944));
}

#[test]
fn inline_page_breaks_keep_order_and_unicode_styles() {
    let doc = read_xml(
        r#"<document><body><p><r><t>雪</t></r>
      <r><rPr><i/></rPr><t> café</t><br type="page"/><t>後</t></r>
      <r><t> end</t></r></p></body></document>"#,
    )
    .unwrap();
    assert_eq!(texts(&doc), ["雪 café", "", "後 end"]);
    assert_eq!(doc.paragraphs[1].kind, Element::PageBreak);
    let first = &doc.paragraphs[0];
    assert!(
        TextStyleRange::at(&first.style_ranges, 1)
            .unwrap_or(first.style)
            .italic
    );
    let last = &doc.paragraphs[2];
    assert!(
        TextStyleRange::at(&last.style_ranges, 0)
            .unwrap_or(last.style)
            .italic
    );
    assert!(
        !TextStyleRange::at(&last.style_ranges, 2)
            .unwrap_or(last.style)
            .italic
    );
}

#[test]
fn nested_controls_tables_and_text_boxes_preserve_reading_order() {
    let doc = read_xml(r#"<document><body>
      <sdt><sdtPr><alias val="ignored"/></sdtPr><sdtContent><p><r><t>Start</t></r></p></sdtContent></sdt>
      <tbl><tr><tc><p><r><t>Cell</t></r></p><tbl><tr><tc><sdt><sdtContent>
        <p><r><t>Nested</t></r></p></sdtContent></sdt></tc></tr></tbl></tc></tr></tbl>
      <p><r><t>Anchor</t><drawing><txbxContent><p><r><t>Box</t></r></p></txbxContent></drawing></r></p>
      <del><p><r><t>Deleted</t></r></p></del>
      <AlternateContent><Choice><p><r><t>Choice</t></r></p></Choice>
        <Fallback><p><r><t>Duplicate</t></r></p></Fallback></AlternateContent>
      <p><r><t>End</t></r></p>
    </body></document>"#).unwrap();
    assert_eq!(
        texts(&doc),
        ["Start", "Cell", "Nested", "Anchor", "Box", "Choice", "End"]
    );
}

#[test]
fn comments_and_notes_follow_relationships_and_anchor_to_paragraphs() {
    let rels = r#"<Relationships>
      <Relationship Id="c" Type="urn:rel/comments" Target="../annotations/comments.xml"/>
      <Relationship Id="f" Type="urn:rel/footnotes" Target="notes/foot.xml"/>
      <Relationship Id="e" Type="urn:rel/endnotes" Target="https://example.com" TargetMode="External"/>
    </Relationships>"#;
    let comments = r#"<comments><comment id="7" author="Editor"><p><r><t>Check this.</t></r></p></comment></comments>"#;
    let footnotes = r#"<footnotes><footnote id="-1" type="separator"><p/></footnote>
      <footnote id="2"><p><r><t>First line</t></r></p><p><r><t>Second line</t></r></p></footnote></footnotes>"#;
    let body = r#"<p><commentRangeStart id="7"/><r><t>Text</t><footnoteReference id="2"/></r>
      <commentRangeEnd id="7"/><r><commentReference id="7"/></r></p>"#;
    let bytes = package(
        body,
        &[
            ("word/_rels/document.xml.rels", rels),
            ("annotations/comments.xml", comments),
            ("word/notes/foot.xml", footnotes),
        ],
    );
    let result = read_with_diagnostics(&bytes).unwrap();
    assert_eq!(texts(&result.document), ["Text"]);
    assert_eq!(result.document.notes.len(), 2);
    assert!(
        result
            .document
            .notes
            .iter()
            .all(|n| n.paragraph == result.document.paragraphs[0].id)
    );
    assert_eq!(
        result.document.notes[0].text,
        "Comment by Editor: Check this."
    );
    assert_eq!(
        result.document.notes[1].text,
        "Footnote 2: First line\nSecond line"
    );
    result.document.validate().unwrap();
}

#[test]
fn list_styles_and_non_restarting_levels() {
    let styles = r#"<styles><style type="paragraph" styleId="List"><name val="List"/>
      <pPr><numPr><numId val="3"/><ilvl val="1"/></numPr></pPr></style></styles>"#;
    let numbering = r#"<numbering><abstractNum abstractNumId="1">
      <lvl ilvl="0"><start val="0"/><numFmt val="decimalZero"/><lvlText val="%1."/><suff val="space"/></lvl>
      <lvl ilvl="1"><start val="1"/><numFmt val="lowerLetter"/><lvlText val="%1.%2"/>
        <lvlRestart val="0"/><suff val="space"/></lvl></abstractNum>
      <num numId="3"><abstractNumId val="1"/></num></numbering>"#;
    let body = r#"<p><pPr><numPr><numId val="3"/><ilvl val="0"/></numPr></pPr><r><t>Top</t></r></p>
      <p><pPr><pStyle val="List"/></pPr><r><t>One</t></r></p>
      <p><pPr><numPr><numId val="3"/><ilvl val="0"/></numPr></pPr><r><t>Next</t></r></p>
      <p><pPr><pStyle val="List"/></pPr><r><t>Two</t></r></p>"#;
    let doc = read(&package(
        body,
        &[
            ("word/styles.xml", styles),
            ("word/numbering.xml", numbering),
        ],
    ))
    .unwrap();
    assert_eq!(texts(&doc), ["00. Top", "00.a One", "01. Next", "01.b Two"]);
}

#[test]
fn prose_styles_select_long_form_workspace() {
    let doc = read_xml(
        r#"<document><body>
      <p><pPr><pStyle val="Heading1"/></pPr><r><t>Chapter One</t></r></p>
      <p><r><t>The door opened.</t></r></p></body></document>"#,
    )
    .unwrap();
    assert!(doc.kind.is_novel());
    assert_eq!(
        doc.paragraphs[0].definition.as_deref(),
        Some("Chapter Title")
    );
    assert_eq!(doc.paragraphs[0].markup_heading_level, Some(1));
    assert_eq!(doc.paragraphs[1].definition.as_deref(), Some("Body Text"));
}

#[test]
fn malformed_optional_annotation_part_does_not_discard_story() {
    let rels = r#"<Relationships><Relationship Id="c" Type="urn:rel/comments" Target="comments.xml"/></Relationships>"#;
    let result = read_with_diagnostics(&package(
        "<p><r><t>Keep</t></r></p>",
        &[
            ("word/_rels/document.xml.rels", rels),
            ("word/comments.xml", "<broken>"),
        ],
    ))
    .unwrap();
    assert_eq!(texts(&result.document), ["Keep"]);
    assert!(
        result
            .diagnostics
            .warnings
            .iter()
            .any(|w| w.contains("comment"))
    );
}

#[test]
fn rejects_dtd_and_preserves_field_results_without_instructions() {
    assert!(
        read_xml("<!DOCTYPE document [<!ENTITY x 'bad'>]><document><body/></document>").is_err()
    );
    let doc = read_xml(
        r#"<document><body><p>
      <r><fldChar fldCharType="begin"/></r><r><instrText> AUTHOR </instrText></r>
      <r><fldChar fldCharType="separate"/></r><r><t>Jane</t></r><r><fldChar fldCharType="end"/></r>
      <fldSimple instr="DATE"><r><t> 2026</t></r></fldSimple></p></body></document>"#,
    )
    .unwrap();
    assert_eq!(texts(&doc), ["Jane 2026"]);
}

#[test]
fn tracked_changes_keep_insertions_and_deletion_positions() {
    let doc = read_xml(
        r#"<document><body>
      <p><r><t>雪</t></r><ins author="Ada" date="2026-01-01T00:00:00Z"><r><t>明</t></r></ins>
      <del author="Ada" date="2026-01-01T00:00:00Z"><r><delText>old</delText></r></del>
      <r><t> done</t></r></p>
      <p><del author="Ben"><r><delText>removed</delText></r></del></p>
    </body></document>"#,
    )
    .unwrap();
    assert_eq!(texts(&doc), ["雪明 done", ""]);
    assert_eq!(doc.revisions.len(), 2);
    let first = &doc.paragraphs[0];
    assert_eq!(
        (first.revision_ranges[0].start, first.revision_ranges[0].end),
        (1, 2)
    );
    assert_eq!(first.deletion_marks[0].offset, 2);
    assert_eq!(doc.paragraphs[1].deletion_marks[0].offset, 0);
    assert!(!doc.revision_settings.enabled);
    assert_eq!(
        doc.revision_settings.display,
        scrupulous_studio_doc::RevisionDisplay::All
    );
}
