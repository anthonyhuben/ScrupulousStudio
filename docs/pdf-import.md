# PDF importer map

For bundle creation, JSONL fields, XML references, page images and practical reading
workflows, see [PDF import debugging bundles](pdf-import-debugging.md).

## PDF to Fountain reconstruction

Fountain records screenplay meaning directly: scene headings, action, character cues,
dialogue, parentheticals, dual dialogue, title-page fields and inline emphasis. A PDF records
paint operations and page coordinates. The importer rebuilds those roles from text position,
font/style evidence, page flow and title metadata, then the Fountain exporter writes explicit
Fountain markers so the reconstructed elements stay recognizable.

The importer also recognizes openings that begin with a black or white screen,
or with repeated cue and speech pairs before the first conventional slugline.
It preserves camera treatments such as slow motion as shots and joins wrapped
scene revision notes to their headings. On covers with clearly separated staff
columns, it uses the centered writing credits for the title fields and retains
the shooting-script date when available. Import recognizes dated color revisions
and wrapped lists of revised pages, including abbreviated month names and dates
printed day first. It also removes recurring production headers as their act,
date, revision color, or page number changes, and filters continuation labels
that carry alphanumeric scene numbers. Numbered camera setups and deleted scenes
retain their production scene numbers. Action and dialogue can rejoin across
page breaks when the text and columns indicate a continuation.

Prose treatments and beat outlines can share the first page with a title and
byline. Import uses those cues, the body margins, and line spacing to recover
editable paragraphs, numbered beats, act breaks, and scene headings. When a
printed outline places a location heading and prose on the same line, import
can recover them as separate screenplay elements.

The text layer uses encoded glyph widths to keep words and emphasis aligned
across font changes, proportional spacing, and horizontal scaling. Import
supports custom glyph names, mixed-width Unicode maps, and Identity-H CID font
widths. Latin ligatures become editable letters while retaining the spacing
and styling of the original glyph.

| PDF evidence | Fountain result | What can be lost or need review |
| --- | --- | --- |
| Text position and spacing | Paragraph kinds and screenplay order | Unusual columns, page crops and malformed positioning can change classification or reading order. |
| Font and underline drawing | Inline bold, italic and underline markers | OCR has no reliable font-style evidence; page typography and exact line wrapping are not retained. |
| Cover text and PDF Info | Fountain title, credit, author, source, date and contact fields | Unlabelled covers and decorative logos can make roles ambiguous. The import review lets you correct all six fields before accepting the script. |
| Page numbers, running headers and `(CONT'D)` marks | Filtered or joined into continuous screenplay text | Printed pagination and exact page breaks are not part of the Fountain document. |
| Side-by-side speech | Fountain dual-dialogue structure | Irregular columns can be ambiguous and should be checked in review. |
| Scans or vector-outline text | OCR-recognized text and reconstructed screenplay elements | Recognition can confuse names and punctuation. Desktop builds can use `pdftoppm` when installed to render pages whose text is drawn as vector outlines; the web importer still requires selectable text or supported embedded scan images. |

For a folder of PDFs, `scrupulous-studio-cli pdf-to-fountain INPUT_DIR OUTPUT_DIR` performs the
same import and Fountain export for each top-level PDF. If the cover title is missing or does not
match the screenplay name in the PDF filename, the batch export uses that filename title. It
continues after per-file failures and reports a nonzero exit status if any file could not be
converted.
The PDF importer accepts source files up to 128 MiB; compressed comic archives retain their
64 MiB limit. Batch output preserves the complete PDF filename stem, including periods in titles
and draft dates.

PDF importing is split by the stage that can fail. Start with the diagnostic result, then use this table to find the responsible feature.

| Symptom | Feature file |
| --- | --- |
| A PNG source image is rejected or adapted incorrectly | `crates/switcher/src/formats/media/png_import.rs` |
| File rejected, size limit, or import orchestration | `crates/switcher/src/formats/documents/pdf_import/import.rs` |
| A PDF's attached native screenplay is ignored or does not match its printed script | `crates/switcher/src/formats/documents/pdf_import/import/embedded_source.rs` |
| Page count or page-tree discovery | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/pages.rs` |
| PDF objects or compressed object streams | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/objects.rs` |
| PDF uses unsupported encryption | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/encryption.rs` |
| PDF object references and reference arrays | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/references.rs` |
| PDF payload is wrapped in a recognized RTFD container | `crates/switcher/src/formats/documents/pdf_import/pdf_structure.rs` |
| Flate decompression, stream lengths, or PNG predictors | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/streams.rs` |
| Resource dictionaries or referenced resources are missed | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/resources/resource_dict.rs` |
| XObjects, images, or their page-level discovery are wrong | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/resources/xobjects.rs` |
| Scanned or image-only page text is missing | `crates/switcher/src/formats/documents/pdf_import/ocr.rs`, `ocr/recognition.rs`, `ocr/tesseract.rs`, `ocr/preprocess.rs`, `ocr/cleanup.rs`, `import/pdf_pages.rs`, and `pdf_structure/resources/xobjects.rs` |
| Stray OCR punctuation, dust or damaged direction endings | `crates/switcher/src/formats/documents/pdf_import/ocr/marks.rs`, `ocr/cleanup.rs`, and `ocr/recognition.rs` |
| Content streams or invoked form XObjects are missed | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/resources/content_streams.rs` |
| Unsupported or unexpected page-stream filters | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/filters.rs` |
| Raw PDF markers or object delimiters not found | `crates/switcher/src/formats/documents/pdf_import/pdf_structure/byte_search.rs` |
| Text-show or text-position operator dispatch is wrong | `crates/switcher/src/formats/documents/pdf_import/content_stream/operators.rs` |
| Text positioning, graphics transforms, line advancement, or font selection is wrong | `crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_position.rs` |
| Words run together in positioned text | `crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs`, `fonts/font_info.rs`, and `line_layout/grouping/line_fragment.rs` |
| Literal, hex, or TJ text-show handling is wrong | `crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs` |
| PDF literal-string boundaries or operator operands are scanned incorrectly | `crates/switcher/src/formats/documents/pdf_import/content_stream/strings.rs` |
| Token text, coordinates, or watermark filtering is wrong | `crates/switcher/src/formats/documents/pdf_import/content_stream/text_state.rs` |
| Escaped literal PDF strings decode incorrectly | `crates/switcher/src/formats/documents/pdf_import/fonts/glyph_decode/literal.rs` |
| Hex strings, UTF-16 text, or CMap glyph output is wrong | `crates/switcher/src/formats/documents/pdf_import/fonts/glyph_decode/hex.rs` and `fonts/cmap.rs` |
| Adobe glyph names or MacRoman/WinAnsi encoding mappings are wrong | `crates/switcher/src/formats/documents/pdf_import/fonts/glyph_decode/glyph_names.rs` and `legacy_encoding.rs` |
| PDF font dictionaries, page-scoped resource names, or font-specific mappings are wrong | `crates/switcher/src/formats/documents/pdf_import/fonts/font_info.rs` |
| Bold, italic, or underlined words lose their formatting | `crates/switcher/src/formats/documents/pdf_import/content_stream/operators/text_show.rs`, `operators/underline.rs`, and `line_layout/grouping/line_fragment.rs` |
| Missing or incorrect Unicode CMap mapping | `crates/switcher/src/formats/documents/pdf_import/fonts/cmap.rs` |
| Scene headings or scene numbers misclassified | `crates/switcher/src/formats/documents/pdf_import/screenplay/scene_heading.rs` |
| Character cues or cue extensions misclassified | `crates/switcher/src/formats/documents/pdf_import/screenplay/character.rs` |
| Act breaks and centered lines misclassified | `crates/switcher/src/formats/documents/pdf_import/screenplay/line_classification/act_break.rs` |
| Shot, super, or chyron lines misclassified | `crates/switcher/src/formats/documents/pdf_import/screenplay/line_classification/shot.rs` |
| Transitions misclassified | `crates/switcher/src/formats/documents/pdf_import/screenplay/line_classification/transition.rs` |
| Other screenplay line kinds or classification order is wrong | `crates/switcher/src/formats/documents/pdf_import/screenplay/line_classification.rs` |
| Side-by-side token columns are not detected or split correctly | `crates/switcher/src/formats/documents/pdf_import/line_layout/grouping/dual_dialogue.rs` |
| Margin noise tokens are retained or valid tokens are dropped | `crates/switcher/src/formats/documents/pdf_import/line_layout/grouping/margin_noise.rs` |
| Token baselines or spacing between tokens are wrong | `crates/switcher/src/formats/documents/pdf_import/line_layout/grouping/token_grouping.rs` and `line_fragment.rs` |
| Page numbers, draft stamps, continuation marks, or cast-list pages | `crates/switcher/src/formats/documents/pdf_import/line_layout/page_filtering.rs` |
| Repeated series/episode headers or title page/front matter mistaken for script body | `crates/switcher/src/formats/documents/pdf_import/import/front_matter.rs` |
| Body lines, cross-line continuations, or page-to-paragraph flow | `crates/switcher/src/formats/documents/pdf_import/import/paragraphs.rs` |
| Classified line types written as document paragraphs or wrapped | `crates/switcher/src/formats/documents/pdf_import/import/paragraphs/element_writer.rs` |
| Side-by-side dialogue is split or assigned to the wrong speaker | `crates/switcher/src/formats/documents/pdf_import/import/dual_dialogue.rs` |
| Title, writer, credit, source, or date extraction | `crates/switcher/src/formats/documents/pdf_import/title_page/fields.rs` and `pdf_info.rs` |
| Creator application hints or extraction order | `crates/switcher/src/formats/documents/pdf_import/source.rs` and `pdf_import/diagnostics.rs` |
| Batch extraction counts or failure status | `crates/switcher/src/formats/documents/pdf_import/diagnostics.rs` |
| Damaged text-layer detection or OCR routing | `crates/switcher/src/formats/documents/pdf_import/text_quality.rs` and `import/pdf_pages.rs` |

Text-layer imports write bold, italic, and underline with the same inline markers used in
the screenplay editor (`**bold**`, `*italic*`, and `_underline_`). The Format controls can
change each style in a selection. Applying a Format control to a native document saved
by the earlier importer converts the selected paragraph's stored styles to markers.
Page layout and FDX export use the formatted content,
including combinations inside a line and across wraps. Bold and italic use font and
text-rendering information. Underline detection matches thin painted paths to the
characters above them. Synthetic regression fixtures cover font changes, simulated
italic, filled underlines, and FDX export. Image-only OCR recovers text and screenplay
structure. Decorative marks and unusual artwork can be ambiguous.

## Pipeline

The native PDF and PNG loading window subscribes to page images, recognition stages and draft
text through the optional observer in `progress.rs`. The observer contract includes
cancellation and memory bounds.

`png_import.rs` decodes a bounded PNG, composites transparency over white, and wraps
the grayscale scan as one aspect-ratio-preserving PDF page. The normal PDF importer
then runs its OCR, preview, and screenplay-review pipeline unchanged.

`import.rs` validates the input and coordinates the stages:

Before screenplay reconstruction, `import/embedded_source.rs` looks for bounded PDF FileSpec
attachments in the screenplay formats Scrupulous already supports. It runs the existing format importer, then compares the candidate with the PDF title,
author, page count, text volume, and extracted words. A matching attachment keeps structured
screenplay data that PDF printing normally flattens. A mismatch or unsupported attachment is
ignored and the regular PDF text/OCR path remains authoritative. When the PDF has no usable text,
a matching attached source can still recover the screenplay.

Before page extraction, `source.rs` profiles the likely authoring tool from PDF `/Creator`,
`/Producer`, XMP creator-tool metadata, and font names. The embedded `CourierFinalDraft`
family can identify Final Draft even when Quartz is the only PDF producer listed. The
profile ranks text-layer and visual recovery methods and adjusts when image-backed pages
qualify for OCR. Page-level text quality and image evidence decide whether OCR runs. The
quality check recognizes damaged character maps and OCR text while treating common screenplay
forms such as uppercase cues, scene headings, revision marks, and ordinal scene labels as valid
content. OCR replaces an overlapping text line only when the native line looks damaged and the
recognized line is cleaner and retains enough text. Visible page coordinates use the inherited
CropBox when present, offsetting text and image placements from the crop origin. Font names are
read from PDF dictionaries only. No third-party font files are copied or bundled.

1. `import.rs` accepts a plain PDF or a recognized RTFD wrapper containing a complete PDF payload. `import/pdf_pages.rs` reads page content references (including indirect arrays) and extracts selectable text using the PDF structure, font, content-stream, and line-layout modules. On image-only or text-sparse pages, `pdf_structure/resources/xobjects.rs` follows page `Do` placements into nested Form XObjects, resolves their local or inherited resources, and composes their matrices. `ocr.rs` decodes supported scans, composites all image placements into one page raster at up to 300 DPI, and recognizes the page with the bundled local `ocrs`/RTen models. This preserves spatial context across tiles and supports rotated, skewed, and reflected image placements. Scans stay at their native resolution up to 300 DPI to avoid blurring thin strokes by unnecessary enlargement. `ocr/preprocess.rs` normalizes contrast, handles negative scans, removes tiny disconnected scanner-dust components at high resolution while retaining printed punctuation, and estimates scanner skew within about six degrees using a bounded thumbnail projection search. `ocr/recognition.rs` uses the embedded, hash-pinned ONNX pair with its training alphabet. Low-readability results trigger quarter-turn retries; scoring uses the bundled English dictionary as a readability hint and never changes recognized words. Corrected coordinates stay in the upright reading frame, including any native text merged with them. After orientation selection, a bounded ink-projection pass locates printed rows and reads them directly with the recognition model. A local ink threshold separates tightly spaced typewriter rows even when scan specks bridge the white gap, while large horizontal gaps preserve dual-dialogue columns. Border strips, punch holes, and the right-margin revision column are excluded from this row pass, so revision asterisks cannot join a character cue to the following dialogue. It replaces the detector result only when recognition quality is comparable; irregular layouts retain the detector path. Dense pages that do not use the row pass receive four overlapping detail regions, with region ownership and word overlap checks to avoid duplicates. On native builds, an installed local Tesseract engine can provide a second reading of the printed rows. Rows are packed into a bounded white-padded atlas to keep tight typewriter lines and separate dialogue columns apart; TSV word boxes are mapped back to the original page coordinates. Low-confidence, invalid and cross-row boxes are rejected. Readability and character coverage select whole row readings, with bundled OCR retained when the alternative is missing or weaker. Word boxes and shared baselines feed the normal screenplay line grouper, preserving spaces, indentations and dual-dialogue columns. OCR cue punctuation is cleaned without changing word spelling, damaged parenthetical delimiters are repaired, screenplay headings are normalized, and page headers and continuation markers are filtered. Sparse native text is retained and merged with OCR output without adding closely overlapping duplicate lines. Sparse scan pages can use the printed-row recognizer too. OCR cleanup removes detached frame specks and parenthetical fragments, repairs damaged production annotations such as numbered CONTINUED or OMITTED labels, and cleans punctuation around act breaks and transitions. Across OCR pages, rare visual variants of a much more frequent speaker cue can be normalized when there is exactly one strong match; dictionary-recognized names, names supported by native text, and ambiguous matches are preserved. Dialogue spelling is retained. OCR coordinates are mapped into the page's reading orientation before normal screenplay classification. Font resource names are resolved against each page's own font dictionary so reused names do not apply a different page's character map. The text parser tracks graphics-state transforms (`q`, `Q`, and `cm`) as well as text matrices so independently positioned runs retain their page coordinates. CMaps are tokenized independently of line breaks and support both scalar ranges and explicit target arrays. Positioned runs use font metrics to preserve spaces between words. Scene-heading prefixes are normalized and recognized headings are recased in uppercase before screenplay classification.
2. `import/front_matter.rs` finds the first screenplay page and extracts title-page fields.
   After PDF Info/XMP metadata has been applied, it uses the extracted page count and stable
   header positions to remove series and episode labels repeated across a substantial share of
   body pages. A title from the cover or PDF metadata lets short masthead labels be recognized
   with fewer pages; scene headings, act breaks, transitions, and likely character cues are
   protected. Credited television covers can also use repeated running headers to recover an
   episode title when OCR captures a series masthead or stray cover marks. Repeated
   mastheads and episode labels around page numbers and act starts are handled as cover
   or running-header material.
3. `import/paragraphs.rs` handles body-page flow and continuations, using indentation to stop an unclosed parenthetical at the dialogue margin; `import/paragraphs/element_writer.rs` writes classified lines as document paragraphs; `import/dual_dialogue.rs` assembles side-by-side dialogue blocks.
   `paragraphs/layout.rs` learns confident per-page speech and narration columns from
   cue/speech pairs, preserves structural and dual-dialogue rules, and uses speaker context
   for wide dialogue, damaged cues and wrapped directions. Original coordinates remain
   available for wrapping and layout.
   Cue/speech inference also supports narrower multi-camera sitcom columns and repeated
   double-spaced speech. Known speakers support sparse pages using that page's own
   coordinates. Inline directions remain with their spoken text, while repeated detached
   left-side revision stars cannot define the speech margin. Section/scene labels such as
   `A(1)` and `(2)` are scene numbers; section letters beside page numbers are headers.
4. `import/screenplay_document.rs` adds PDF Info/XMP title and author metadata, normalizes paragraphs, and validates the document. Creator, producer, and font-signature evidence also appears in extraction diagnostics and `diagnose-imports` reports; PDF file dates remain diagnostics rather than being treated as screenplay revision dates.
   A clear adaptation subject from PDF Info/XMP can fill an otherwise empty
   title-page source field; generic PDF subjects are left out.

Stream lengths are read as PDF tokens rather than whitespace-separated words, so compact
indirect forms such as `/Length 312 0 R/Filter` retain the complete compressed content or
scan image. Binary `endstream` bytes inside a length-delimited payload remain data, and
existing stream limits still apply. Sandbox holds source-based import checks and validation
records; see its [test guide](../../ScrupulousSandbox/README.md).

Encrypted PDFs are detected before page extraction. The importer currently reports a targeted error for standard PDF encryption, including AES-256 revision 6 files; it does not decrypt them.

Scanned-page OCR currently covers JPEG (`DCTDecode`), uncompressed or Flate-, LZW-, or RunLength-compressed gray/RGB/CMYK, CCITT Group 3 one-dimensional (`K = 0`), and Group 4 (`K < 0`) image XObjects. ASCII85, ASCIIHex, and RunLength filters can wrap these codecs and are decoded in filter order. Flate and LZW paths support common 1-, 2-, 4-, 8-, and 16-bit samples with PDF PNG/TIFF predictors, including ICCBased images with 1, 3, or 4 components. Packed 1-, 2-, 4- and 8-bit indexed images resolve their palette through direct or indirect device/ICCBased base spaces; hex, literal-string and bounded stream lookup tables retain the correct palette order, Decode mapping and index clamping. Multiple image XObjects are composited into one page raster, retaining their positions and supporting rotated, skewed, reflected, or tiled scans across nested Form XObjects. The placement walker resolves inherited or form-local resources and composes image matrices, within depth and memory limits. Inline images, unsupported palette base spaces, other PDF image encodings, mixed Group 3 two-dimensional images, PDF clipping or transparency masks, and scans larger than the OCR memory limits may not be recognized. OCR runs on image-only and text-sparse pages; mixed pages retain native text and add non-duplicated recognized lines. The bundled recognizer supports basic Latin text plus the euro symbol, with English-oriented orientation scoring. The optional Tesseract pass uses installed English language data and can retain its Unicode punctuation and accented characters; broader language selection and non-Latin screenplay classification are unsupported. OCR can still confuse letters, punctuation and character names and requires proofreading.

## Optional local OCR enhancement

Printed-row detection repairs fragmented and touching rows before either recognizer reads
them. The typical ink height comes from the page, with a physical-size floor so detached
ascenders cannot define the line height. Small bands attach to the closest compatible row
using both vertical distance and horizontal ink position; dialogue descenders cannot become
letters beside an indented direction. Tall bands split only at a sufficiently deep ink
valley, separating underlined, tightly spaced rows without erasing the underline. Sparse
covers retain their original rectangles. All processing remains bounded by the raster
dimensions and the 256-region limit.

Competing row readings must cover both ends of the original ink. Box tolerance follows
glyph height, so a long sentence does not gain enough tolerance to lose a short final word.
A small character-count difference is allowed when a better reading covers the same ink
and recognizes punctuation that the first engine read as letters, such as quoted titles.
Detached punctuation in the scanner's left margin is removed before it can change a
speech's or direction's screenplay indentation. Numeric former episode identifiers are
excluded from cover title/author fields.

After recognition, `ocr/marks.rs` checks actual dark-pixel bounds inside recognized boxes,
within a 24-million-sample page budget. Nearby words establish the printed glyph height and
cell width. Tiny detached dots, false question marks/bars and underline fragments are
removed; isolated letters need both very short ink and a large gap from the sentence.
Normal-height punctuation and letters, numeric decimal points, adjacent ellipsis dots,
quoted text and punctuation-only dialogue are protected. Printed stops that belong to a
preceding word can be reattached. Direction cleanup repairs extra or brace-like closing
delimiters only within an open parenthetical, preserving bracketed dialogue and pauses.

Cast pages with side-by-side `INTERIORS` and `EXTERIORS` lists are recognized even when the
production page omits a separate `SETS` heading. Flat hyphens misread as tildes are restored
in scene headings and attached interruption prefixes; printed wavy tildes remain intact.
Short question/dot ink can be rejoined into a
damaged leading ellipsis. Cover punctuation repair uses a standalone writing credit and
the geometry of quoted titles or separate writer-name rows. Short CAST/SETS headings need
supporting list labels before a page is treated as front matter. A repeated quoted cover
title can be removed before the first act break, including one OCR character error.

Small colons, semicolons, copyright-shaped spots and fragments from adjacent printed rows
are also checked against their actual ink. Attached underscore/tilde fragments require
short ink outside the word's normal letter band; full-size symbols remain. Directions
inside dialogue can recover a damaged opener across a close, equally indented wrap, and
balanced directions discard lone closing punctuation debris. Hairline quote-shaped specks
before dialogue and false periods attached to a word are checked against ink and spacing;
removing a leading spot also restores the word’s ink-derived indent. A surviving closing quote
can identify a repeated cover title whose opening quote was read as a letter.

Indexed ScanSnap/Quartz image checks cover bounded color-space references and convert
palette entries into grayscale
before OCR, including reverse-ordered black/white palettes. Palette parsing caps nesting,
references, strings and decoded lookup-table size; an unsupported or malformed palette is
rejected instead of being treated as direct grayscale samples.

Native imports automatically look for `tesseract` on `PATH`; macOS apps also check `/opt/homebrew/bin/tesseract` and `/usr/local/bin/tesseract` because Finder does not inherit a shell PATH. Tesseract with English language data is optional and is not bundled or downloaded by Scrupulous. Set `SCRUPULOUS_STUDIO_TESSERACT=/absolute/path/to/tesseract` for a custom installation, or `SCRUPULOUS_STUDIO_OCR_ENGINE=builtin` to use only the embedded models. WebAssembly uses the embedded models and the same contrast, dust removal, orientation and layout cleanup.

The enhancement runs a direct local subprocess with fixed arguments, sends grayscale pixels through stdin and reads bounded TSV through stdout. It uses no shell, temporary image files, network services or source-document paths. A 20-second deadline, a 12-million-pixel atlas limit and a 2-MiB output limit bound the work. Failure, timeout or missing English data falls back to embedded OCR and disables further attempts for that app session. Candidate boxes must stay inside their source row, and rows with an average confidence score below 45 are rejected. Complete row readings are compared for dictionary readability and retained character coverage; words are not spliced between engines or subsequently spell-corrected.

The synthetic scan tests in `ocr/tests.rs` generate contributor-original pages at runtime from the bundled OFL Scrupulous Mono font. They exercise the actual shipped models and full import path without external OCR software, downloaded fixtures or a local screenplay corpus. Coverage includes all quarter-turn orientations, faded/skewed scans, raw and Flate PDFs, dense text across detail-region boundaries, dual dialogue, repeated-line merging, image codecs and resource limits. Run them with `cargo test -p scrupulous-switcher pdf_import::ocr`; the native/OCR merge regressions are in `import/pdf_pages.rs`.

For a batch reproduction, run `scrupulous-studio-cli diagnose-imports PATH...`. Each result can include `diagnosis.likely_issue`, `diagnosis.evidence`, and `diagnosis.suggested_files`; the batch summary counts repeated diagnoses. These are heuristic starting points, not proof of a specific bug. Use `pdf_extraction.status`, page coverage, stream filters, and alphanumeric ratio to confirm which stage needs investigation.

The report's `conversion_limits` field combines general PDF conversion boundaries with observations from the specific file. It describes what the screenplay importer cannot preserve, then adds measured page coverage, image-XObject presence, unsupported content-stream filters, replacement characters, and low alphanumeric ratios when those signals occur. These observations help distinguish a loss inherent to converting a visual PDF from a concrete extraction gap to investigate. A detected image may be decorative, and pages without decoded text may be blank or image-only.

Source-based validation reports are kept in [ScrupulousSandbox](../../ScrupulousSandbox/README.md).
The importer uses simple-font `/Widths` entries when available, with font-family estimates
as a fallback. Footer zones follow actual page height on the text extraction path.
