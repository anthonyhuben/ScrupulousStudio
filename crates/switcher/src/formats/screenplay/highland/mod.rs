//! Highland screenplay interchange using ZIP-compressed TextBundles.
pub mod diagnostics;
mod metadata;
mod screenplay;

use crate::{DocumentExportOptions, Error, Result, decode_text, fountain, zip};
use base64::{Engine, engine::general_purpose::STANDARD};
use scrupulous_studio_doc::{Document, MAX_FILE_BYTES};
use serde_json::Value;
use std::collections::HashSet;

pub(crate) use metadata::{apply_directive, write_directives};

const BUNDLE_ROOT: &str = "Screenplay.textbundle";
const INFO: &str = "info.json";
const CHARACTERS: &str = "characters.json";
const NAVIGATOR_FILTERS: &[u8] = br#"{"sceneHeaders":true,"images":true,"links":true,"referenceLinks":true,"markers":false,"synopses":true,"sectionHeaders":true,"notes":true,"includedFiles":true}"#;
const EMPTY_SPRINTS: &[u8] = b"[]";
const MAX_METADATA_BYTES: usize = 512 * 1024;
const MAX_BUNDLE_CONTENTS: usize = 4 * MAX_FILE_BYTES;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextKind {
    Fountain,
    Markdown,
    Plain,
}

impl TextKind {
    fn from_filename(name: &str) -> Option<Self> {
        let (_, extension) = name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "fountain" => Some(Self::Fountain),
            "md" | "markdown" => Some(Self::Markdown),
            "txt" => Some(Self::Plain),
            _ => None,
        }
    }

    fn identifier(self) -> &'static str {
        match self {
            Self::Fountain => "com.quoteunquoteapps.fountain",
            Self::Markdown => "net.daringfireball.markdown",
            Self::Plain => "public.plain.text",
        }
    }

    fn matches_identifier(self, identifier: &str) -> bool {
        identifier == self.identifier()
            || self == Self::Plain && identifier == "public.plain-text"
            || self == Self::Markdown && identifier == "public.markdown"
    }
}

fn is_zip(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some(b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08")
    )
}

fn safe_path(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| {
            !part.is_empty() && !part.starts_with('.') && !part.eq_ignore_ascii_case("__MACOSX")
        })
}

fn split_path(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn named_path<'a>(paths: &'a [String], root: &str, name: &str) -> Option<&'a str> {
    paths.iter().find_map(|path| {
        let (parent, leaf) = split_path(path);
        (parent == root && leaf.eq_ignore_ascii_case(name)).then_some(path.as_str())
    })
}

fn is_textbundle_root(root: &str) -> bool {
    split_path(root)
        .1
        .to_ascii_lowercase()
        .ends_with(".textbundle")
}

fn metadata_roots(paths: &[String]) -> HashSet<&str> {
    paths
        .iter()
        .filter_map(|path| {
            let (root, leaf) = split_path(path);
            (leaf.eq_ignore_ascii_case(INFO) && safe_path(path)).then_some(root)
        })
        .collect()
}

fn main_candidates(paths: &[String]) -> impl Iterator<Item = (&str, &str, TextKind)> {
    paths.iter().filter_map(|path| {
        if !safe_path(path) {
            return None;
        }
        let (root, leaf) = split_path(path);
        if root.split('/').any(|part| {
            ["assets", "bin", "shelf", "revisions", "attachments"]
                .iter()
                .any(|reserved| part.eq_ignore_ascii_case(reserved))
        }) {
            return None;
        }
        let kind = TextKind::from_filename(leaf)?;
        Some((root, leaf, kind))
    })
}

fn canonical(leaf: &str) -> bool {
    leaf.split_once('.')
        .is_some_and(|(stem, _)| stem.eq_ignore_ascii_case("text"))
}

/// Recognizes a TextBundle before generic ZIP sniffing sees any attached files.
pub(crate) fn is_bundle(paths: &[String]) -> bool {
    let metadata_roots = metadata_roots(paths);
    main_candidates(paths).any(|(root, leaf, kind)| {
        canonical(leaf)
            && (is_textbundle_root(root)
                || metadata_roots.contains(root)
                || kind == TextKind::Fountain && root.is_empty())
    })
}

fn read_part(bytes: &[u8], path: &str, limit: usize) -> Result<Vec<u8>> {
    let mut entries = zip::unpack_selected(bytes, limit, limit, |name| name == path)?;
    if entries.len() != 1 {
        return Err(Error::Invalid(format!(
            "Missing or ambiguous Highland entry {path}"
        )));
    }
    Ok(entries.swap_remove(0).data)
}

struct Bundle {
    root: String,
    text_name: String,
    text: Vec<u8>,
    kind: TextKind,
    info: Option<Value>,
    characters: Option<Value>,
    paths: Vec<String>,
}

impl Bundle {
    fn read(bytes: &[u8]) -> Result<Self> {
        let paths = zip::list_entry_paths(bytes)?;
        let metadata_roots = metadata_roots(&paths);
        let candidate = main_candidates(&paths).min_by_key(|&(root, leaf, kind)| {
            let priority = if canonical(leaf) {
                if is_textbundle_root(root) {
                    0
                } else if metadata_roots.contains(root) {
                    1
                } else {
                    2
                }
            } else if kind == TextKind::Fountain {
                3
            } else {
                4
            };
            let depth = root.bytes().filter(|&b| b == b'/').count() + usize::from(!root.is_empty());
            (priority, depth, root)
        });
        let Some((root, _, _)) = candidate else {
            return Err(Error::Invalid(
                "No screenplay source found in the Highland archive".into(),
            ));
        };
        let json_part = |name| {
            let path = named_path(&paths, root, name)?;
            let data = read_part(bytes, path, MAX_METADATA_BYTES).ok()?;
            serde_json::from_slice::<Value>(&data).ok()
        };
        let info = json_part(INFO).filter(Value::is_object);
        let declared_type = info.as_ref().and_then(|info| info.get("type")?.as_str());
        let (name, kind) = main_candidates(&paths)
            .filter(|&(parent, _, _)| parent == root)
            .min_by_key(|&(_, leaf, kind)| {
                let priority = match kind {
                    TextKind::Fountain => 0,
                    TextKind::Markdown => 1,
                    TextKind::Plain => 2,
                };
                let declared =
                    declared_type.is_some_and(|declared| kind.matches_identifier(declared));
                (
                    !canonical(leaf),
                    !declared,
                    priority,
                    leaf.to_ascii_lowercase(),
                    leaf,
                )
            })
            .map(|(_, leaf, kind)| (leaf, kind))
            .ok_or_else(|| {
                Error::Invalid("No screenplay source found in the Highland bundle".into())
            })?;
        let text_path = if root.is_empty() {
            name.into()
        } else {
            format!("{root}/{name}")
        };
        let text = read_part(bytes, &text_path, MAX_FILE_BYTES)?;
        let characters = json_part(CHARACTERS).filter(Value::is_array);
        Ok(Self {
            root: root.into(),
            text_name: name.into(),
            text,
            kind,
            info,
            characters,
            paths,
        })
    }

    fn relative<'a>(&self, path: &'a str) -> Option<&'a str> {
        if !safe_path(path) {
            return None;
        }
        if self.root.is_empty() {
            Some(path)
        } else {
            path.strip_prefix(&self.root)?.strip_prefix('/')
        }
    }

    fn is_canonical(&self) -> bool {
        canonical(&self.text_name)
    }

    fn screenplay(&self, source: &str) -> Result<screenplay::Screenplay> {
        let mut parsed = screenplay::Screenplay::read(source, self.kind)?;
        metadata::apply(
            &mut parsed.document,
            self.info.as_ref(),
            self.characters.as_ref(),
        );
        parsed.recover_cursor(source, metadata::native_cursor(self.info.as_ref()));
        // Retain the document's existing punctuation unless smart apostrophes are enabled.
        parsed.document.writer_preferences.smart_quotes = false;
        parsed.document.validate()?;
        Ok(parsed)
    }

    fn document(&self) -> Result<Document> {
        Ok(self.screenplay(&decode_text(&self.text))?.document)
    }
}

pub fn read(bytes: &[u8]) -> Result<Document> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("Highland input exceeds 16 MiB".into()));
    }
    // Highland accepts standalone Fountain text as well as a TextBundle ZIP; only the bundle
    // path can carry sidecars, character metadata, and retained package assets.
    if !is_zip(bytes) {
        let mut doc = fountain::read_highland(&decode_text(bytes))?;
        doc.writer_preferences.smart_quotes = false;
        return Ok(doc);
    }
    let bundle = Bundle::read(bytes)?;
    let mut doc = bundle.document()?;
    // The editable script can still import when the original bundle cannot fit in native
    // storage. Measure the base64 representation because that is what the model stores.
    if bundle.is_canonical() && can_retain(&doc, bytes) {
        doc.highland_source = Some(STANDARD.encode(bytes).into());
    }
    Ok(doc)
}

fn can_retain(doc: &Document, bytes: &[u8]) -> bool {
    let available = MAX_FILE_BYTES.saturating_sub(doc.estimated_bytes());
    base64::encoded_len(bytes.len(), true).is_some_and(|encoded| encoded <= available)
}

/// Writes a Highland TextBundle. The live script always comes from the document;
/// the original source may be reused when its editable projection still matches.
pub fn write(doc: &Document) -> Result<Vec<u8>> {
    write_with_options(doc, &DocumentExportOptions::default())
}

pub(crate) fn write_with_options(
    doc: &Document,
    options: &DocumentExportOptions,
) -> Result<Vec<u8>> {
    doc.validate()?;
    let preserve_emphasis = options.preserve_inline_formatting != Some(false);
    let reuse_original_text = preserve_emphasis
        && options.include_notes != Some(false)
        && options.include_resolved_notes != Some(false)
        && options.include_omitted_scenes != Some(false);
    let original = doc
        .highland_source
        .as_deref()
        .and_then(|source| STANDARD.decode(source).ok())
        .and_then(|archive| Bundle::read(&archive).ok().map(|bundle| (archive, bundle)));
    let projection = fountain::write_highland(doc, "", preserve_emphasis);
    let Some((archive, bundle)) = original else {
        return pack(
            BUNDLE_ROOT,
            "text.fountain",
            projection.as_bytes(),
            &metadata::write_info(doc, None, None, false),
            &metadata::write_characters(doc, None),
            &[],
        );
    };
    let original_text = decode_text(&bundle.text);
    let baseline = bundle.screenplay(&original_text)?;
    let unchanged =
        reuse_original_text && projection == fountain::write_highland(&baseline.document, "", true);
    let patched = if !unchanged
        && reuse_original_text
        && std::str::from_utf8(&bundle.text).is_ok()
        && screenplay::syntax(&original_text, bundle.kind)
            == screenplay::SourceSyntax::ScreenplayMarkdown
    {
        baseline.patch_text(&original_text, doc).and_then(|text| {
            let script = bundle.screenplay(&text).ok()?;
            // A text edit can become markup or change the surrounding screenplay grammar.
            // Keep the splice only if reparsing gives the intended editable screenplay.
            (screenplay::syntax(&text, bundle.kind) == screenplay::SourceSyntax::ScreenplayMarkdown
                && script
                    .document
                    .paragraphs
                    .iter()
                    .map(|p| p.kind)
                    .eq(doc.paragraphs.iter().map(|p| p.kind))
                && projection == fountain::write_highland(&script.document, "", true))
            .then_some((text, script))
        })
    } else {
        None
    };

    let mut info = metadata::write_info(
        doc,
        Some(&baseline.document),
        bundle.info.as_ref(),
        unchanged,
    );
    if unchanged || patched.is_some() {
        let identifier = bundle
            .info
            .as_ref()
            .and_then(|info| info.get("type")?.as_str())
            .filter(|identifier| bundle.kind.matches_identifier(identifier))
            .unwrap_or_else(|| bundle.kind.identifier());
        info["type"] = Value::String(identifier.into());
    }
    if !doc.writer_preferences.save_cursor_position {
        metadata::set_native_cursor(&mut info, None);
    } else if !unchanged || doc.saved_cursor_position != baseline.document.saved_cursor_position {
        let position = if unchanged {
            baseline.source_cursor(doc, &original_text)
        } else {
            patched
                .as_ref()
                .and_then(|(text, script)| script.source_cursor(doc, text))
        };
        metadata::set_native_cursor(&mut info, position);
    }

    let characters = if doc.character_genders == baseline.document.character_genders
        && (unchanged || same_character_text(doc, &baseline.document))
    {
        bundle
            .characters
            .clone()
            .unwrap_or_else(|| metadata::write_characters(doc, None))
    } else {
        metadata::write_characters(doc, bundle.characters.as_ref())
    };
    let root = if patched.is_some() && !bundle.root.is_empty() {
        bundle.root.as_str()
    } else {
        BUNDLE_ROOT
    };
    let keep = |path: &str| {
        bundle.relative(path).is_some_and(|relative| {
            !relative.eq_ignore_ascii_case(INFO)
                && !relative.eq_ignore_ascii_case(CHARACTERS)
                && relative != bundle.text_name
                && !(split_path(relative).0.is_empty()
                    && canonical(relative)
                    && TextKind::from_filename(relative).is_some())
                && (unchanged || independent_part(relative))
        })
    };
    let retained: Vec<_> =
        zip::unpack_selected(&archive, MAX_BUNDLE_CONTENTS, MAX_FILE_BYTES, keep)?
            .into_iter()
            .filter_map(|entry| {
                let relative = bundle.relative(&entry.path)?;
                Some((format!("{root}/{relative}"), entry.data))
            })
            .collect();
    let all_parts_checked = retained.len() + 3 == bundle.paths.len()
        && bundle
            .paths
            .iter()
            .map(|path| path.to_lowercase())
            .collect::<HashSet<_>>()
            .len()
            == bundle.paths.len();
    if unchanged
        && all_parts_checked
        && bundle.info.as_ref() == Some(&info)
        && bundle.characters.as_ref() == Some(&characters)
        && zip::has_plain_file_headers(&archive)
    {
        return Ok(archive);
    }
    if unchanged {
        return pack(
            root,
            &bundle.text_name.to_ascii_lowercase(),
            &bundle.text,
            &info,
            &characters,
            &retained,
        );
    }
    if let Some((mut text, _)) = patched {
        if bundle.text.starts_with(b"\xef\xbb\xbf") {
            text.insert(0, '\u{feff}');
        }
        return pack(
            root,
            &bundle.text_name,
            text.as_bytes(),
            &info,
            &characters,
            &retained,
        );
    }
    let text = if doc.include_title_page && bundle.kind != TextKind::Markdown {
        fountain::write_highland(
            doc,
            &fountain::unmapped_title_page_lines(&original_text),
            preserve_emphasis,
        )
    } else {
        projection
    };
    pack(
        root,
        "text.fountain",
        text.as_bytes(),
        &info,
        &characters,
        &retained,
    )
}

fn same_character_text(draft: &Document, source: &Document) -> bool {
    fn speeches(doc: &Document) -> impl Iterator<Item = (scrupulous_studio_doc::Element, &str)> {
        use scrupulous_studio_doc::Element;
        doc.paragraphs.iter().filter_map(|p| {
            matches!(
                p.kind,
                Element::Character | Element::Dialogue | Element::Parenthetical | Element::Lyrics
            )
            .then_some((p.kind, p.text.as_str()))
        })
    }
    speeches(draft).eq(speeches(source))
}

fn independent_part(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let root = lower.split('/').next().unwrap_or_default();
    matches!(root, "assets" | "bin" | "shelf")
        || matches!(
            lower.as_str(),
            "bin.json"
                | "shelf.json"
                | "sprints.json"
                | "milestones.json"
                | "navigatorfilters.json"
        )
}

fn pack(
    root: &str,
    text_name: &str,
    text: &[u8],
    info: &Value,
    characters: &Value,
    retained: &[(String, Vec<u8>)],
) -> Result<Vec<u8>> {
    if text.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(
            "Highland screenplay text exceeds 16 MiB".into(),
        ));
    }
    let text_path = format!("{root}/{text_name}");
    let info_path = format!("{root}/{INFO}");
    let characters_path = format!("{root}/{CHARACTERS}");
    let info = serde_json::to_vec_pretty(info)?;
    let characters = serde_json::to_vec(&characters)?;
    let mut entries = vec![
        (text_path.as_str(), text, true),
        (info_path.as_str(), info.as_slice(), true),
        (characters_path.as_str(), characters.as_slice(), true),
    ];
    let mut names: HashSet<_> = entries
        .iter()
        .map(|(path, _, _)| path.to_lowercase())
        .collect();
    entries.extend(retained.iter().filter_map(|(path, data)| {
        names
            .insert(path.to_lowercase())
            .then_some((path.as_str(), data.as_slice(), true))
    }));
    let mut defaults = Vec::new();
    for (name, data) in [
        ("navigatorFilters.json", NAVIGATOR_FILTERS),
        ("sprints.json", EMPTY_SPRINTS),
    ] {
        let path = format!("{root}/{name}");
        if names.insert(path.to_lowercase()) {
            defaults.push((path, data));
        }
    }
    entries.extend(
        defaults
            .iter()
            .map(|(path, data)| (path.as_str(), *data, true)),
    );
    let bytes = zip::pack(&entries)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("Highland export exceeds 16 MiB".into()));
    }
    Ok(bytes)
}

pub(crate) fn conversion_limits(bytes: &[u8]) -> Vec<String> {
    if !is_zip(bytes) {
        return fountain::import_limits(&decode_text(bytes), true);
    }
    let Ok(bundle) = Bundle::read(bytes) else {
        return Vec::new();
    };
    let source = decode_text(&bundle.text);
    let mut limits = match screenplay::syntax(&source, bundle.kind) {
        screenplay::SourceSyntax::Markdown => {
            vec!["The TextBundle uses Markdown blocks. Scrupulous imports them with the Markdown adapter.".into()]
        }
        screenplay::SourceSyntax::ScreenplayMarkdown | screenplay::SourceSyntax::Fountain => {
            fountain::import_limits(&source, true)
        }
    };
    let has_extras = bundle.paths.iter().any(|path| {
        bundle.relative(path).is_some_and(|path| {
            path != bundle.text_name
                && !path.eq_ignore_ascii_case(INFO)
                && !path.eq_ignore_ascii_case(CHARACTERS)
        })
    });
    if bundle.is_canonical() && bundle.document().is_ok_and(|doc| can_retain(&doc, bytes)) {
        if has_extras {
            limits.push("Highland attachments and project data travel with the source bundle. Scrupulous does not display embedded assets or edit Highland revision history. After text edits, export keeps assets, Bin or Shelf items, writing history and Navigator filters; position-dependent data requires the original text.".into());
        }
    } else if has_extras {
        limits.push("This Highland archive’s additional files are not retained on export.".into());
    }
    if bundle.paths.iter().any(|path| {
        bundle
            .relative(path)
            .is_some_and(|path| path.eq_ignore_ascii_case(INFO))
    }) && bundle.info.is_none()
    {
        limits.push("Highland metadata could not be read. Scrupulous used the screenplay source and default settings.".into());
    }
    limits
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{ExportFormat, ImportFormat};
    use scrupulous_studio_doc::{Element, Gender, TitleField};
    use std::path::Path;

    const SOURCE: &str = "Title: _Night Shift_\nAuthor: É. Moss\nContact:\n    Station 3\n    Montréal\nNotes:\n    First draft\n    \nCopyright: Example\n\n{{HEADER: Draft | %p}}\n{{FOOTER: %none}}\n{{PAGENUMBER: 4}}\n\n# Act One\n\nINT. STATION - NIGHT #2A#\n= They find a letter.\n\n**FADE IN:**\n\nMARA\n(whispering)\nDon't move.\n\nJO ^\nI heard it.\n[[[Resolved] Check timing.]]\n\n![Map](assets/café.png)\n\n/* A deleted beat. */\n\n===\n";

    fn sample_archive() -> Vec<u8> {
        zip::pack(&[
            ("Project.textbundle/bin/0.txt", b"a bin item", true),
            ("__MACOSX/Project.textbundle/text.FOUNTAIN", b"ignored", false),
            ("Project.textbundle/assets/readme.txt", b"an attachment", true),
            ("draft.fountain", b"an older draft", true),
            ("Project.textbundle/text.FOUNTAIN", SOURCE.as_bytes(), true),
            ("Project.textbundle/INFO.JSON", br#"{"version":2,"type":"com.quoteunquoteapps.fountain","com.quoteunquoteapps.highland2":{"templateName":"Multi-Cam","cursorPosition":19,"showSynopses":true}}"#, true),
            ("Project.textbundle/characters.json", br#"[{"name":"Mara","female":true,"highlightColor":"pink"},{"name":"JO","male":true}]"#, true),
            ("Project.textbundle/assets/café.png", b"the original image", false),
            ("Project.textbundle/revisions.json", b"position-dependent data", true),
            ("Project.textbundle/../metadata.json", b"unsafe path", false),
        ]).unwrap()
    }

    #[test]
    fn reads_native_bundle_through_extension_selection_and_content_detection() {
        let bytes = sample_archive();
        for doc in [
            crate::decode(Path::new("Night Shift.HIGHLAND"), &bytes).unwrap(),
            crate::decode_format(ImportFormat::Highland, &bytes).unwrap(),
            crate::decode(Path::new("screenplay.bin"), &bytes).unwrap(),
        ] {
            assert_eq!(doc.title_page.title, "Night Shift");
            assert!(doc.title_page.format(TitleField::Title).style.underline);
            assert_eq!(doc.title_page.contact, "Station 3\nMontréal");
            assert_eq!(doc.character_genders.get("MARA"), Some(&Gender::Women));
            assert_eq!(doc.header_footer.starting_page, 4);
            assert_eq!(doc.header_footer.header, "Draft\t\t{{Page}}");
            assert!(!doc.header_footer.show_footer);
            assert!(doc.show_scene_numbers);
            assert!(doc.writer_preferences.underline_scene_headings);
            assert!(doc.paragraphs.iter().any(|p| {
                p.kind == Element::SceneHeading && p.scene_number.as_deref() == Some("2A")
            }));
            assert!(
                doc.paragraphs
                    .iter()
                    .any(|p| { p.kind == Element::Transition && p.text == "**FADE IN:**" })
            );
            assert!(
                doc.paragraphs
                    .iter()
                    .any(|p| p.kind == Element::Character && p.dual)
            );
            assert_eq!(doc.notes[0].text, "Check timing.");
            assert!(doc.notes[0].resolved);
        }
    }

    #[test]
    fn retains_original_text_and_opaque_parts_through_native_save_and_reload() {
        let doc = read(&sample_archive()).unwrap();
        let native = crate::encode(Path::new("export.scrupulous"), &doc).unwrap();
        let doc = crate::decode(Path::new("export.scrupulous"), &native).unwrap();
        let output = crate::encode_format(ExportFormat::Highland, &doc).unwrap();
        let parts = zip::unpack(&output).unwrap();
        assert_eq!(
            zip::find_entry(&parts, "Screenplay.textbundle/text.fountain"),
            Some(SOURCE.as_bytes())
        );
        assert_eq!(
            zip::find_entry(&parts, "Screenplay.textbundle/revisions.json"),
            Some(b"position-dependent data".as_slice())
        );
        assert_eq!(
            zip::find_entry(&parts, "Screenplay.textbundle/assets/café.png"),
            Some(b"the original image".as_slice())
        );
        assert!(!parts.iter().any(|entry| entry.path.contains("..")));
        assert_eq!(
            Bundle::read(&output).unwrap().info.unwrap()["com.quoteunquoteapps.highland2"]["cursorPosition"],
            19
        );
    }

    #[test]
    fn exports_edits_with_native_markup_and_independent_attachments() {
        let mut doc = read(&sample_archive()).unwrap();
        let scene = doc
            .paragraphs
            .iter_mut()
            .find(|p| p.kind == Element::SceneHeading)
            .unwrap();
        scene.synopsis = "A new clue.".into();
        let dialogue = doc
            .paragraphs
            .iter_mut()
            .find(|p| p.kind == Element::Dialogue)
            .unwrap();
        dialogue.text = "Look here.\n\nStay close.".into();
        dialogue.style_override = true;
        dialogue.style.italic = true;
        doc.character_genders.insert("MARA".into(), Gender::Men);

        let bytes = write(&doc).unwrap();
        let bundle = Bundle::read(&bytes).unwrap();
        let text = decode_text(&bundle.text);
        assert!(text.contains("Notes:\n    First draft\n    \nCopyright: Example"));
        assert!(text.contains("= A new clue."));
        assert!(text.contains("*Look here.*\n  \n*Stay close.*"));
        assert!(text.contains("![Map](assets/café.png)"));
        assert!(text.contains("/* A deleted beat. */"));
        assert!(bundle.paths.iter().any(|path| path.ends_with("bin/0.txt")));
        assert!(
            bundle
                .paths
                .iter()
                .any(|path| path.ends_with("assets/café.png"))
        );
        assert!(
            !bundle
                .paths
                .iter()
                .any(|path| path.ends_with("revisions.json"))
        );
        let info = bundle.info.unwrap();
        assert_eq!(
            info["com.quoteunquoteapps.highland2"]["templateName"],
            "Multi-Cam"
        );
        assert!(
            info["com.quoteunquoteapps.highland2"]
                .get("cursorPosition")
                .is_none()
        );
        assert_eq!(bundle.characters.unwrap()[0]["highlightColor"], "pink");

        let decoded = read(&bytes).unwrap();
        assert!(
            decoded.paragraphs.iter().any(|p| {
                p.kind == Element::Dialogue && p.text == "*Look here.*\n\n*Stay close.*"
            })
        );
        assert_eq!(decoded.character_genders["MARA"], Gender::Men);
        assert_eq!(decoded.fountain.boneyard[0].text, " A deleted beat. ");
    }

    #[test]
    fn writes_canonical_highland_with_export_controls() {
        let doc = read(&sample_archive()).unwrap();
        let options = DocumentExportOptions {
            include_title_page: Some(false),
            include_notes: Some(false),
            include_scene_numbers: Some(false),
            include_outline_elements: Some(false),
            preserve_page_breaks: Some(false),
            preserve_inline_formatting: Some(false),
            ..DocumentExportOptions::default()
        };
        let bytes =
            crate::encode_format_with_options(ExportFormat::Highland, &doc, &options).unwrap();
        let bundle = Bundle::read(&bytes).unwrap();
        assert_eq!(bundle.root, "Screenplay.textbundle");
        assert_eq!(bundle.text_name, "text.fountain");
        assert_eq!(bundle.info.as_ref().unwrap()["version"], 2);
        assert_eq!(
            bundle.info.as_ref().unwrap()["type"],
            "com.quoteunquoteapps.fountain"
        );
        let decoded = bundle.document().unwrap();
        assert!(!decoded.include_title_page);
        assert!(decoded.notes.is_empty());
        assert!(decoded.paragraphs.iter().all(|p| {
            p.scene_number.is_none()
                && !matches!(
                    p.kind,
                    Element::Section | Element::Synopsis | Element::PageBreak
                )
        }));
        assert!(decoded.paragraphs.iter().any(|p| p.text == "FADE IN:"));
    }

    #[test]
    fn supports_flat_metadata_directed_and_legacy_archives() {
        let markdown = b"# Night Shift\n\nA short Markdown paragraph.\n";
        let flat = zip::pack(&[
            ("assets/old.txt", b"not the screenplay", true),
            ("text.fountain", b"Title: Alternate draft", true),
            ("text.MARKDOWN", markdown, true),
            (
                "info.json",
                br#"{"version":2,"type":"net.daringfireball.markdown"}"#,
                true,
            ),
        ])
        .unwrap();
        let doc = crate::decode(Path::new("textpack.zip"), &flat).unwrap();
        assert_eq!(doc.title_page.title, "Night Shift");
        assert_eq!(Bundle::read(&write(&doc).unwrap()).unwrap().text, markdown);

        let legacy = zip::pack(&[
            ("Folder/assets/text.txt", b"not the screenplay", true),
            ("Folder/Screenplay.FOUNTAIN", b"INT. STATION - NIGHT", true),
        ])
        .unwrap();
        assert_eq!(
            read(&legacy).unwrap().paragraphs[0].kind,
            Element::SceneHeading
        );
        assert_eq!(
            read(b"INT. STATION - NIGHT").unwrap().paragraphs[0].kind,
            Element::SceneHeading
        );
        assert!(read(&zip::pack(&[("assets/text.txt", b"attachment", false)]).unwrap()).is_err());
        assert!(read(&zip::pack(&[]).unwrap()).is_err());
    }

    #[test]
    fn native_markdown_caret_maps_utf16_with_crlf_and_multiline_speech() {
        let source = "INT. ROOM - DAY\r\n\r\nANA\r\n(quietly)\r\nA 😀 test.\r\n(again)\r\nOne more.\r\n\r\nEXT. STREET - DAY\r\n";
        let prefix = source.split_once(" test.").unwrap().0;
        let position = prefix.encode_utf16().count();
        let info = format!(
            r#"{{"version":2,"type":"net.daringfireball.markdown","com.quoteunquoteapps.highland2":{{"cursorPosition":{position}}}}}"#
        );
        let source_with_bom = format!("\u{feff}{source}");
        let bundle = zip::pack(&[
            ("text.md", source_with_bom.as_bytes(), true),
            ("info.json", info.as_bytes(), true),
            ("characters.json", b"[]", true),
        ])
        .unwrap();
        let document = read(&bundle).unwrap();
        assert_eq!(
            document
                .paragraphs
                .iter()
                .map(|p| p.kind)
                .collect::<Vec<_>>(),
            [
                Element::SceneHeading,
                Element::Character,
                Element::Parenthetical,
                Element::Dialogue,
                Element::Parenthetical,
                Element::Dialogue,
                Element::SceneHeading
            ],
        );
        let cursor = document.saved_cursor_position.unwrap();
        assert_eq!(cursor.paragraph, document.paragraphs[3].id);
        assert_eq!(cursor.offset, 3);
        let mut edited = document;
        edited
            .edit_text(cursor.paragraph, "A 😀 edit.".into())
            .unwrap();
        let result = Bundle::read(&write(&edited).unwrap()).unwrap();
        assert_eq!(result.text_name, "text.md");
        assert!(result.text.starts_with(b"\xef\xbb\xbf"));
        assert_eq!(
            decode_text(&result.text),
            source.replace("A 😀 test.", "A 😀 edit.")
        );
    }

    #[test]
    fn unchanged_bundle_with_special_file_attributes_is_repacked() {
        let document = read(b"INT. STATION - NIGHT\n\nA bell rings.").unwrap();
        let bytes = write(&document).unwrap();
        assert!(zip::has_plain_file_headers(&bytes));
        let mut special = bytes;
        let central = special
            .windows(4)
            .position(|tag| tag == b"PK\x01\x02")
            .unwrap();
        special[central + 40..central + 42].copy_from_slice(&0o120777_u16.to_le_bytes());
        assert!(!zip::has_plain_file_headers(&special));
        let restored = write(&read(&special).unwrap()).unwrap();
        assert_ne!(restored, special);
        assert!(zip::has_plain_file_headers(&restored));
    }
}
