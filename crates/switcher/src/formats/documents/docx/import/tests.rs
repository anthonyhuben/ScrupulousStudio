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

#[test]
fn flat_opc_uses_relationships_for_styles_and_comments() {
    let flat = r#"<pkg:package xmlns:pkg="urn:package" xmlns:w="urn:word">
      <pkg:part pkg:name="/_rels/.rels"><pkg:xmlData><Relationships>
        <Relationship Id="root" Type="urn:rel/officeDocument" Target="docs/story.xml"/>
      </Relationships></pkg:xmlData></pkg:part>
      <pkg:part pkg:name="/docs/story.xml"><pkg:xmlData><w:document><w:body>
        <w:p><w:pPr><w:pStyle w:val="Cue"/></w:pPr><w:r><w:t>ÉVA &amp; CO</w:t></w:r>
        <w:commentReference w:id="9"/></w:p>
      </w:body></w:document></pkg:xmlData></pkg:part>
      <pkg:part pkg:name="/docs/_rels/story.xml.rels"><pkg:xmlData><Relationships>
        <Relationship Id="s" Type="urn:rel/styles" Target="../sty/defs.xml"/>
        <Relationship Id="c" Type="urn:rel/comments" Target="../sty/comments.xml"/>
      </Relationships></pkg:xmlData></pkg:part>
      <pkg:part pkg:name="/sty/defs.xml"><pkg:xmlData><w:styles>
        <w:style w:type="paragraph" w:styleId="Cue"><w:name w:val="Character"/></w:style>
      </w:styles></pkg:xmlData></pkg:part>
      <pkg:part pkg:name="/sty/comments.xml"><pkg:xmlData><comments>
        <comment id="9" author="A"><p><r><t>Review</t></r></p></comment>
      </comments></pkg:xmlData></pkg:part>
      <pkg:part pkg:name="/media/picture.png"><pkg:binaryData>AAAA</pkg:binaryData></pkg:part>
    </pkg:package>"#;
    let doc = read_xml(flat).unwrap();
    assert_eq!(texts(&doc), ["ÉVA & CO"]);
    assert_eq!(doc.paragraphs[0].kind, Element::Character);
    assert_eq!(doc.notes[0].text, "Comment by A: Review");
}

#[test]
fn flat_opc_rejects_duplicate_parts_and_missing_story() {
    assert!(
        read_xml(
            r#"<package><part name="/word/document.xml"><xmlData><document/></xmlData></part>
      <part name="/WORD/document.xml"><xmlData><document/></xmlData></part></package>"#
        )
        .is_err()
    );
    assert!(read_xml("<package/>").is_err());
}

#[test]
fn nested_field_results_do_not_leak_into_instructions() {
    let doc = read_xml(r#"<document><body>
      <p><r><t>Before </t><fldChar fldCharType="begin"/><instrText>IF </instrText></r>
        <r><fldChar fldCharType="begin"/><instrText>MERGEFIELD</instrText>
        <fldChar fldCharType="separate"/><t>hidden</t><fldChar fldCharType="end"/></r></p>
      <p><r><fldChar fldCharType="separate"/><t>visible</t><fldChar fldCharType="end"/><t> after</t></r></p>
      <p><r><fldChar fldCharType="begin"/><t>unbalanced stays</t></r></p>
    </body></document>"#).unwrap();
    assert_eq!(texts(&doc), ["Before", "visible after", "unbalanced stays"]);
}

#[test]
fn text_box_fields_do_not_change_the_host_story() {
    let doc = read_xml(
        r#"<document><body>
      <p><r><t>Host</t><drawing><txbxContent><p><r><fldChar fldCharType="begin"/>
        <instrText>FIELD</instrText><fldChar fldCharType="separate"/><t>Box result</t>
        <fldChar fldCharType="end"/></r></p></txbxContent></drawing></r></p>
      <p><r><t>Next</t></r></p></body></document>"#,
    )
    .unwrap();
    assert_eq!(texts(&doc), ["Host", "Box result", "Next"]);
}

#[test]
fn equations_keep_structure_in_editable_text() {
    let doc = read_xml(r#"<document xmlns:m="urn:math"><body><p>
      <r><t>Formula </t></r><m:oMath><m:f>
        <m:num><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:num>
        <m:den><m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e><m:r><m:t>y</m:t></m:r></m:e></m:rad></m:den>
      </m:f></m:oMath></p>
      <p><m:oMathPara><m:oMath><m:m><m:mr><m:e><m:r><m:t>a</m:t></m:r></m:e>
        <m:e><m:r><m:t>b</m:t></m:r></m:e></m:mr><m:mr><m:e><m:r><m:t>c</m:t></m:r></m:e>
        <m:e><m:r><m:t>d</m:t></m:r></m:e></m:mr></m:m></m:oMath></m:oMathPara></p>
    </body></document>"#).unwrap();
    assert_eq!(texts(&doc), ["Formula (x^(2))/(√(y))", "[a, b; c, d]"]);
}

#[test]
fn symbol_fonts_decode_runs_and_explicit_symbols() {
    let styles = r#"<styles><style type="character" styleId="Greek"><rPr><rFonts ascii="Symbol"/></rPr></style></styles>"#;
    let body = r#"<p><r><rPr><rStyle val="Greek"/></rPr><t>Abg</t></r>
      <r><sym font="Wingdings" char="F0FC"/><sym font="Wingdings 2" char="0052"/></r>
      <r><rPr><rFonts ascii="Symbol"/></rPr><t>F0</t></r>
      <r><rPr><rFonts ascii="Arial"/></rPr><t>ABC</t></r></p>"#;
    let doc = read(&package(body, &[("word/styles.xml", styles)])).unwrap();
    assert_eq!(texts(&doc), ["Αβγ✓☑Φ0ABC"]);
}

#[test]
fn alternative_format_chunks_are_imported_at_their_anchors() {
    let rels = r#"<Relationships>
      <Relationship Id="h" Type="urn:rel/aFChunk" Target="../chunks/body.bin"/>
      <Relationship Id="r" Type="urn:rel/aFChunk" Target="chunk.rtf"/>
      <Relationship Id="x" Type="urn:rel/aFChunk" Target="https://example.com" TargetMode="External"/>
    </Relationships>"#;
    let body = r#"<p><r><t>Before</t></r></p><altChunk id="h"/>
      <p><r><t>Between</t></r></p><altChunk id="r"/><altChunk id="x"/>
      <p><r><t>After</t></r></p>"#;
    let bytes = package(
        body,
        &[
            ("word/_rels/document.xml.rels", rels),
            (
                "chunks/body.bin",
                "<html><body><p>HTML content</p></body></html>",
            ),
            ("word/chunk.rtf", r"{\rtf1\ansi RTF content}"),
        ],
    );
    let result = read_with_diagnostics(&bytes).unwrap();
    assert_eq!(
        texts(&result.document),
        ["Before", "HTML content", "Between", "RTF content", "After"]
    );
    assert!(
        result
            .diagnostics
            .warnings
            .iter()
            .any(|w| w.contains("external"))
    );
}

#[test]
fn alternative_format_chunk_references_are_bounded() {
    let body = "<altChunk id=\"x\"/>".repeat(140);
    let rels = r#"<Relationships><Relationship Id="x" Type="urn:rel/aFChunk" Target="part.txt"/></Relationships>"#;
    let result = read_with_diagnostics(&package(
        &body,
        &[
            ("word/_rels/document.xml.rels", rels),
            ("word/part.txt", "Text"),
        ],
    ))
    .unwrap();
    assert_eq!(result.document.paragraphs.len(), 128);
    assert_eq!(
        result
            .diagnostics
            .warnings
            .iter()
            .filter(|w| w.contains("limit"))
            .count(),
        1
    );
}

#[test]
fn strict_and_flat_xml_are_detected_by_public_import() {
    let strict = r#"<x:document xmlns:x="http://purl.oclc.org/ooxml/wordprocessingml/main">
      <x:body><x:p><x:r><x:t>Strict text</x:t></x:r></x:p></x:body></x:document>"#;
    let doc = crate::decode(std::path::Path::new("strict.xml"), strict.as_bytes()).unwrap();
    assert_eq!(texts(&doc), ["Strict text"]);
    let flat = r#"<p:package xmlns:p="http://schemas.microsoft.com/office/2006/xmlPackage"
      xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
      <p:part p:name="/word/document.xml"><p:xmlData><x:document><x:body>
      <x:p><x:r><x:t>Flat text</x:t></x:r></x:p></x:body></x:document></p:xmlData></p:part></p:package>"#;
    let doc = crate::decode(std::path::Path::new("flat.xml"), flat.as_bytes()).unwrap();
    assert_eq!(texts(&doc), ["Flat text"]);
}

#[test]
fn table_cells_import_text_boxes_and_alternative_parts() {
    let rels = r#"<Relationships><Relationship Id="h" Type="urn:rel/aFChunk" Target="cell.txt"/></Relationships>"#;
    let body = r#"<tbl><tr><tc>
      <p><r><t>Cell</t><drawing><txbxContent><p><r><t>Box</t></r></p></txbxContent></drawing></r></p>
      <altChunk id="h"/><p><r><t>End</t></r></p>
    </tc></tr></tbl>"#;
    let doc = read(&package(
        body,
        &[
            ("word/_rels/document.xml.rels", rels),
            ("word/cell.txt", "Chunk"),
        ],
    ))
    .unwrap();
    assert_eq!(texts(&doc), ["Cell", "Box", "Chunk", "End"]);
}
