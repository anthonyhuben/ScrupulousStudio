use super::*;

#[test]
fn final_draft_13_script_notes_keep_identity_across_studio_and_native_edits() {
    let input = r##"<FinalDraft Version="6"><Content>
      <Paragraph Type="Action"><Text>A😀Z</Text></Paragraph>
      <Paragraph Type="Action"><Text>WIDE</Text></Paragraph>
    </Content><ScriptNotes>
      <TableColumnSettings TableIdentifier="NavDynScriptNotes" SortColumn="Order"
         Label="" Filter="" IsSortAscending="Yes" id="native-notes-tab">
        <Column Width="250">Note</Column>
      </TableColumnSettings>
      <ScriptNote Id="7" Range="0,1" Name="First" Color="#FFFF00000000" Type="Editorial">
        <Paragraph><Text AdornmentStyle="0">Same body</Text></Paragraph>
      </ScriptNote>
      <ScriptNote Id="8" Range="3,4" Name="Second" Color="#0000FFFF0000" Type="Editorial">
        <Paragraph><Text AdornmentStyle="0" Style="Italic">Same body</Text></Paragraph>
      </ScriptNote>
    </ScriptNotes></FinalDraft>"##;
    let mut document = read(input).unwrap();
    document.notes.remove(0);
    let note_id = document.notes[0].id;
    document.notes[0].text = "Studio edit".into();
    document.notes[0].resolved = true;

    let mut exported = xml::parse(&write(&document).unwrap()).unwrap();
    let table = exported.child("ScriptNotes").unwrap();
    let before = xml::parse(input).unwrap();
    let columns = |table: &Node| {
        let mut xml = String::new();
        table
            .child("TableColumnSettings")
            .unwrap()
            .serialize_indented(&mut xml);
        xml
    };
    assert_eq!(
        columns(table),
        columns(before.child("ScriptNotes").unwrap())
    );
    let note = table.child("ScriptNote").unwrap();
    assert_eq!(note.attr("Id"), Some("8"));
    assert_eq!(note.attr("Name"), Some("Second"));
    assert_eq!(note.attr("Range"), Some("3,4"));
    assert_eq!(
        note.child("Paragraph")
            .unwrap()
            .child("Text")
            .unwrap()
            .attr("Style"),
        Some("Italic")
    );

    let mut table = table.clone();
    let note = table
        .elements_mut()
        .find(|node| node.name == "ScriptNote")
        .unwrap();
    note.set("Range", "5,6");
    patch_text(
        note.elements_mut()
            .find(|node| node.name == "Paragraph")
            .unwrap(),
        "Final Draft edit",
    );
    exported.put(table.clone());
    let mut xml = String::new();
    exported.serialize(&mut xml);
    let imported = read(&xml).unwrap();
    assert_eq!(imported.notes.len(), 1);
    assert_eq!(imported.notes[0].id, note_id);
    assert_eq!(imported.notes[0].paragraph, imported.paragraphs[1].id);
    assert_eq!(imported.notes[0].text, "Final Draft edit");
    assert!(imported.notes[0].resolved);

    table
        .children
        .retain(|child| !matches!(child, Child::Element(node) if node.name == "ScriptNote"));
    exported.put(table);
    xml.clear();
    exported.serialize(&mut xml);
    assert!(read(&xml).unwrap().notes.is_empty());

    document.notes[0].text.clear();
    let imported = read(&write(&document).unwrap()).unwrap();
    assert_eq!(imported.notes, document.notes);
    let saved = xml::parse(&write(&imported).unwrap()).unwrap();
    assert_eq!(
        saved
            .child("ScriptNotes")
            .unwrap()
            .elements()
            .filter(|node| node.name == "ScriptNote")
            .count(),
        1
    );
}

#[test]
fn final_draft_13_selection_and_smart_quotes_follow_edits_and_export_options() {
    let input = r#"<FinalDraft DocumentType="Script" Version="6">
      <Content>
        <Paragraph Type="Action"><Text>A😀B</Text></Paragraph>
        <Paragraph Type="Action"><Text>C😀de</Text></Paragraph>
      </Content>
      <PageLayout UsesSmartQuotes="No"/>
      <TextState Scaling="125" Selection="8,9" ShowInvisibles="Yes"/>
    </FinalDraft>"#;
    let mut document = read(input).unwrap();
    assert!(!document.writer_preferences.smart_quotes);
    let first = document.paragraphs[0].id;
    let second = document.paragraphs[1].id;
    assert_eq!(
        document.saved_cursor_position,
        Some(scrupulous_studio_doc::SavedCursorPosition {
            paragraph: second,
            offset: 2,
        })
    );
    let text_state = |document: &Document| {
        let saved = write(document).unwrap();
        xml::parse(&saved)
            .unwrap()
            .child("TextState")
            .unwrap()
            .clone()
    };
    let edits = [TextEdit {
        paragraph: first,
        start: 0,
        end: 1,
        replacement: "Start".into(),
    }];
    preserve_text_edits(&mut document, &edits).unwrap();
    document.edit_text(first, "Start😀B".into()).unwrap();
    assert_eq!(text_state(&document).attr("Selection"), Some("12,13"));
    document.paragraphs.swap(0, 1);
    let state = text_state(&document);
    assert_eq!(state.attr("Selection"), Some("3,4"));
    assert_eq!(state.attr("Scaling"), Some("125"));
    assert_eq!(state.attr("ShowInvisibles"), Some("Yes"));

    document.saved_cursor_position = Some(scrupulous_studio_doc::SavedCursorPosition {
        paragraph: second,
        offset: 1,
    });
    assert_eq!(text_state(&document).attr("Selection"), Some("1,1"));
    document.writer_preferences.save_cursor_position = false;
    assert_eq!(text_state(&document).attr("Selection"), Some("0,0"));
    let xml = write(&document).unwrap();
    assert_eq!(
        xml::parse(&xml)
            .unwrap()
            .child("PageLayout")
            .unwrap()
            .attr("UsesSmartQuotes"),
        Some("No")
    );
    let invalid = read_with_report(&input.replace("8,9", "7,8")).unwrap();
    assert!(invalid.document.saved_cursor_position.is_none());
    assert!(
        invalid
            .issues
            .iter()
            .any(|issue| issue.code == "invalid_fdx_text_selection")
    );
}

#[test]
fn final_draft_13_public_export_builds_linked_tabs_and_keeps_paragraph_identity() {
    let mut document = crate::decode_format(
        crate::ImportFormat::Fountain,
        b"INT. LAB - DAY\n\nOne beat.\n\nAnother beat.\n",
    )
    .unwrap();
    document.page_goal = 88;
    let format = crate::ExportFormat::FinalDraft13;
    let options = crate::DocumentExportOptions::for_format(format, &document);
    let bytes = crate::encode_format_with_options(format, &document, &options).unwrap();
    let mut root = xml::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(root.attr("Version"), Some("6"));
    let outline = root
        .elements()
        .find(|node| node.name == "ElementSettings" && node.attr("Type") == Some("Outline 1"))
        .unwrap();
    let behavior = outline.child("Behavior").unwrap();
    assert_eq!(behavior.attr("ReturnKey"), Some("Summary"));
    assert_eq!(behavior.attr("PaginateAs"), Some("Outline"));
    for kind in ["Summary", "Note"] {
        assert!(
            root.elements()
                .any(|node| node.name == "ElementSettings" && node.attr("Type") == Some(kind))
        );
    }
    let native = crate::encode_format(crate::ExportFormat::FinalDraft13Native, &document).unwrap();
    let native_root = xml::parse(std::str::from_utf8(&native).unwrap()).unwrap();
    assert_eq!(native_root.attr("Version"), Some("6"));
    assert!(native_root.child("ScriptCraftData").is_none());
    let reference = root.child("DocumentRef").unwrap();
    assert!(uuid::Uuid::parse_str(reference.attr("id").unwrap()).is_ok());
    assert_eq!(reference.attr("DateTime").unwrap().len(), 15);
    let mut table_ids = BTreeSet::new();
    for section in ["ScriptNavigatorPreferences", "Characters", "ScriptNotes"] {
        for table in root
            .child(section)
            .unwrap()
            .elements()
            .filter(|n| n.name == "TableColumnSettings")
        {
            table_ids.insert(table.attr("id").unwrap());
        }
    }
    let tabs = root
        .child("Navigator")
        .unwrap()
        .child("Tabs")
        .unwrap()
        .elements()
        .map(|n| n.attr("id").unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(tabs.len(), 4);
    assert_eq!(tabs, table_ids);
    let story_map = root
        .child("DisplayBoards")
        .unwrap()
        .elements()
        .find(|board| board.attr("Type") == Some("StoryMap"))
        .unwrap();
    let lane_levels: Vec<_> = story_map
        .child("Lanes")
        .unwrap()
        .elements()
        .filter_map(|lane| lane.attr("Level"))
        .collect();
    assert_eq!(lane_levels, ["7", "5"]);

    let mut content = root.child("Content").unwrap().clone();
    let original_uuid = content
        .elements()
        .nth(1)
        .unwrap()
        .attr("id")
        .unwrap()
        .to_owned();
    for p in content.elements_mut() {
        p.remove("ScriptCraftId");
    }
    content.children.reverse();
    root.put(content);
    let mut edited = String::new();
    root.serialize(&mut edited);
    let imported = read_with_report(&edited).unwrap();
    assert!(imported.issues.is_empty(), "{:?}", imported.issues);
    let mut reopened = imported.document;
    assert_eq!(reopened.page_goal, 88);
    assert_eq!(reopened.paragraphs[0].id, document.paragraphs[2].id);
    let id = document.paragraphs[1].id;
    assert_eq!(reopened.paragraphs[1].id, id);
    reopened.edit_text(id, "Edited beat.".into()).unwrap();
    reopened.page_goal = 97;
    let output = write(&reopened).unwrap();
    let saved = xml::parse(&output).unwrap();
    let paragraph = saved.child("Content").unwrap().elements().nth(1).unwrap();
    assert_eq!(paragraph.attr("id"), Some(original_uuid.as_str()));
    assert_eq!(
        paragraph.child("Text").unwrap().attr("Font"),
        Some("Courier Final Draft")
    );
    assert_eq!(text(paragraph), "Edited beat.");
    assert_eq!(version13::page_goal(&saved), Some(97));
}

#[test]
fn final_draft_13_preserves_distinct_omitted_scene_ids_in_native_saves() {
    let source =
        include_str!("../../../../../../../ScrupulousSandbox/fixtures/production-native.fdx");
    let document = read(source).unwrap();
    let result =
        write_native_with_report_for_version(&document, FdxTargetVersion::FinalDraft13).unwrap();
    let omitted_ids = |xml: &str| {
        let root = xml::parse(xml).unwrap();
        let placeholder = root
            .child("Content")
            .unwrap()
            .elements()
            .find(|p| p.child("OmittedScene").is_some())
            .unwrap();
        let stored = placeholder
            .child("OmittedScene")
            .unwrap()
            .child("Paragraph")
            .unwrap();
        (
            placeholder.attr("id").unwrap().to_owned(),
            stored.attr("id").unwrap().to_owned(),
        )
    };
    let (outer, inner) = omitted_ids(&result.xml);
    assert_ne!(outer, inner);
    let reopened = read(&result.xml).unwrap();
    assert!(reopened.paragraphs.iter().any(|p| p.omitted));
    let saved = write_native_with_report(&reopened).unwrap().xml;
    assert_eq!(omitted_ids(&saved), (outer, inner));
}

#[test]
fn fdx_export_options_keep_assigned_scene_numbers_when_display_is_off() {
    let input = r#"<FinalDraft DocumentType="Script" Version="5"><Content>
      <Paragraph Type="Scene Heading" Number="15A"><Text>INT. STUDIO - DAY</Text></Paragraph>
    </Content><SceneNumberOptions ShowNumbersOnLeft="No" ShowNumbersOnRight="No"/>
    </FinalDraft>"#;
    let document = read(input).unwrap();
    for format in [
        crate::ExportFormat::FinalDraft12,
        crate::ExportFormat::FinalDraft13,
    ] {
        let mut options = crate::DocumentExportOptions::for_format(format, &document);
        let export = |options: &crate::DocumentExportOptions| {
            let bytes = crate::encode_format_with_options(format, &document, options).unwrap();
            read_bytes(&bytes).unwrap().document
        };
        let kept = export(&options);
        assert!(!kept.show_scene_numbers);
        assert_eq!(kept.paragraphs[0].scene_number.as_deref(), Some("15A"));
        options.include_scene_numbers = Some(false);
        let removed = export(&options);
        assert!(removed.paragraphs[0].scene_number.is_none());
    }
}

#[test]
fn fdx13_import_recovers_builtin_outline_types_and_repeated_native_ids() {
    let input = r#"<FinalDraft DocumentType="Script" Version="6"><Content>
      <Paragraph Type="Sequence" id="995fd441-04bb-4c62-84b6-4baff5b0ec39"><Text>Prelude</Text></Paragraph>
      <Paragraph Type="Summary" id="995fd441-04bb-4c62-84b6-4baff5b0ec39"><Text>The station at dawn.</Text></Paragraph>
      <Paragraph Type="Note"><Text>Confirm the location.</Text></Paragraph>
    </Content></FinalDraft>"#;
    let imported = read_with_report(input).unwrap();
    assert_eq!(imported.issues.len(), 1);
    assert_eq!(imported.issues[0].code, "duplicate_fdx13_paragraph_ids");
    assert_eq!(
        imported
            .document
            .paragraphs
            .iter()
            .map(|p| p.kind)
            .collect::<Vec<_>>(),
        [Element::SceneHeading, Element::Synopsis, Element::Synopsis]
    );

    let output = write_with_report(&imported.document).unwrap();
    let root = xml::parse(&output.xml).unwrap();
    let ids: Vec<_> = root
        .child("Content")
        .unwrap()
        .elements()
        .map(|p| p.attr("id").unwrap())
        .collect();
    assert_eq!(ids[0], "995fd441-04bb-4c62-84b6-4baff5b0ec39");
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 3);
    assert!(ids.iter().all(|id| uuid::Uuid::parse_str(id).is_ok()));
    let reopened = read_with_report(&output.xml).unwrap();
    assert!(reopened.issues.is_empty());
    assert_eq!(reopened.document.paragraphs, imported.document.paragraphs);
}

#[test]
fn fdx12_compacts_inherited_runs_and_keeps_inline_overrides() {
    let input = r##"<FinalDraft DocumentType="Script" Version="6"><Content>
      <Paragraph Type="Action">
        <Text Font="Courier Final Draft">One</Text>
        <Text Font="Courier Final Draft"> two</Text>
        <Text Font="Courier Final Draft" Style=""> three</Text>
        <Text Font="Courier Final Draft" AdornmentStyle="-1"> four</Text>
        <Text Font="Georgia" Size="12" Color="#121234345656"> five</Text>
      </Paragraph></Content>
      <ElementSettings Type="Action"><FontSpec Font="Courier Prime" Size="12" Style="Bold"/></ElementSettings>
      <PageLayout BackgroundColor="#F8F8E0E0C0C0"/>
    </FinalDraft>"##;
    let document = read(input).unwrap();
    let output =
        write_native_with_report_for_version(&document, FdxTargetVersion::FinalDraft12).unwrap();
    let root = xml::parse(&output.xml).unwrap();
    let layout = root.child("PageLayout").unwrap();
    assert_eq!(layout.attr("BackgroundColor"), Some("#F8F8E0E0C0C0"));
    assert_eq!(layout.attr("ForegroundColor"), Some("#000000000000"));
    let runs: Vec<_> = root
        .child("Content")
        .unwrap()
        .child("Paragraph")
        .unwrap()
        .elements()
        .collect();
    assert_eq!(runs.len(), 4);
    assert_eq!(runs[0].text(), "One two");
    assert!(runs[0].attrs.is_empty());
    assert_eq!(runs[1].attr("Style"), Some(""));
    assert_eq!(runs[2].attr("AdornmentStyle"), Some("-1"));
    assert_eq!(runs[3].attr("Font"), Some("Georgia"));
    assert_eq!(runs[3].attr("Size"), Some("12"));
    assert_eq!(runs[3].attr("Color"), Some("#121234345656"));
    assert_eq!(read(&output.xml).unwrap().paragraphs, document.paragraphs);
}

#[test]
fn fdx12_title_visibility_keeps_running_layout_and_continuation_fonts_are_editable() {
    let input = r#"<FinalDraft DocumentType="Script" Version="5">
      <Content><Paragraph Type="Action"><Text>A light moves.</Text></Paragraph></Content>
      <TitlePage>
        <HeaderAndFooter HeaderVisible="Yes"><Header><Paragraph Alignment="Right"><Text Font="Georgia">Proof</Text></Paragraph></Header></HeaderAndFooter>
        <Content><Paragraph Alignment="Center"><Text Font="Georgia">Night Lights</Text></Paragraph></Content>
        <TextState Scaling="87" Selection="2,4"/>
      </TitlePage>
      <MoresAndContinueds><FontSpec Font="Georgia" Size="10" Style="Italic"/></MoresAndContinueds>
    </FinalDraft>"#;
    let mut document = read(input).unwrap();
    assert_eq!(document.more_continues.font_family, "Georgia");
    document.more_continues.font_family = "Courier Prime".into();
    document.include_title_page = false;
    let output = write_for_version(&document, FdxTargetVersion::FinalDraft12).unwrap();
    let root = xml::parse(&output).unwrap();
    let title = root.child("TitlePage").unwrap();
    assert!(title.child("HeaderAndFooter").is_some());
    assert_eq!(
        title.child("TextState").unwrap().attr("Scaling"),
        Some("87")
    );
    assert_eq!(
        title.child("TextState").unwrap().attr("Selection"),
        Some("0,0")
    );
    let font = root
        .child("MoresAndContinueds")
        .unwrap()
        .child("FontSpec")
        .unwrap();
    assert_eq!(font.attr("Font"), Some("Courier Prime"));
    assert_eq!(font.attr("Size"), Some("10"));
    assert_eq!(font.attr("Style"), Some("Italic"));

    let mut reopened = read(&output).unwrap();
    assert!(!reopened.include_title_page);
    reopened.include_title_page = true;
    let restored = write_for_version(&reopened, FdxTargetVersion::FinalDraft12).unwrap();
    let root = xml::parse(&restored).unwrap();
    let row = root
        .child("TitlePage")
        .unwrap()
        .child("Content")
        .unwrap()
        .child("Paragraph")
        .unwrap();
    assert_eq!(text(row), "Night Lights");
    assert_eq!(row.child("Text").unwrap().attr("Font"), Some("Georgia"));
}

#[test]
fn fills_missing_scene_fields_without_replacing_existing_navigator_values() {
    let input = r#"<FinalDraft><Content>
        <Paragraph Type="Scene Heading"><Text>INT. ROOM - DAY</Text></Paragraph>
        <Paragraph Type="Action"><Text>One beat.</Text></Paragraph>
        <Paragraph Type="General" StartsNewPage="Yes"/>
        <Paragraph Type="Action"><Text>Another beat.</Text></Paragraph>
        <Paragraph Type="Scene Heading">
          <SceneProperties Page="15A" Length="7/8"/>
          <Text>EXT. STREET - DAY</Text>
        </Paragraph></Content></FinalDraft>"#;
    let document = read(input).unwrap();
    let scenes = |output: &str| {
        xml::parse(output)
            .unwrap()
            .child("Content")
            .unwrap()
            .elements()
            .filter_map(|p| p.child("SceneProperties"))
            .map(|scene| {
                (
                    scene.attr("Page").unwrap().to_owned(),
                    scene.attr("Length").unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let saved = scenes(&write(&document).unwrap());
    assert_eq!(
        saved,
        [("1".into(), "1/8".into()), ("15A".into(), "7/8".into())]
    );
    let options = crate::DocumentExportOptions {
        recalculate_fdx_scenes: Some(true),
        ..Default::default()
    };
    let refreshed = crate::encode_format_with_options(
        crate::ExportFormat::FinalDraftNative,
        &document,
        &options,
    )
    .unwrap();
    assert_eq!(scenes(std::str::from_utf8(&refreshed).unwrap())[1].0, "2");
}

#[test]
fn fdx_ignored_words_and_spelling_adornments_follow_edits() {
    let input = r#"<FinalDraft><Content><Paragraph Type="Action">
            <Text AdornmentStyle="-1">Oddword</Text><Text> stays.</Text>
        </Paragraph></Content><SpellCheckIgnoreLists><IgnoredWords>
            <Word>Manman</Word><Word>MANMAN</Word>
        </IgnoredWords></SpellCheckIgnoreLists></FinalDraft>"#;
    let mut document = read(input).unwrap();
    assert_eq!(document.writer_preferences.ignored_words, ["Manman"]);
    document.edit_text(1, "Oddword moves.".into()).unwrap();
    assert!(write(&document).unwrap().contains("AdornmentStyle=\"-1\""));
    document.edit_text(1, "The cat moves.".into()).unwrap();
    document.writer_preferences.ignored_words = vec!["Café".into()];
    let native = write_native_with_report(&document).unwrap();
    assert!(!native.xml.contains("AdornmentStyle=\"-1\""));
    assert!(!native.xml.contains("Manman"));
    assert_eq!(
        read(&native.xml).unwrap().writer_preferences.ignored_words,
        ["Café"]
    );
    let standard = write(&document).unwrap();
    assert_eq!(
        read(&standard).unwrap().writer_preferences.ignored_words,
        ["Café"]
    );
    let externally_cleared = standard.replace("<Word>Café</Word>", "");
    assert!(
        read(&externally_cleared)
            .unwrap()
            .writer_preferences
            .ignored_words
            .is_empty()
    );
}

#[test]
fn imports_native_script_when_private_data_and_copied_ids_are_invalid() {
    let input = r#"<FinalDraft><Content>
        <Paragraph Type="Action" ScriptCraftId="9"><Text>First.</Text></Paragraph>
        <Paragraph Type="Action" ScriptCraftId="9"><Text>Second.</Text></Paragraph>
        <Paragraph Type="Action" ScriptCraftId="not-a-number"><Text>Third.</Text></Paragraph>
        </Content><ScriptCraftData Version="3" Encoding="gzip+base64">???</ScriptCraftData></FinalDraft>"#;
    let result = read_with_report(input).unwrap();
    assert_eq!(
        result
            .document
            .paragraphs
            .iter()
            .map(|p| p.id)
            .collect::<Vec<_>>(),
        [9, 10, 11]
    );
    assert_eq!(result.document.paragraphs[2].text, "Third.");
    assert!(
        result
            .issues
            .iter()
            .any(|issue| issue.code == "unreadable_scrupulous_metadata")
    );
    let reassigned = result
        .issues
        .iter()
        .find(|issue| issue.code == "invalid_fdx_paragraph_ids")
        .unwrap();
    assert_eq!(reassigned.count, 2);
    assert_eq!(reassigned.paragraph, Some(2));
    assert_eq!(
        read(&write(&result.document).unwrap()).unwrap().paragraphs,
        result.document.paragraphs
    );
}

#[test]
fn native_export_preserves_outline_levels_and_manual_page_breaks() {
    let mut document = Document::default();
    let mut section = Paragraph::new(1, Element::Section, "Act Two");
    section.definition = Some("Outline 2".into());
    document.paragraphs = vec![
        section,
        Paragraph::new(2, Element::Synopsis, "A change of plans."),
        Paragraph::new(3, Element::PageBreak, ""),
        Paragraph::new(4, Element::Action, "A new page."),
    ];
    document.next_id = 5;
    let output = write_native_with_report(&document).unwrap();
    let reopened = read(&output.xml).unwrap();
    assert_eq!(
        reopened
            .paragraphs
            .iter()
            .map(|p| p.kind)
            .collect::<Vec<_>>(),
        [
            Element::Section,
            Element::Synopsis,
            Element::PageBreak,
            Element::Action
        ]
    );
    assert_eq!(
        reopened.paragraphs[0].definition.as_deref(),
        Some("Outline 2")
    );
}

#[test]
fn native_export_normalizes_only_plain_automatic_continuations() {
    let content = r#"<Content>
        <Paragraph Type="Scene Heading"><Text>INT. ROOM - DAY</Text></Paragraph>
        <Paragraph Type="Character"><Text>MIRA (CONT'D)</Text></Paragraph>
        <Paragraph Type="Dialogue"><Text>First thought.</Text></Paragraph>
        <Paragraph Type="Action"><Text>She stops.</Text></Paragraph>
        <Paragraph Type="Character"><Text>MIRA </Text><Text Style="Italic">(CONT'D)</Text></Paragraph>
        <Paragraph Type="Dialogue"><Text>Second thought.</Text></Paragraph>
        <Paragraph Type="Action"><Text>She stops again.</Text></Paragraph>
        <Paragraph Type="Character"><Text>MIRA (CONT'D)</Text></Paragraph>
        <Paragraph Type="Dialogue"><Text>Third thought.</Text></Paragraph>
        </Content>"#;
    for (native_data, last_cue) in [
        ("", "MIRA"),
        (
            r#"<SpellCheckIgnoreLists><IgnoredRanges><Range Start="4" End="8"/></IgnoredRanges></SpellCheckIgnoreLists>"#,
            "MIRA (CONT'D)",
        ),
    ] {
        let input = format!("<FinalDraft>{content}{native_data}</FinalDraft>");
        let document = read(&input).unwrap();
        let output = write_native_with_report(&document).unwrap();
        let reopened = read(&output.xml).unwrap();
        assert_eq!(reopened.paragraphs[1].text, "MIRA (CONT'D)");
        assert_eq!(reopened.paragraphs[4].text, "MIRA (CONT'D)");
        assert_eq!(
            reopened.paragraphs[4].style_ranges,
            document.paragraphs[4].style_ranges
        );
        assert_eq!(reopened.paragraphs[7].text, last_cue);
        assert_eq!(document.paragraphs[7].text, "MIRA (CONT'D)");
    }
}

#[test]
fn regenerated_scene_pages_use_margins_from_the_imported_fdx() {
    let page_of_second_scene = |margin| {
        let action = "The train passes. ".repeat(94);
        let input = format!(
            r#"<FinalDraft><Content>
            <Paragraph Type="Scene Heading"><Text>INT. TRAIN - DAY</Text></Paragraph>
            <Paragraph Type="Action"><Text>{action}</Text></Paragraph>
            <Paragraph Type="Scene Heading"><Text>EXT. STATION - DAY</Text></Paragraph>
            </Content><PageLayout TopMargin="{margin}" BottomMargin="{margin}"/></FinalDraft>"#
        );
        let doc = read(&input).unwrap();
        let root = xml::parse(&write(&doc).unwrap()).unwrap();
        root.child("Content")
            .unwrap()
            .elements()
            .filter_map(|p| p.child("SceneProperties"))
            .nth(1)
            .unwrap()
            .attr("Page")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    assert_eq!(page_of_second_scene(72), 1);
    assert!(page_of_second_scene(260) > 1);
}

const NATIVE_INTERCHANGE: &str =
    include_str!("../../../../../../../ScrupulousSandbox/fixtures/final-draft-interchange.fdx");

fn native_only(output: &str) -> Document {
    fn strip(node: &mut Node) {
        node.attrs
            .retain(|(name, _)| !name.starts_with("Scrupulous-Studio"));
        node.children.retain(
            |child| !matches!(child, Child::Element(node) if node.name == "ScriptCraftData"),
        );
        for child in node.elements_mut() {
            strip(child);
        }
    }
    let mut root = xml::parse(output).unwrap();
    strip(&mut root);
    let mut output = String::new();
    root.serialize(&mut output);
    read(&output).unwrap()
}

#[test]
fn early_and_third_party_fdx_dialogue_tags_are_repaired_and_export_as_native_runs() {
    let source = r#"<FinalDraft DocumentType="Script" Version="1"><Content>
        <Paragraph Type="Action">The radio clicks & the lights flash.</Paragraph>
        <Dialogue>A &amp; B.</Dialogue>
        <Dialogue>Check in.</Paragraph>
        <Paragraph Type="Dialogue">All clear.</Dialogue>
    </Content></FinalDraft>"#;
    let imported = read_bytes(source.as_bytes()).unwrap();
    assert_eq!(
        imported
            .issues
            .iter()
            .find(|issue| issue.code == "malformed_xml_repaired")
            .unwrap()
            .count,
        4
    );
    let xml = write(&imported.document).unwrap();
    let parsed = xml::parse(&xml).unwrap();
    let content = parsed.child("Content").unwrap();
    let body = content
        .elements()
        .map(|p| (p.attr("Type"), p.child("Text").unwrap().text()))
        .collect::<Vec<_>>();
    assert_eq!(
        body,
        [
            (
                Some("Action"),
                "The radio clicks & the lights flash.".into()
            ),
            (Some("Dialogue"), "A & B.".into()),
            (Some("Dialogue"), "Check in.".into()),
            (Some("Dialogue"), "All clear.".into()),
        ]
    );
    assert!(xml.contains("clicks &amp; the lights"));
    assert!(read(&source.replace("Type=\"Dialogue\">All", "Type=\"Action\">All")).is_err());
}

#[test]
fn smart_type_lists_accept_legacy_multiline_and_duplicate_entries() {
    let source = r#"<FinalDraft DocumentType="Script" Version="6">
      <Content><Paragraph Type="Action"><Text>First pass.</Text></Paragraph></Content>
      <SmartType><Characters>
        <Character>LEAD
        TECH</Character><Character>Lead Tech</Character><Character/>
        <Character Visible="No">STATION MASTER</Character>
      </Characters></SmartType>
    </FinalDraft>"#;
    let imported = read_with_report(source).unwrap();
    assert_eq!(
        imported
            .issues
            .iter()
            .find(|issue| issue.code == "invalid_smart_type_items")
            .unwrap()
            .count,
        3
    );
    let expected = ["LEAD TECH", "STATION MASTER"];
    assert_eq!(
        imported
            .document
            .smart_types
            .list(SmartCategory::Characters),
        expected
    );
    let xml = write(&imported.document).unwrap();
    assert!(xml.contains("<Character Visible=\"No\">STATION MASTER</Character>"));
    let reopened = read_with_report(&xml).unwrap();
    assert!(
        !reopened
            .issues
            .iter()
            .any(|issue| issue.code == "invalid_smart_type_items")
    );
    assert_eq!(
        reopened
            .document
            .smart_types
            .list(SmartCategory::Characters),
        expected
    );
}

#[test]
fn editing_a_native_title_page_keeps_other_rows_and_run_formatting() {
    let source = r#"<FinalDraft DocumentType="Script"><Content/>
      <TitlePage><Content>
        <Paragraph Alignment="Center"><Text Style="Underline">The First Draft</Text></Paragraph>
        <Paragraph/>
        <Paragraph Alignment="Center"><Text>Written by</Text></Paragraph>
        <Paragraph Alignment="Center"><Text>May Hart</Text></Paragraph>
        <Paragraph Alignment="Full" LeftIndent="1.5"><Text Style="Italic">12 Blue Road</Text></Paragraph>
        <Paragraph Alignment="Full" LeftIndent="1.5"><Text>Northgate</Text></Paragraph>
        <Paragraph Alignment="Right"><Text>May 15, 2024</Text></Paragraph>
      </Content></TitlePage>
    </FinalDraft>"#;
    let mut d = read(source).unwrap();
    assert_eq!(d.title_page.title, "The First Draft");
    assert_eq!(d.title_page.author, "May Hart");
    assert_eq!(d.title_page.contact, "12 Blue Road\nNorthgate");
    assert_eq!(d.title_page.draft_date, "May 15, 2024");
    d.title_page.title = "The Signal".into();
    d.title_page.contact = "12 Blue Road\nSouthgate".into();
    let xml = write(&d).unwrap();
    let parsed = xml::parse(&xml).unwrap();
    let title = parsed.child("TitlePage").unwrap().child("Content").unwrap();
    let contact = title
        .elements()
        .filter(|row| row.attr("ScriptCraftField") == Some("contact"))
        .collect::<Vec<_>>();
    assert_eq!(contact.len(), 2);
    assert_eq!(
        contact[0].child("Text").unwrap().attr("Style"),
        Some("Italic")
    );
    assert_eq!(contact[1].attr("LeftIndent"), Some("1.5"));
    assert_eq!(text(contact[0]), "12 Blue Road");
    assert_eq!(text(contact[1]), "Southgate");
    assert_eq!(native_only(&xml).title_page, d.title_page);
}

#[test]
fn blank_native_headers_and_default_header_templates_round_trip() {
    let source = r#"<FinalDraft DocumentType="Script"><Content/>
      <HeaderAndFooter HeaderVisible="Yes" FooterVisible="Yes">
        <Header><Paragraph Alignment="Right"><Text> </Text></Paragraph></Header>
        <Footer><Paragraph Alignment="Left">Printed copy</Paragraph></Footer>
      </HeaderAndFooter>
    </FinalDraft>"#;
    let d = read(source).unwrap();
    assert!(d.header_footer.header.is_empty());
    assert_eq!(d.header_footer.footer, "Printed copy");
    assert_eq!(
        read(&write(&d).unwrap()).unwrap().header_footer,
        d.header_footer
    );

    let d = read(r#"<FinalDraft DocumentType="Script"><Content/></FinalDraft>"#).unwrap();
    assert_eq!(
        read(&write(&d).unwrap()).unwrap().header_footer,
        d.header_footer
    );
}

#[test]
fn changed_inline_styles_are_written_to_native_runs_without_losing_attributes() {
    let source = r##"<FinalDraft DocumentType="Script"><Content>
      <Paragraph Type="Action"><Text Style="AllCaps" Color="#ABAB00000000">Én clair.</Text></Paragraph>
    </Content></FinalDraft>"##;
    let mut d = read(source).unwrap();
    let p = &mut d.paragraphs[0];
    let bold = TextStyle {
        bold: true,
        ..Default::default()
    };
    p.style_ranges.push(TextStyleRange {
        start: 0,
        end: 2,
        style: bold,
    });
    p.style_override = true;
    let xml = write(&d).unwrap();
    let parsed = xml::parse(&xml).unwrap();
    let p = parsed.child("Content").unwrap().child("Paragraph").unwrap();
    let mut runs = p.elements();
    let first = runs.next().unwrap();
    let second = runs.next().unwrap();
    assert_eq!(first.text(), "Én");
    assert_eq!(first.attr("Style"), Some("Bold+AllCaps"));
    assert_eq!(second.text(), " clair.");
    assert_eq!(second.attr("Style"), Some("AllCaps"));
    assert_eq!(second.attr("Color"), first.attr("Color"));
    let reopened = native_only(&xml);
    let p = &reopened.paragraphs[0];
    assert_eq!(
        TextStyleRange::at(&p.style_ranges, 0).unwrap_or(p.style),
        bold
    );
    assert_eq!(
        TextStyleRange::at(&p.style_ranges, 2).unwrap_or(p.style),
        TextStyle::default()
    );
}

#[test]
fn invalid_note_offsets_do_not_attach_after_the_script_grows() {
    let source = r#"<FinalDraft DocumentType="Script">
      <Content><Paragraph Type="Action"><Text>Cut.</Text></Paragraph></Content>
      <ScriptNotes><ScriptNote Id="1" Range="8,8" WriterName="Reader">
        <Paragraph><Text>Check timing.</Text></Paragraph>
      </ScriptNote></ScriptNotes>
    </FinalDraft>"#;
    let mut doc = read(source).unwrap();
    assert!(doc.notes.is_empty());
    doc.paragraphs[0].text = "The radio keeps playing.".into();
    let xml = write(&doc).unwrap();
    assert!(native_only(&xml).notes.is_empty());
    let root = xml::parse(&xml).unwrap();
    let note = root
        .child("UnanchoredScriptNotes")
        .unwrap()
        .child("ScriptNote")
        .unwrap();
    assert_eq!(note.attr("WriterName"), Some("Reader"));
    assert_eq!(notes::script_note_text(note), "Check timing.");
}

#[test]
fn native_offsets_and_dual_metadata_survive_structural_edits() {
    let imported = read_with_report(NATIVE_INTERCHANGE).unwrap();
    assert!(
        imported
            .issues
            .iter()
            .any(|issue| issue.code == "invalid_fdx_script_note_anchor")
    );
    let mut d = imported.document;
    let action = d.paragraphs[5].id;
    assert_eq!(d.locked_pages[1].paragraph, action);
    assert_eq!(d.paragraphs[5].deletion_marks[0].offset, 2);
    assert_eq!(d.notes.len(), 1);
    assert_eq!(d.notes[0].paragraph, action);
    assert_eq!(d.notes[0].text, "Check the sound.\nKeep the prop.");

    let mut batch_edited = d.clone();
    preserve_text_edits(
        &mut batch_edited,
        &[TextEdit {
            paragraph: action,
            start: 0,
            end: 0,
            replacement: "🛰 ".into(),
        }],
    )
    .unwrap();
    batch_edited.paragraphs[5].text.insert_str(0, "🛰 ");
    let output = xml::parse(&write(&batch_edited).unwrap()).unwrap();
    let saved = output
        .child("ScriptNotes")
        .unwrap()
        .elements()
        .find(|note| note.attr("Id") == Some("8"))
        .unwrap();
    assert_eq!(saved.attr("Range"), Some("24,27"));

    let inserted = d.allocate_id().unwrap();
    d.paragraphs
        .insert(0, Paragraph::new(inserted, Element::Action, "Prelude 🎥"));
    let parenthetical = d.allocate_id().unwrap();
    d.paragraphs.insert(
        3,
        Paragraph::new(parenthetical, Element::Parenthetical, "(softly)"),
    );
    let output = write(&d).unwrap();
    let root = xml::parse(&output).unwrap();
    let wrapper = root
        .child("Content")
        .unwrap()
        .elements()
        .find(|p| p.child("DualDialogue").is_some())
        .unwrap();
    assert_eq!(wrapper.attr("SpaceBefore"), Some("13"));
    assert!(
        wrapper
            .child("DualDialogue")
            .unwrap()
            .child("SpellCheckIgnoreLists")
            .is_some()
    );
    let notes = root.child("ScriptNotes").unwrap();
    let note = notes
        .elements()
        .find(|note| note.attr("Id") == Some("8"))
        .unwrap();
    assert_eq!(note.attr("Range"), Some("32,35"));
    assert_eq!(note.attr("WriterName"), Some("Fixture writer"));
    let unmapped = root
        .child("UnanchoredScriptNotes")
        .unwrap()
        .child("ScriptNote")
        .unwrap();
    assert_eq!(unmapped.attr("Id"), Some("9"));
    assert_eq!(unmapped.attr("Range"), None);
    assert_eq!(unmapped.attr("ScriptCraftOriginalRange"), Some("999,999"));
    assert_eq!(
        root.child("LockedPages")
            .unwrap()
            .elements()
            .nth(1)
            .unwrap()
            .attr("Position"),
        Some("29")
    );

    let reopened = native_only(&output);
    let action = reopened
        .paragraphs
        .iter()
        .find(|p| p.text.contains("Éclair"))
        .unwrap();
    assert_eq!(reopened.notes[0].paragraph, action.id);
    assert_eq!(reopened.locked_pages[1].paragraph, action.id);
    assert_eq!(action.deletion_marks[0].offset, 2);
    assert_eq!(reopened.paragraphs.iter().filter(|p| p.dual).count(), 1);
}

#[test]
fn native_tags_preserve_aliases_and_export_unique_unicode_matches() {
    let source = NATIVE_INTERCHANGE
        .replace("<TagCategory Id=", "<TagCategory ID=")
        .replace("<TagDefinition Id=", "<TagDefinition ID=")
        .replace(" CatId=", " CatID=");
    let mut d = read(&source).unwrap();
    let action = d.paragraphs[5].id;
    assert_eq!(d.tags.len(), 1);
    assert_eq!(d.tags[0].item, "Brass key");
    for item in ["éclair", "Offscreen equipment"] {
        let id = d.allocate_id().unwrap();
        d.tags.push(scrupulous_studio_doc::Tag {
            id,
            paragraph: action,
            category: "Props".into(),
            item: item.into(),
        });
    }
    let output = write_with_report(&d).unwrap();
    assert_eq!(
        output
            .issues
            .iter()
            .find(|issue| issue.code == "fdx_tags_without_text_anchor")
            .unwrap()
            .count,
        1
    );
    let root = xml::parse(&output.xml).unwrap();
    let paragraph = root
        .child("Content")
        .unwrap()
        .elements()
        .find(|p| text(p).contains("Éclair"))
        .unwrap();
    let tagged: Vec<_> = paragraph
        .elements()
        .filter_map(|run| Some((run.attr("TagNumber")?, run.text())))
        .collect();
    assert_eq!(tagged[0], ("7", "key".into()));
    assert_eq!(tagged[1].1, "Éclair");
    let reopened = native_only(&output.xml);
    assert_eq!(
        reopened
            .tags
            .iter()
            .map(|tag| tag.item.as_str())
            .collect::<Vec<_>>(),
        ["Brass key", "éclair"]
    );
    assert_eq!(read(&output.xml).unwrap().tags.len(), 3);

    d.tags.retain(|tag| tag.item != "Brass key");
    assert!(
        native_only(&write(&d).unwrap())
            .tags
            .iter()
            .all(|tag| tag.item != "Brass key")
    );
}

#[test]
fn native_styles_and_scene_properties_survive_template_changes() {
    let mut d = read(NATIVE_INTERCHANGE).unwrap();
    let callout = d
        .element_definitions
        .iter_mut()
        .find(|def| def.name == "Callout")
        .unwrap();
    assert_eq!(callout.first_line_indent, 0.25);
    assert_eq!(callout.alignment, TitleAlignment::Justify);
    assert!(d.paragraphs[5].style.bold);
    assert!(!d.paragraphs[5].style_override);
    assert!(!d.paragraphs[6].style.bold);
    assert!(d.paragraphs[6].style_override);
    assert_eq!(d.paragraphs[0].synopsis, "Test the receiver.");
    assert_eq!(d.paragraphs[0].scene_number.as_deref(), Some("12A"));

    callout.first_line_indent = 0.4;
    d.paragraphs[5].format_override = None;
    d.paragraphs[0].synopsis.clear();
    d.paragraphs[0].scene_number = Some("14".into());
    let output = write(&d).unwrap();
    let root = xml::parse(&output).unwrap();
    let settings = root
        .elements()
        .find(|node| node.name == "ElementSettings" && node.attr("Type") == Some("Callout"))
        .unwrap();
    assert_eq!(
        settings.child("FontSpec").unwrap().attr("Style"),
        Some("Bold+SmallCaps")
    );
    let scene = root.child("Content").unwrap().child("Paragraph").unwrap();
    assert_eq!(scene.attr("Number"), Some("14"));
    assert_eq!(
        scene.child("SceneProperties").unwrap().attr("Title"),
        Some("A handoff")
    );
    let reopened = native_only(&output);
    assert_eq!(reopened.paragraphs[5].format_override, None);
    assert_eq!(reopened.paragraphs[0].synopsis, "");
    assert_eq!(
        reopened
            .element_definitions
            .iter()
            .find(|def| def.name == "Callout")
            .unwrap()
            .first_line_indent,
        0.4
    );
}

#[test]
fn title_styles_use_native_fdx_attributes_without_private_metadata() {
    let mut d = Document {
        include_title_page: true,
        ..Default::default()
    };
    d.title_page.author = "Writer".into();
    d.title_page.contact = "Address\nPhone".into();
    let mut format = d.title_page.format(TitleField::Author);
    format.style.bold = true;
    format.style.italic = true;
    format.strikethrough = true;
    format.alignment = TitleAlignment::Right;
    d.title_page.set_format(TitleField::Author, format.clone());
    let mut root = xml::parse(&write(&d).unwrap()).unwrap();
    root.children
        .retain(|c| !matches!(c, Child::Element(n) if n.name == "ScriptCraftData"));
    let mut native_only = String::new();
    root.serialize(&mut native_only);
    let reopened = read(&native_only).unwrap();
    assert_eq!(reopened.title_page.format(TitleField::Author), format);
    assert_eq!(reopened.title_page.contact, "Address\nPhone");
    assert_eq!(reopened.paragraphs.len(), 1);
    assert!(
        reopened
            .title_page
            .format(TitleField::Title)
            .style
            .underline
    );
}
#[test]
fn xml_runs_entities_and_title_do_not_enter_body() {
    let s = "<FinalDraft DocumentType=\"Script\"><Content><Paragraph Type=\"Dialogue\"><Text>A &amp; B</Text><Text Style=\"Bold\"> &lt;yes&gt; &#xE9;</Text></Paragraph></Content><TitlePage><Content><Paragraph Type=\"General\"><Text>Title</Text></Paragraph></Content></TitlePage></FinalDraft>";
    let d = read(s).unwrap();
    assert_eq!(d.paragraphs.len(), 1);
    assert_eq!(d.paragraphs[0].text, "A & B <yes> é");
    assert_eq!(d.title_page.title, "Title");
    let e = read(&write(&d).unwrap()).unwrap();
    assert_eq!(e.paragraphs[0].text, d.paragraphs[0].text);
}
#[test]
fn native_centered_paragraphs_scene_summaries_and_colors_round_trip() {
    let source = "<FinalDraft DocumentType=\"Script\"><Content><Paragraph Type=\"Action\" Alignment=\"Center\"><Text>Centered line</Text></Paragraph><Paragraph Type=\"Scene Heading\"><SceneProperties Color=\"#111122223333\"><Summary><Paragraph Type=\"General\"><Text>First beat</Text></Paragraph><Paragraph Type=\"General\"><Text>Second beat</Text></Paragraph></Summary></SceneProperties><Text>INT. STATION - NIGHT</Text></Paragraph></Content></FinalDraft>";
    let mut document = read(source).unwrap();
    assert_eq!(document.paragraphs[0].kind, Element::Centered);
    assert_eq!(document.paragraphs[0].format_override, None);
    assert_eq!(document.paragraphs[1].synopsis, "First beat\nSecond beat");
    assert_eq!(
        document.paragraphs[1].color,
        scrupulous_studio_doc::Color(17, 34, 51)
    );

    document.paragraphs[1].synopsis = "Revised beat\nFinal beat".into();
    document.paragraphs[1].color = scrupulous_studio_doc::Color(170, 187, 204);
    let output = write(&document).unwrap();
    let reopened = read(&output).unwrap();
    assert_eq!(reopened.paragraphs[0].kind, Element::Centered);
    assert_eq!(reopened.paragraphs[0].format_override, None);
    assert_eq!(reopened.paragraphs[1].synopsis, "Revised beat\nFinal beat");
    assert_eq!(
        reopened.paragraphs[1].color,
        scrupulous_studio_doc::Color(170, 187, 204)
    );
}
#[test]
fn missing_revision_sets_are_reported() {
    let source = "<FinalDraft DocumentType=\"Script\"><Content><Paragraph Type=\"Action\"><Text RevisionID=\"9\">Marked text</Text></Paragraph></Content><Revisions><Revision ID=\"1\" Name=\"Blue\"/></Revisions></FinalDraft>";
    let imported = read_with_report(source).unwrap();
    let warning = imported
        .issues
        .iter()
        .find(|issue| issue.code == "missing_revision_set")
        .unwrap();
    assert_eq!(warning.count, 1);
    assert_eq!(warning.paragraph, Some(1));
    assert!(warning.message.contains("ID '9'"));
}
#[test]
fn export_rejects_characters_forbidden_by_xml_10() {
    let mut document = Document::default();
    document.paragraphs[0].text = "Invalid\u{1} character".into();
    assert!(write(&document).is_err());
}
#[test]
fn supplied_script_round_trips_and_nested_metadata_stays_out_of_body() {
    let s = include_str!("../../../../../../assets/samples/turning-over-a-new-leaf.fdx");
    let mut d = read(s).unwrap();
    assert_eq!(d.paragraphs.len(), 68);
    assert_eq!(d.title_page.title, "TURNING OVER A NEW LEAF");
    assert_eq!(d.title_page.author, "Anthony Huben");
    assert_eq!(d.title_page.draft_date, "September 24, 2025");
    assert_eq!(d.title_page.source, "An Animated Dark Comedy");
    assert_eq!(d.scenes().len(), 2);
    assert!(!d.paragraphs.iter().any(|p| p.text.is_empty()));
    d.paragraphs[1].text.push_str(" A new breeze stirs.");
    let output = write(&d).unwrap();
    let reopened = read(&output).unwrap();
    assert_eq!(d.paragraphs, reopened.paragraphs);
    let root = xml::parse(&output).unwrap();
    for name in [
        "Watermarking",
        "HeaderAndFooter",
        "Actors",
        "DisplayBoards",
        "TagData",
        "Revisions",
    ] {
        assert!(root.child(name).is_some(), "{name}");
    }
    let first = root.child("Content").unwrap().child("Paragraph").unwrap();
    assert!(
        first
            .child("SceneProperties")
            .unwrap()
            .child("SceneArcBeats")
            .is_some()
    );
    assert_eq!(root.attr("Version"), Some("5"));
    assert!(output.contains("Font=\"Courier Prime\""));
    assert!(!output.contains("Courier Final"));
}
#[test]
fn mixed_runs_survive_text_edits_and_extra_document_data_survives_save() {
    let mut d = read("<FinalDraft DocumentType=\"Script\"><Content><Paragraph Type=\"Action\" Custom=\"keep\"><Text Color=\"red\">one </Text><Text Style=\"Italic\" RevisionID=\"7\">two</Text></Paragraph></Content><VendorData><Payload>untouched</Payload></VendorData></FinalDraft>").unwrap();
    d.paragraphs[0].text = "one bigger two".into();
    let id = d.allocate_id().unwrap();
    d.notes.push(scrupulous_studio_doc::Note {
        id,
        paragraph: d.paragraphs[0].id,
        text: "Keep this note".into(),
        resolved: false,
    });
    let output = write(&d).unwrap();
    let root = xml::parse(&output).unwrap();
    let p = root.child("Content").unwrap().child("Paragraph").unwrap();
    assert_eq!(p.attr("Custom"), Some("keep"));
    let runs: Vec<_> = p.elements().filter(|n| n.name == "Text").collect();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text(), "one ");
    assert_eq!(runs[1].text(), "bigger two");
    assert_eq!(runs[1].attr("Style"), Some("Italic"));
    assert_eq!(runs[1].attr("RevisionID"), Some("7"));
    let reopened = read(&output).unwrap();
    assert_eq!(reopened.notes, d.notes);
    assert_eq!(reopened.paragraphs, d.paragraphs);
    assert_eq!(
        root.child("VendorData")
            .unwrap()
            .child("Payload")
            .unwrap()
            .text(),
        "untouched"
    );
}
#[test]
fn hostile_xml_is_rejected() {
    for s in [
        "<FinalDraft>",
        "<evil/>",
        "<!DOCTYPE x SYSTEM 'file:///etc/passwd'><FinalDraft/>",
        "<FinalDraft><Content></FinalDraft>",
        "<FinalDraft><Content><Paragraph><Text>&unknown;</Text></Paragraph></Content></FinalDraft>",
        "<FinalDraft><Content/></FinalDraft><FinalDraft><Content/></FinalDraft>",
    ] {
        assert!(read(s).is_err(), "{s}");
    }
}
#[test]
fn recoverable_unclosed_text_and_paragraph_tags_are_reported() {
    let source = r#"<FinalDraft DocumentType="Script"><Content>
        <Paragraph Type="Action"><Text>The signal stops mid-word.
        </Content></FinalDraft>"#;
    let imported = read_with_report(source).unwrap();
    assert!(
        imported.document.paragraphs[0]
            .text
            .starts_with("The signal stops mid-word.")
    );
    let warning = imported
        .issues
        .iter()
        .find(|issue| issue.code == "malformed_xml_repaired")
        .unwrap();
    assert_eq!(warning.count, 2);
    assert!(warning.message.contains("unclosed element"));

    let output = write(&imported.document).unwrap();
    let reopened = read(&output).unwrap();
    assert_eq!(
        reopened.paragraphs[0].text,
        imported.document.paragraphs[0].text
    );
}

#[test]
fn fdx_default_template_has_all_final_draft_sections() {
    let mut d = Document::default();
    d.include_title_page = true;
    let id1 = d.allocate_id().unwrap();
    let id2 = d.allocate_id().unwrap();
    let id3 = d.allocate_id().unwrap();
    let id4 = d.allocate_id().unwrap();
    d.paragraphs = vec![
        Paragraph::new(id1, Element::SceneHeading, "INT. PENTHOUSE - NIGHT"),
        Paragraph::new(
            id2,
            Element::Action,
            "Rain strikes the floor-to-ceiling glass.",
        ),
        Paragraph::new(id3, Element::Character, "BRUCE"),
        Paragraph::new(id4, Element::Dialogue, "It has begun."),
    ];

    let xml_str = write(&d).unwrap();
    let root = xml::parse(&xml_str).unwrap();

    assert_eq!(root.name, "FinalDraft");
    assert_eq!(root.attr("DocumentType"), Some("Script"));
    assert_eq!(root.attr("Version"), Some("5"));

    let expected_sections = [
        "Content",
        "Watermarking",
        "HeaderAndFooter",
        "SpellCheckIgnoreLists",
        "PageLayout",
        "WindowState",
        "TextState",
        "ElementSettings",
        "TitlePage",
        "SmartType",
        "MoresAndContinueds",
        "LockedPages",
        "Revisions",
        "SplitState",
        "Macros",
        "Actors",
        "Cast",
        "SceneNumberOptions",
        "CastList",
        "CharacterHighlighting",
        "SceneNavigatorPreferences",
        "TagsNavigatorPreferences",
        "AltCollection",
        "TargetScriptLength",
        "ListItems",
        "DisplayBoards",
        "Writers",
        "WriterMarkup",
        "TagData",
        "Characters",
        "ScriptNotes",
        "Images",
        "Outlines",
    ];

    for sec in expected_sections {
        assert!(
            root.child(sec).is_some(),
            "Missing Final Draft 12/13 section: {sec}"
        );
    }

    let elem_types: Vec<_> = root
        .elements()
        .filter(|e| e.name == "ElementSettings")
        .filter_map(|e| e.attr("Type"))
        .collect();
    assert!(
        elem_types.len() >= 16,
        "Expected at least 16 ElementSettings definitions, found {}",
        elem_types.len()
    );
    assert!(elem_types.contains(&"Scene Heading"));
    assert!(elem_types.contains(&"Action"));
    assert!(elem_types.contains(&"Character"));
    assert!(elem_types.contains(&"Dialogue"));
    assert!(elem_types.contains(&"Parenthetical"));
    assert!(elem_types.contains(&"Transition"));
    assert!(elem_types.contains(&"Shot"));

    let smart_type = root.child("SmartType").unwrap();
    let smart_characters = smart_type
        .child("Characters")
        .expect("Characters smart type list missing");
    let char_names: Vec<_> = smart_characters
        .elements()
        .filter(|e| e.name == "Character")
        .map(|e| e.text())
        .collect();
    assert!(char_names.contains(&"BRUCE".to_string()));

    let highlighting_sec = root.child("CharacterHighlighting").unwrap();
    assert!(
        highlighting_sec
            .elements()
            .any(|c| c.attr("Name") == Some("BRUCE"))
    );
    assert!(root.child("Characters").is_some());
}

#[test]
fn fdx_header_footer_round_trip_with_dynamic_labels() {
    let mut d = Document::default();
    let id = d.allocate_id().unwrap();
    d.paragraphs = vec![Paragraph::new(id, Element::Action, "Test paragraph.")];
    d.header_footer.header = "White Production Draft\t{{Collated Revisions}}\t{{Page}}.".into();
    d.header_footer.footer = "CONFIDENTIAL\t\t{{Date}}".into();
    d.header_footer.show_header = true;
    d.header_footer.header_first_page = false;
    d.header_footer.show_footer = true;
    d.header_footer.footer_first_page = true;
    d.header_footer.starting_page = 3;

    let xml_str = write(&d).unwrap();
    assert!(xml_str.contains("Type=\"Page #\""));
    assert!(xml_str.contains("Type=\"Collated Revisions\""));
    assert!(xml_str.contains("Type=\"Last Revised\""));

    let reopened = read(&xml_str).unwrap();
    assert_eq!(reopened.header_footer.show_header, true);
    assert_eq!(reopened.header_footer.header_first_page, false);
    assert_eq!(reopened.header_footer.show_footer, true);
    assert_eq!(reopened.header_footer.footer_first_page, true);
    assert_eq!(reopened.header_footer.starting_page, 3);
    assert!(reopened.header_footer.header.contains("{{Page}}"));
    assert!(
        reopened
            .header_footer
            .header
            .contains("{{Collated Revisions}}")
    );
    assert!(reopened.header_footer.footer.contains("{{Date}}"));
}

#[test]
fn imported_revision_settings_preserve_native_header_visibility() {
    let source = "<FinalDraft DocumentType=\"Script\"><Content><Paragraph Type=\"Action\"><Text>Unrevised text.</Text></Paragraph></Content><HeaderAndFooter HeaderVisible=\"No\" HeaderFirstPage=\"No\"><Header><Paragraph><Text>Header text</Text></Paragraph></Header></HeaderAndFooter><Revisions ActiveSet=\"1\" RevisionMode=\"No\" RevisionsShown=\"Active\"><Revision ID=\"1\" Name=\"Red\"/></Revisions></FinalDraft>";
    let document = read(source).unwrap();
    assert_eq!(document.revisions.len(), 1);
    assert!(!document.revision_settings.enabled);
    assert!(document.paragraphs.iter().all(|paragraph| {
        paragraph.revision.is_none()
            && paragraph.revision_ranges.is_empty()
            && paragraph.deletion_marks.is_empty()
    }));

    let output = write(&document).unwrap();
    let root = xml::parse(&output).unwrap();
    let header = root.child("HeaderAndFooter").unwrap();
    assert_eq!(header.attr("HeaderVisible"), Some("No"));
    assert_eq!(header.attr("HeaderFirstPage"), Some("No"));

    let active = read(&source.replace("RevisionMode=\"No\"", "RevisionMode=\"Yes\"")).unwrap();
    assert!(active.revision_settings.enabled);
    let reopened = read(&write(&active).unwrap()).unwrap();
    assert_eq!(reopened.header_footer, active.header_footer);
}

#[test]
fn enabled_revision_mode_adds_revision_header() {
    let mut document = Document::default();
    let paragraph_id = document.allocate_id().unwrap();
    document.paragraphs = vec![Paragraph::new(
        paragraph_id,
        Element::Action,
        "Revised text.",
    )];
    document.standard_revision_sets().unwrap();
    document.revision_settings.enabled = true;
    document.header_footer.show_header = false;
    document.header_footer.header_first_page = false;

    let root = xml::parse(&write(&document).unwrap()).unwrap();
    let header = root.child("HeaderAndFooter").unwrap();
    assert_eq!(header.attr("HeaderVisible"), Some("Yes"));
    assert_eq!(header.attr("HeaderFirstPage"), Some("Yes"));
}

#[test]
fn fdx_mores_and_continueds_round_trip() {
    let mut d = Document::default();
    let id = d.allocate_id().unwrap();
    d.paragraphs = vec![Paragraph::new(id, Element::Action, "Action text.")];
    d.more_continues.automatic_character_continued = false;
    d.more_continues.dialogue_more = true;
    d.more_continues.dialogue_more_text = "(MORE)".into();
    d.more_continues.dialogue_continued = true;
    d.more_continues.dialogue_continued_text = "(CONT'D)".into();
    d.more_continues.scene_bottom = true;
    d.more_continues.scene_bottom_text = "(CONTINUED)".into();
    d.more_continues.scene_top = true;
    d.more_continues.scene_top_text = "CONTINUED:".into();
    d.more_continues.scene_number = true;

    let xml_str = write(&d).unwrap();
    let reopened = read(&xml_str).unwrap();

    assert_eq!(reopened.more_continues.automatic_character_continued, false);
    assert_eq!(reopened.more_continues.dialogue_more, true);
    assert_eq!(reopened.more_continues.dialogue_more_text, "(MORE)");
    assert_eq!(reopened.more_continues.dialogue_continued, true);
    assert_eq!(reopened.more_continues.dialogue_continued_text, "(CONT'D)");
    assert_eq!(reopened.more_continues.scene_bottom, true);
    assert_eq!(reopened.more_continues.scene_bottom_text, "(CONTINUED)");
    assert_eq!(reopened.more_continues.scene_top, true);
    assert_eq!(reopened.more_continues.scene_top_text, "CONTINUED:");
    assert_eq!(reopened.more_continues.scene_number, true);
}

#[test]
fn fdx_script_notes_round_trip() {
    let mut d = Document::default();
    let p_id = d.allocate_id().unwrap();
    d.paragraphs = vec![Paragraph::new(p_id, Element::Action, "A quiet street.")];
    let n_id = d.allocate_id().unwrap();
    d.notes.push(scrupulous_studio_doc::Note {
        id: n_id,
        paragraph: p_id,
        text: "Director note: add more fog here.".into(),
        resolved: false,
    });

    let xml_str = write(&d).unwrap();
    let root = xml::parse(&xml_str).unwrap();
    let note_elem = root
        .child("ScriptNotes")
        .unwrap()
        .elements()
        .find(|c| c.name == "ScriptNote")
        .expect("ScriptNote element missing");
    let note_text = note_elem
        .child("Paragraph")
        .unwrap()
        .child("Text")
        .unwrap()
        .text();
    assert!(note_text.contains("Director note: add more fog here."));

    let reopened = read(&xml_str).unwrap();
    assert_eq!(reopened.notes.len(), 1);
    assert_eq!(reopened.notes[0].paragraph, p_id);
    assert_eq!(reopened.notes[0].text, "Director note: add more fog here.");
}

#[test]
fn fdx_scene_properties_synopsis_round_trip() {
    let mut d = Document::default();
    let p_id = d.allocate_id().unwrap();
    let mut p = Paragraph::new(p_id, Element::SceneHeading, "INT. LAB - DAY");
    p.synopsis = "The scientist invents the portal device.".into();
    d.paragraphs = vec![p];

    let xml_str = write(&d).unwrap();
    assert!(xml_str.contains("Title=\"The scientist invents the portal device.\""));

    let reopened = read(&xml_str).unwrap();
    assert_eq!(
        reopened.paragraphs[0].synopsis,
        "The scientist invents the portal device."
    );
}

#[test]
fn fdx_dual_dialogue_uses_native_paragraph_wrapper() {
    let mut d = Document::default();
    let id1 = d.allocate_id().unwrap();
    let id2 = d.allocate_id().unwrap();
    let id3 = d.allocate_id().unwrap();
    let id4 = d.allocate_id().unwrap();

    let p1 = Paragraph::new(id1, Element::Character, "ROMEO");
    let p2 = Paragraph::new(id2, Element::Dialogue, "I love thee!");
    let mut p3 = Paragraph::new(id3, Element::Character, "JULIET");
    p3.dual = true;
    let p4 = Paragraph::new(id4, Element::Dialogue, "And I love thee!");

    d.paragraphs = vec![p1, p2, p3, p4];

    let xml_str = write(&d).unwrap();
    let root = xml::parse(&xml_str).unwrap();
    let content = root.child("Content").unwrap();

    let wrapper = content.child("Paragraph").unwrap();
    assert_eq!(wrapper.attr("Type"), Some("General"));
    let dual_node = wrapper.child("DualDialogue").unwrap();
    let paras: Vec<_> = dual_node
        .elements()
        .filter(|c| c.name == "Paragraph")
        .collect();
    assert_eq!(paras.len(), 4);

    let reopened = read(&xml_str).unwrap();
    assert_eq!(reopened.paragraphs.len(), 4);
    assert!(!reopened.paragraphs[0].dual);
    assert!(!reopened.paragraphs[1].dual);
    assert!(reopened.paragraphs[2].dual);
    assert!(!reopened.paragraphs[3].dual);
}

