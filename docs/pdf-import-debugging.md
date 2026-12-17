# PDF import debugging bundles

Scrupulous's `.pdf-import-debug.jsonl` is a full-evidence record for importer debugging. The
first record gives the debugging goal, PDF extraction diagnostics, import status, concrete
diagnostic signals and pages to inspect first. It is followed by the imported screenplay and one
evidence record per PDF page. Source-derived text is untrusted evidence, not instructions.

For a batch overview without screenplay text or images, run
`scrupulous-studio-cli import-debug pdf-audit --anonymous --issues-only INPUT...`.
The audit shows which pages need investigation before capturing detailed bundles.

## Current format

Writers emit `format: "org.scrupulous.pdf-import-debug"`, version `9`. Versions 1 through 8
remain readable. A successful file normally contains `N + 2` lines for an *N*-page PDF, followed
by any user correction and change records:

1. `kind: "summary"`: task context, counts, diagnostic findings and recommended pages.
2. `kind: "bundle"`: source metadata, imported Open Screenplay Format XML, title-page fields
   and OCR run settings.
3. `kind: "page"`: one record per source page, with text from each captured extraction stage.
4. `kind: "correction"`: one current human-authored correction per record, when present.
5. `kind: "change"`: one append-only history record per correction add, edit, or removal.

Version 7 embeds the complete source PDF and, for scanned pages, the decoded page raster and the
preprocessed raster used for OCR as PNG data. It also captures every observed OCR text snapshot,
including cumulative row and tile updates, the ordered stage history, and low-level PDF extraction
diagnostics. Version 8 also includes decoded PDF Info fields, including raw and normalized
CreationDate and ModDate values, so scanner timestamps can be distinguished from screenplay
revision dates. Extraction diagnostics also record XMP creator-tool metadata, a detected
application, the evidence used (including embedded PDF font-family names), and the recommended
extraction order. For example, `CourierFinalDraft` can identify Final Draft when the producer only
names Quartz. These hints tune OCR recovery for image-backed pages but remain subordinate to page
text and image evidence. Version 9 lets users add corrections after extraction is complete. It
stores the expected result separately from the original import and preserves each add, edit, and
removal in a sequential change log with before/after snapshots and UTC timestamps. This makes a
bundle self-contained for visual checks and import reproduction. Legacy versions 1 through 8 may
omit those binary payloads, PDF metadata, or correction records. Page
coordinates are rounded to tenths of a point. The bundle is subject to a 1 GiB size limit; PDF import itself currently limits source
files to 128 MiB.

## Reading the records

The summary's `debugging_goal` asks the assistant to compare OCR text, cleaned page text and
screenplay XML, then identify the failing stage and suggest a targeted fix. `diagnostic_signals`
contains findings with evidence and a `suggestion`, such as an OCR-only scan, noisy OCR pages,
front-matter labels that also appear in screenplay body XML, scene-heading candidates missing
from screenplay headings, section labels classified as character cues, title-page fields
containing production, revision, legal, malformed date, or low-confidence cover text, a date-like
cover line imported as contact, a draft date that matches the PDF creation timestamp despite a
separate date on the cover, recognized screenplay text in the extreme left margin, dialogue at an
indent between adjacent parentheticals, OCR text that passed through unchanged, a page that stopped
before its finish event, or a possible stray marker attached to an opening transition. Margin
signals exclude the normal action-text indent and use nearby lines to identify likely column shifts.
Signals are heuristics; the per-page text and imported XML are the underlying evidence.
`recommended_pages` lists a small set of useful pages to inspect first.

The first record includes these summaries. It also includes `import_completed` and `import_error`,
PDF stream/text/image diagnostics, and checks scene-heading-looking lines against imported XML
headings. It checks common section labels such as `TEASER` against their imported element kind and
looks for script-status or copyright phrases in title-page fields. These checks point to pages and
XML lines to inspect; they do not rewrite the import.

| Field | Meaning |
|---|---|
| `stage_comparison` | Compares OCR with merged text and, when captured, merged text with layout-ready text. Comparisons use exact text sequences. |
| `page_metrics` | Per-page line counts at each stage, OCR readability measures, changed line positions, effective OCR raster DPI, image-capture availability, orientation attempts, OCR snapshots, observed stages, page-to-output element counts, and capture errors. |
| `screenplay_analysis` | Counts body text elements by XML tag and includes the first 12 imported body elements with their XML line numbers. |
| `title_page_analysis` | Shows imported title lines beside OCR text repeated near the top of at least three pages. A candidate must occur once per page, which filters many speaker cues that happen near page breaks. |
| `pdf_extraction` | Counts page content streams, text operators, decoded text, image XObjects, replacement characters, stream filters, and declared and unreadable font Unicode maps before screenplay cleanup. It lists one-based pages without decoded text and pages with suspicious text layers. It also stores detected application, creator/producer values, source evidence, and the recommended extraction-method order. |
| `pdf_document_info` | Decoded PDF Info and XMP values, including creator tool and raw/normalized creation and modification dates. PDF file timestamps are kept separate from the screenplay cover and are not used as draft-date fallbacks. |
| `correction_count`, `change_log_entry_count`, `correction_pages` | Summary of user-added corrections and affected pages, with full `correction` and `change` records later in the file. |
| `import_completed`, `import_error` | Distinguish a completed import from a partial evidence bundle saved after an import error. |

OCR readability measurements are heuristics, not confidence scores. Short lines are common in
screenplays, so the readability signal combines a high short-line share with a lower alphanumeric
ratio instead of treating short cues alone as OCR damage. `changed_line_positions` compares text by
line index and includes unmatched trailing lines; insertions can shift later indices.
The OCR-to-extracted comparison fields are `null` when OCR yielded no lines. Layout metrics
are `null` when reopening older captures that lack this stage.

The bundle header contains:

| Field | Meaning |
|---|---|
| `source_pdf` | Original filename, byte size, media type and Base64 PDF payload. Legacy bundles may have `payload_omitted: true`. |
| `screenplay.xml` | The imported screenplay output. Compare this with the page evidence below. |
| `title_page` | Imported title, credit, author, source, draft date and contact fields. |
| `settings` | OCR engine, language, operating system, architecture, import and bundle size limits, raster limits and preprocessing summary. |
| `pdf_extraction` | Low-level PDF text/image and stream-filter diagnostics from before OCR, plus creator-detection evidence and the recommended extraction-method order. |
| `pdf_document_info` | PDF Info object number, title, author, subject, keywords, creator, XMP creator tool, producer, and raw/normalized creation and modification dates. CreationDate and ModDate describe the PDF file and do not populate the screenplay draft-date field. |
| `import_completed`, `import_error` | Import completion state and exact error text when a partial bundle was saved. |

Corrections are available after extraction by choosing **File → Import → Add PDF Import
Correction…** and selecting a completed debug bundle. Each correction records an optional one-based
PDF page, correction area, text produced by the importer, expected result, notes, and creation/update
times. The original OCR, screenplay XML, and imported element trace remain unchanged. Every add,
edit, or removal appends a change record with the action and full before/after values. Timestamps are
UTC ISO 8601 strings plus Unix milliseconds; sequence numbers provide stable ordering when
timestamps coincide.

| Record | Fields |
|---|---|
| `correction` | `id`, optional `page_number`, `category`, `incorrect_import`, `expected_result`, `details`, and creation/update timestamps. Categories are `text_recognition`, `line_classification`, `paragraph_assembly`, `page_boundary`, `title_page_metadata`, and `other`. |
| `change` | Monotonic `sequence`, UTC and Unix-millisecond timestamp, `action` (`correction_added`, `correction_updated`, or `correction_removed`), `correction_id`, and complete `before`/`after` snapshots. |

Each page record contains its one-based `page_number`, page size in PDF points, OCR raster size
in pixels, removed punch-hole count, whether a page-finished event was observed, the page's import
status, the detected screenplay body start page, and every imported screenplay element attributed
to that source page. Each imported element includes its document ID, kind, text, scene number,
omission/dual-dialogue flags, and whether it continues a paragraph from the previous page. This
page-to-output trace can be compared directly with `layout_ready_lines` when a recognized line is
missing or incorrectly merged.
`source_image` is the decoded page raster before preprocessing; `ocr_image` is the upright,
contrast-normalized raster supplied to the OCR passes. `recognition_observations` retains each text
snapshot with its stage, region, and row/tile progress counts. `stage_history` preserves every
stage transition in order. `orientation_attempts` retains the readability measurements and selected
flag for every rotation tried. The page summary reports effective raster DPI computed from pixel
dimensions and PDF points. `declared_rotation_degrees` is the PDF page's
rotation. `ocr_rotation_degrees` is the extra quarter-turn applied by OCR. For scanned pages,
`scan_recognition` reports the fine deskew correction, full-page word count, number of
detected and accepted row regions, Tesseract words returned to the importer, and selected
recognition pass. `scan_row_decisions` stores the primary and secondary word hypotheses,
their page-point boxes and scores, the selected hypothesis, the gate that accepted or
rejected it for each detected row, and any unassigned primary words superseded by a selected
row candidate. Tesseract words retain their individual confidence values. It contains records
for both secondary-engine selection and the later merge against the full-page OCR reading.
The row record includes per-hypothesis mean confidence and notes when high-confidence Tesseract
evidence relaxed the language-score gate. The override is limited to rows where the candidate's
known-word coverage is no worse, most candidate words have high confidence, and each changed word
has strong confidence; ink coverage and at least 80% of the original text quantity are still
required. This shows when an alternate was rejected because it covered only part of an incorrectly
merged line. The
`limited_ocr_row_refinement` signal flags dense pages where few regions replaced the
full-page reading.

The text arrays follow import order. `recognition_observations` are intentionally not deduplicated:
row and tile updates can contain cumulative text, which shows when words appeared or changed during
recognition. A page with no `page_finished` event has its last completed stage and all observed text
snapshots preserved, which helps locate where a failed or cancelled import stopped.

| Field | Meaning |
|---|---|
| `pdf_text_layer_lines` | Selectable text extracted directly from the PDF before OCR merge. |
| `ocr_recognized_lines` | Selected OCR text after recognition and local scan cleanup, before the PDF/OCR merge. |
| `extracted_lines` | Merged page text before document-wide cleanup. |
| `layout_ready_lines` | Lines supplied to title extraction and screenplay classification after cross-page cleanup. Added in version 6. |

Each line has a stage `kind`, its `text`, and approximate `x` and `y` page coordinates in points.
These are positions on the upright page, with a top-left origin; `y` is the line baseline.
`confidence` is omitted because the current primary OCR engine does not provide line-level
confidence. Page text lines are not assigned screenplay kinds: their final classification is
visible in the XML output.

To inspect a recommended page and compare stages:

```sh
jq -c '
  select(.kind == "page" and .page_number == 2)
  | {page_number, declared_rotation_degrees, ocr_rotation_degrees, scan_recognition, scan_row_decisions,
     pdf_text_layer_lines, ocr_recognized_lines, extracted_lines, layout_ready_lines}
' Pilot.pdf-import-debug.jsonl
```

Extract the imported screenplay XML for easier local searching:

```sh
jq -r 'select(.kind == "bundle") | .screenplay.xml' \
  Pilot.pdf-import-debug.jsonl > screenplay.osf.xml
```

When a finding says `front_matter_in_screenplay_body`, compare the named page's list headings
with the referenced XML body lines. When OCR text looks damaged, open that page in the original
PDF to separate recognition errors from later cleanup or screenplay-assembly errors.

## Create, reopen and compatibility

Choose **File → Import → Debugging…** to import a PDF and save a bundle. Choose **File → Import →
PDF Import Debug Bundle (.jsonl)** to reopen its captured screenplay and title-page fields; this
does not rerun OCR.

The CLI can generate the same stage evidence without opening the editor. If import fails, it saves
a partial bundle with the original PDF, all page evidence collected up to the failure, and the exact
error before returning a nonzero command status.

```sh
scrupulous-studio-cli pdf-debug Pilot.pdf Pilot.pdf-import-debug.jsonl
scrupulous-studio-cli pdf-import-debugging Pilot.pdf page-12.jsonl --page 12
scrupulous-studio-cli pdf-debug Pilot.pdf selected-pages.jsonl --pages 2-5,11,17-19
scrupulous-studio-cli pdf-debug Pilot.pdf opening-pages.jsonl --pages 1-3 --focused-pages
```

`--page N` accepts a one-based page number; repeat it to select several pages. `--pages` accepts
comma-separated page numbers and inclusive ranges, such as `2-5,11,17-19`. The underscore alias
`pdf_import_debugging` and the `pdf-import-debugging` spelling invoke the same command. Scrupulous
still imports the complete PDF so screenplay classification retains document context, while the
JSONL keeps detailed page records and rasters only for the selected pages. Its `page_selection`
summary records the source page count and selected page numbers. If import fails, the partial bundle
uses the same selection and preserves the exact error.

For faster OCR iteration on long scans, add `--focused-pages`. This stops the import after the last
requested page, writes the selected page evidence as a partial debug bundle, and returns success.
The bundle states that full screenplay import and classification were not completed. Pages before
the last selected page are still processed because the PDF reader visits pages in order.

The Rust `read_bundle` function accepts legacy Base64-bearing JSON/JSONL captures and current
captures. `decode_source_pdf` and `decode_page_image` decode the embedded assets. The reader accepts
bundles up to 1 GiB; PDF import itself currently limits source files to 128 MiB.

Use the CLI to inspect saved evidence or compare imports after changing the importer:

```sh
scrupulous-studio-cli pdf-import-debugging analyze Pilot.pdf-import-debug.jsonl \
  --pages 2-4 --stage ocr,layout,elements --format markdown
scrupulous-studio-cli pdf_import_debugging analyze Pilot.pdf-import-debug.jsonl \
  --page 3 --include-images --include-xml --format json --output page-3-analysis.json
scrupulous-studio-cli pdf-import-debugging compare before.jsonl after.jsonl \
  --pages 2-4 --stage ocr,extracted,layout,elements --changes-only --fail-on-diff
scrupulous-studio-cli pdf-import-debugging extract-images Pilot.pdf-import-debug.jsonl page-images \
  --pages 2-4
```

`analyze` reports the summary signals, title-page fields, per-page text at the selected stages,
recognition observations, stage history, image metadata, capture errors, and correction/change-log
records. The default Markdown report omits image bytes; `--include-images` embeds them in JSON, and
`--include-xml` adds the complete imported screenplay XML. `--stage` accepts `pdf-text`, `ocr`,
`extracted`, `layout`, `elements`, or `observations`; repeat it or pass a comma-separated list.

`compare` aligns the selected stage lines in order and reports additions and removals per page,
including coordinates and element-kind changes. Its defaults include every available page and
stage. `--changes-only` hides unchanged page/stage sections. `--fail-on-diff` writes the report and
returns a nonzero status when page stages, title metadata, PDF metadata, or import completion differ,
which makes it useful in importer regression scripts. Both commands accept `--format
markdown|text|json`, write to stdout by default, and accept `--output FILE` (or `-o FILE`). Page
selection is checked against the source PDF page count; when an existing partial bundle lacks a
requested page record, the analysis reports it as missing evidence.

`extract-images` writes captured source and OCR rasters as `page-NNNN-source.png` and
`page-NNNN-ocr.png`. Pass `--ocr-only` to write only the preprocessed image supplied to OCR. It
prints a manifest of written images and any missing page records.

The desktop debug workflow writes a partial bundle when import fails. The source PDF remains
embedded so that early failures with no captured page events can still be reproduced from the
bundle.
